//! Semantic analyzer for FHIRPath expressions
//!
//! This module provides semantic analysis capabilities that can enhance AST nodes
//! with type information, path tracking, and validation. It's designed to be used
//! optionally during analysis parsing mode without affecting fast parsing performance.

use std::collections::HashSet;
use std::sync::Arc;

use crate::ast::{
    AnalysisMetadata, BinaryOperationNode, BinaryOperator, ExpressionAnalysis, ExpressionNode,
    FunctionCallNode, IdentifierNode, LiteralValue, MethodCallNode, PropertyAccessNode,
};
use crate::core::{FhirPathError, SourceLocation};
use crate::diagnostics::{Diagnostic, DiagnosticCode, DiagnosticSeverity};
use octofhir_fhir_model::{ModelProvider, TypeInfo};

/// Semantic analyzer for FHIRPath expressions
pub struct SemanticAnalyzer {
    /// Model provider for type resolution
    model_provider: Arc<dyn ModelProvider + Send + Sync>,
    /// Current input type context
    input_type: Option<TypeInfo>,
    /// Whether we're at the head of a navigation chain
    is_chain_head: bool,
    /// Expression text for span calculation
    expression_text: Option<String>,
    /// Stack of variable scopes for defineVariable() analysis
    var_scopes: Vec<HashSet<String>>,
    /// Reserved/system variable names that cannot be user-defined
    reserved_vars: HashSet<String>,
}

impl SemanticAnalyzer {
    /// Create new semantic analyzer
    pub fn new(model_provider: Arc<dyn ModelProvider + Send + Sync>) -> Self {
        // Initialize reserved/system variables that cannot be user-defined
        let reserved: HashSet<String> = [
            "this",
            "$this",
            "index",
            "$index",
            "total",
            "$total",
            "context",
            "%context",
            "resource",
            "%resource",
            "rootResource",
            "%rootResource",
            "terminologies",
            "sct",
            "loinc",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        // Patterns like vs-*, ext-* are handled separately
        let scopes = vec![HashSet::new()];

        Self {
            model_provider,
            input_type: None,
            is_chain_head: true,
            expression_text: None,
            var_scopes: scopes,
            reserved_vars: reserved,
        }
    }

    /// Analyze an expression and return analysis metadata
    pub async fn analyze_expression(
        &mut self,
        expr: &ExpressionNode,
        context_type: Option<TypeInfo>,
    ) -> Result<ExpressionAnalysis, FhirPathError> {
        let focus_types: Vec<_> = context_type
            .as_ref()
            .and_then(crate::analyzer::type_guard::declared_focus_type)
            .into_iter()
            .collect();
        self.analyze_with_focus_types(expr, context_type, &focus_types)
            .await
    }

    pub(crate) async fn analyze_with_focus_types(
        &mut self,
        expr: &ExpressionNode,
        context_type: Option<TypeInfo>,
        focus_types: &[String],
    ) -> Result<ExpressionAnalysis, FhirPathError> {
        self.input_type = context_type;
        self.is_chain_head = true;
        // Reset variable scopes for a new analysis
        self.var_scopes.clear();
        self.var_scopes.push(HashSet::new());

        let mut analysis = ExpressionAnalysis::success(None);

        // Perform semantic analysis on the expression
        if let Err(err) = self.analyze_node(expr, &mut analysis).await {
            analysis.success = false;
            analysis.add_diagnostic(Diagnostic {
                severity: DiagnosticSeverity::Error,
                code: DiagnosticCode {
                    code: "ANALYSIS_ERROR".to_string(),
                    namespace: Some("fhirpath".to_string()),
                },
                message: err.to_string(),
                location: expr.location().cloned(),
                related: vec![],
            });
        }

        for diagnostic in crate::analyzer::type_guard::check_type_guards(
            expr,
            focus_types,
            self.model_provider.as_ref(),
        ) {
            if diagnostic.severity == DiagnosticSeverity::Error {
                analysis.success = false;
            }
            analysis.add_diagnostic(diagnostic);
        }
        analysis.success &= !analysis
            .diagnostics
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error);
        Ok(analysis)
    }

    /// Analyze an expression with text for span calculation
    pub async fn analyze_expression_with_text(
        &mut self,
        expr: &ExpressionNode,
        context_type: Option<TypeInfo>,
        expression_text: &str,
    ) -> Result<ExpressionAnalysis, FhirPathError> {
        // Store the expression text for span calculation
        self.expression_text = Some(expression_text.to_string());

        // Analyze the expression normally
        let mut result = self.analyze_expression(expr, context_type).await?;

        // Post-process diagnostics to calculate accurate spans
        for diagnostic in &mut result.diagnostics {
            if diagnostic.location.is_none() {
                // Try to calculate span from the diagnostic message
                diagnostic.location =
                    self.calculate_location_from_message(&diagnostic.message, expression_text);
            }
        }

        Ok(result)
    }

    /// Calculate source location from diagnostic message
    fn calculate_location_from_message(
        &self,
        message: &str,
        expression_text: &str,
    ) -> Option<SourceLocation> {
        // Try to extract identifiers or function names from the diagnostic message
        // and find their position in the expression

        // Look for property names in quotes
        if let Some(property_start) = message.find("'")
            && let Some(property_end) = message[property_start + 1..].find("'")
        {
            let property_name = &message[property_start + 1..property_start + 1 + property_end];
            if let Some(pos) = expression_text.find(property_name) {
                return Some(SourceLocation {
                    offset: pos,
                    length: property_name.len(),
                    line: 1,
                    column: pos + 1,
                });
            }
        }

        // Look for function names in the message (not hardcoded resource types)
        let function_names = [
            "resourceType",
            "ofType",
            "is",
            "as",
            "where",
            "first",
            "last",
        ];
        for word in &function_names {
            if message.contains(word)
                && let Some(pos) = expression_text.find(word)
            {
                return Some(SourceLocation {
                    offset: pos,
                    length: word.len(),
                    line: 1,
                    column: pos + 1,
                });
            }
        }

        None
    }

    /// Check if a type is a Reference type
    fn is_reference_type(&self, type_info: &TypeInfo) -> bool {
        type_info.type_name == "Reference"
            || type_info.type_name.ends_with("Reference")
            || type_info.type_name.contains("Reference[")
    }

    /// Analyze a single AST node
    fn analyze_node<'a>(
        &'a mut self,
        node: &'a ExpressionNode,
        analysis: &'a mut ExpressionAnalysis,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<AnalysisMetadata, FhirPathError>> + Send + 'a>,
    > {
        Box::pin(async move {
            let result = match node {
                ExpressionNode::Parenthesized(inner) => self.analyze_node(inner, analysis).await,
                ExpressionNode::TypeCheck(check) => {
                    self.analyze_node(&check.expression, analysis).await?;
                    Ok(system_metadata("Boolean"))
                }
                ExpressionNode::TypeCast(cast) => {
                    self.analyze_node(&cast.expression, analysis).await?;
                    let target =
                        crate::core::model_provider::utils::base_type_name(&cast.target_type);
                    self.input_type = self.model_provider.get_type(target).await.ok().flatten();
                    let mut metadata = AnalysisMetadata::new();
                    metadata.type_info = self.input_type.clone();
                    Ok(metadata)
                }
                ExpressionNode::UnaryOperation(unary) => {
                    self.analyze_node(&unary.operand, analysis).await
                }
                ExpressionNode::Union(union) => {
                    self.analyze_union(&union.left, &union.right, analysis)
                        .await
                }
                ExpressionNode::Variable(var) => {
                    // Analyze variable reference: treat non-system names as user or environment variables
                    let var_name = var.name.as_str();
                    // Normalize: strip leading '%' if present
                    let base = if let Some(stripped) = var_name.strip_prefix('%') {
                        stripped
                    } else {
                        var_name
                    };

                    let is_env = self.reserved_vars.contains(base)
                        || base.starts_with("vs-")
                        || base.starts_with("ext-");

                    if !is_env {
                        // Check user-defined variables in current scopes
                        let found = self
                            .var_scopes
                            .iter()
                            .rev()
                            .any(|scope| scope.contains(base));
                        if !found {
                            analysis.success = false;
                            analysis.add_diagnostic(Diagnostic {
                                severity: DiagnosticSeverity::Error,
                                code: DiagnosticCode {
                                    code: "UNDEFINED_VARIABLE".to_string(),
                                    namespace: Some("fhirpath".to_string()),
                                },
                                message: format!("Undefined variable: %{}", base),
                                location: var.location.clone(),
                                related: vec![],
                            });
                        }
                    }

                    Ok(AnalysisMetadata::new())
                }
                ExpressionNode::Identifier(identifier) => {
                    self.analyze_identifier(identifier, analysis).await
                }
                ExpressionNode::PropertyAccess(prop) => {
                    self.analyze_property_access(prop, analysis).await
                }
                ExpressionNode::Literal(literal) => Ok(system_metadata(literal.value.type_name())),
                ExpressionNode::BinaryOperation(binary_op) => {
                    self.analyze_binary_operation(binary_op, analysis).await
                }
                ExpressionNode::FunctionCall(func_call) => {
                    self.analyze_function_call(func_call, analysis).await
                }
                ExpressionNode::MethodCall(method_call) => {
                    self.analyze_method_call(method_call, analysis).await
                }
                _ => {
                    // For now, return empty metadata for other node types
                    Ok(AnalysisMetadata::new())
                }
            };

            // After analyzing a node, we're no longer at the chain head
            self.is_chain_head = false;
            result
        })
    }

    /// Resolve direct and polymorphic properties from the model, not a FHIR catalogue.
    async fn model_property_type(&self, parent: &TypeInfo, name: &str) -> Option<TypeInfo> {
        if let Ok(Some(info)) = self.model_provider.get_element_type(parent, name).await {
            return Some(info);
        }
        if self
            .model_provider
            .get_element_names(parent)
            .iter()
            .any(|declared| declared == name || declared.strip_suffix("[x]") == Some(name))
        {
            return Some(TypeInfo::system_type("Any".into(), false));
        }
        let parent_name = parent.name.as_deref().unwrap_or(&parent.type_name);
        if self
            .model_provider
            .get_choice_types(parent_name, name)
            .await
            .ok()
            .flatten()
            .is_some_and(|choices| !choices.is_empty())
        {
            return Some(TypeInfo::system_type("Any".into(), false));
        }
        None
    }

    /// Analyze identifier node
    async fn analyze_identifier(
        &mut self,
        identifier: &IdentifierNode,
        analysis: &mut ExpressionAnalysis,
    ) -> Result<AnalysisMetadata, FhirPathError> {
        let mut metadata = AnalysisMetadata::new();
        let name = &identifier.name;

        // Chain-head rule: at the head of a navigation chain, allow treating the
        // identifier as a known type to seed the chain (e.g., Patient.name)
        // This check must come FIRST, before checking input_type, because even when
        // we have a context type, expressions like "Patient.name" should recognize
        // "Patient" as a type reference rather than trying to find it as a property
        // on the context type.
        if self.is_chain_head
            && let Ok(Some(type_info)) = self.model_provider.get_type(name).await
        {
            metadata.type_info = Some(type_info.clone());
            self.input_type = Some(type_info);
            self.is_chain_head = false;
            return Ok(metadata);
        }

        // Try to use model provider for accurate type information
        if let Some(ref input_type) = self.input_type {
            // Special case: resourceType is always valid on Reference types
            if name == "resourceType" && self.is_reference_type(input_type) {
                metadata.type_info = Some(TypeInfo {
                    type_name: "String".to_string(),
                    singleton: Some(true),
                    is_empty: Some(false),
                    namespace: Some("System".to_string()),
                    name: Some("String".to_string()),
                });
                self.input_type = metadata.type_info.clone();
                self.is_chain_head = false;
                return Ok(metadata);
            }

            // First try to navigate from input type (property access)
            if let Some(element_type) = self.model_property_type(input_type, name).await {
                metadata.type_info = Some(element_type);
                self.input_type = metadata.type_info.clone();
                self.is_chain_head = false;
                return Ok(metadata);
            }

            if matches!(
                input_type.name.as_deref().unwrap_or(&input_type.type_name),
                "Any" | "Unknown"
            ) {
                metadata.type_info = Some(input_type.clone());
                self.is_chain_head = false;
                return Ok(metadata);
            }
            if input_type.name.as_deref() == Some("Resource") {
                let mut candidate = None;
                for resource in self
                    .model_provider
                    .get_resource_types()
                    .await
                    .unwrap_or_default()
                {
                    if let Ok(Some(resource)) = self.model_provider.get_type(&resource).await
                        && let Some(property) = self.model_property_type(&resource, name).await
                    {
                        if candidate.as_ref().is_some_and(|previous: &TypeInfo| {
                            previous.name != property.name
                                || previous.type_name != property.type_name
                        }) {
                            candidate = Some(TypeInfo::system_type("Any".into(), false));
                            break;
                        }
                        candidate = Some(property);
                    }
                }
                if let Some(property) = candidate {
                    metadata.type_info = Some(property.clone());
                    self.input_type = Some(property);
                    self.is_chain_head = false;
                    return Ok(metadata);
                }
            }

            // If property not found and we have a concrete type, this is a semantic error
            // Use PropertyAnalyzer to get suggestions
            let property_provider = self.model_provider.clone();
            let property_analyzer = crate::analyzer::PropertyAnalyzer::new(property_provider);
            let suggestions = property_analyzer.suggest_properties(input_type, name).await;

            let type_display = if input_type.singleton.unwrap_or(true) {
                input_type.type_name.clone()
            } else {
                format!("{}[]", input_type.type_name)
            };

            let message = format!("prop '{name}' not found on {type_display}");
            let _help_text = if !suggestions.is_empty() {
                Some(format!("Did you mean '{}'?", suggestions[0].property_name))
            } else {
                None
            };

            let diagnostic = Diagnostic {
                severity: DiagnosticSeverity::Error,
                code: DiagnosticCode {
                    code: "PROPERTY_NOT_FOUND".to_string(),
                    namespace: Some("fhirpath".to_string()),
                },
                message,
                location: identifier.location.clone(),
                related: vec![],
            };
            metadata.add_diagnostic(diagnostic.clone());
            analysis.add_diagnostic(diagnostic);

            // Return empty collection type but mark analysis as failed
            metadata.type_info = Some(TypeInfo {
                type_name: "Any".to_string(),
                singleton: Some(false),
                is_empty: Some(false),
                namespace: Some("System".to_string()),
                name: Some("Any".to_string()),
            });
            return Ok(metadata);
        }

        // Without a model provider or context, we can't know the type
        // Return Any type - don't make assumptions
        metadata.type_info = Some(TypeInfo {
            type_name: "Any".to_string(),
            singleton: Some(false),
            is_empty: Some(false),
            namespace: Some("System".to_string()),
            name: Some("Any".to_string()),
        });
        Ok(metadata)
    }

    /// Analyze property access node
    async fn analyze_property_access(
        &mut self,
        prop: &PropertyAccessNode,
        analysis: &mut ExpressionAnalysis,
    ) -> Result<AnalysisMetadata, FhirPathError> {
        // First analyze the object to establish context
        let _object_metadata = self.analyze_node(&prop.object, analysis).await?;

        // Mark that we're no longer at chain head
        self.is_chain_head = false;

        // Check for direct choice type access (e.g., valueQuantity instead of value)
        if let Some(ref input_type) = self.input_type
            && let Some(base_property) = Self::get_choice_type_base(&prop.property)
        {
            // Check if this is actually a choice property on this type
            if self
                .is_direct_choice_type_access(input_type, &base_property, &prop.property)
                .await
            {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "DIRECT_CHOICE_TYPE_ACCESS".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: format!(
                        "Cannot directly access choice type '{}'. Use '{}.ofType({})' instead",
                        prop.property,
                        base_property,
                        Self::get_choice_type_suffix(&prop.property).unwrap_or_default()
                    ),
                    location: prop.location.clone(),
                    related: vec![],
                });
            }
        }

        // Then analyze the property access
        let identifier = IdentifierNode {
            name: prop.property.clone(),
            location: prop.location.clone(),
        };

        self.analyze_identifier(&identifier, analysis).await
    }

    /// Get the base property name from a choice type access (e.g., "valueQuantity" -> "value")
    fn get_choice_type_base(property: &str) -> Option<String> {
        // Common choice type bases in FHIR
        let choice_bases = [
            "value",
            "effective",
            "onset",
            "abatement",
            "occurrence",
            "timing",
            "product",
            "medication",
            "item",
            "allowed",
            "used",
            "serviced",
            "location",
            "deceased",
            "multipleBirth",
            "born",
            "age",
            "performed",
            "scheduled",
            "collected",
            "subject",
            "answer",
            "initial",
            "default",
            "fixed",
            "pattern",
            "example",
            "min",
            "max",
        ];

        for base in &choice_bases {
            if property.starts_with(base) && property.len() > base.len() {
                let suffix = &property[base.len()..];
                // Check if suffix starts with uppercase (type name)
                if suffix.chars().next().is_some_and(|c| c.is_uppercase()) {
                    return Some((*base).to_string());
                }
            }
        }
        None
    }

    /// Get the type suffix from a choice type access (e.g., "valueQuantity" -> "Quantity")
    fn get_choice_type_suffix(property: &str) -> Option<String> {
        Self::get_choice_type_base(property).map(|base| property[base.len()..].to_string())
    }

    /// Check if a typed choice property is being accessed directly.
    async fn is_direct_choice_type_access(
        &self,
        type_info: &TypeInfo,
        base_property: &str,
        typed_property: &str,
    ) -> bool {
        // Extract type name from TypeInfo
        let type_name = type_info.name.as_deref().unwrap_or(&type_info.type_name);

        // Check with model provider
        match self
            .model_provider
            .get_choice_types(type_name, base_property)
            .await
        {
            Ok(Some(choice_types)) if !choice_types.is_empty() => {
                return true;
            }
            Ok(_) => {}
            Err(_) => return false,
        }

        // Some providers expose concrete choice elements (e.g. valueQuantity) as
        // navigable properties but do not currently return metadata for the base
        // choice element (value[x]). The analyzer still treats direct typed access
        // as a semantic error; use value.ofType(Quantity) instead.
        self.model_provider
            .get_element_type(type_info, typed_property)
            .await
            .ok()
            .flatten()
            .is_some()
    }

    /// Union branches start with the same focus and have independent variable scopes.
    /// Only infer their item type when the two branches agree.
    async fn analyze_union(
        &mut self,
        left: &ExpressionNode,
        right: &ExpressionNode,
        analysis: &mut ExpressionAnalysis,
    ) -> Result<AnalysisMetadata, FhirPathError> {
        let scopes = self.var_scopes.clone();
        let focus = self.input_type.clone();
        let lhs = self.analyze_node(left, analysis).await?;
        self.var_scopes = scopes.clone();
        self.input_type = focus.clone();
        self.is_chain_head = true;
        let rhs = self.analyze_node(right, analysis).await?;
        self.var_scopes = scopes;
        self.input_type = focus;
        let mut result = AnalysisMetadata::new();
        if let (Some(mut left), Some(right)) = (lhs.type_info, rhs.type_info)
            && left.type_name == right.type_name
            && left.namespace == right.namespace
            && left.name == right.name
        {
            left.singleton = Some(false);
            result.type_info = Some(left);
        }
        Ok(result)
    }

    /// Normalize model primitives for the operators' implicit conversions. An
    /// unresolved or polymorphic type cannot prove an overload impossible.
    fn operand_type<'a>(&self, info: &'a TypeInfo) -> Option<&'a str> {
        let name = info.name.as_deref().unwrap_or(&info.type_name);
        let name = crate::core::model_provider::utils::base_type_name(name);
        match name {
            "Any" | "Unknown" | "Element" | "DataType" | "PrimitiveType" | "Base" => None,
            "integer" | "positiveInt" | "unsignedInt" => Some("Integer"),
            "integer64" => Some("Long"),
            "decimal" => Some("Decimal"),
            "boolean" => Some("Boolean"),
            "date" => Some("Date"),
            "dateTime" | "instant" => Some("DateTime"),
            "time" => Some("Time"),
            _ if Self::is_string_compatible_type(info) => Some("String"),
            _ if self.model_provider.is_type_derived_from(name, "Quantity") => Some("Quantity"),
            _ => Some(name),
        }
    }

    /// Both boundary functions return a singleton of the input type. Integer
    /// and Long promote to Decimal. A dynamic choice has no provable type.
    fn boundary_metadata(&self, input: Option<&TypeInfo>) -> AnalysisMetadata {
        let Some(input) = input else {
            return AnalysisMetadata::new();
        };
        match self.operand_type(input) {
            Some("Integer" | "Long") => system_metadata("Decimal"),
            Some("Decimal" | "Quantity" | "Date" | "DateTime" | "Time") => {
                let mut result = input.clone();
                result.singleton = Some(true);
                AnalysisMetadata::with_type_info(result)
            }
            _ => AnalysisMetadata::new(),
        }
    }

    /// Resolve the arithmetic overload after both operands have been analyzed
    /// in the caller's scope. Empty and dynamic inputs are checked at runtime.
    async fn analyze_binary_operation(
        &mut self,
        op: &BinaryOperationNode,
        analysis: &mut ExpressionAnalysis,
    ) -> Result<AnalysisMetadata, FhirPathError> {
        use BinaryOperator::*;
        if op.operator == Union {
            return self.analyze_union(&op.left, &op.right, analysis).await;
        }
        let focus = self.input_type.clone();
        let left = self.analyze_node(&op.left, analysis).await?;
        self.input_type = focus.clone();
        self.is_chain_head = true;
        let right = self.analyze_node(&op.right, analysis).await?;
        self.input_type = focus;
        if op.operator.is_comparison()
            || op.operator.is_logical()
            || matches!(op.operator, In | Contains | Is)
        {
            return Ok(system_metadata("Boolean"));
        }
        if !op.operator.is_arithmetic() && op.operator != Concatenate {
            return Ok(AnalysisMetadata::new());
        }
        let (Some(lhs), Some(rhs)) = (
            left.type_info.as_ref().and_then(|i| self.operand_type(i)),
            right.type_info.as_ref().and_then(|i| self.operand_type(i)),
        ) else {
            return Ok(AnalysisMetadata::new());
        };
        let numeric = |t: &str| matches!(t, "Integer" | "Long" | "Decimal");
        let temporal = matches!(lhs, "Date" | "DateTime" | "Time");
        let result = match op.operator {
            Add | Concatenate if lhs == "String" && rhs == "String" => "String",
            Add | Subtract if temporal && rhs == "Quantity" => lhs,
            Add | Subtract | Multiply | Divide
                if (lhs == "Quantity" && (numeric(rhs) || rhs == "Quantity"))
                    || (numeric(lhs) && rhs == "Quantity") =>
            {
                "Quantity"
            }
            _ if op.operator.is_arithmetic() && numeric(lhs) && numeric(rhs) => {
                if op.operator == Divide || lhs == "Decimal" || rhs == "Decimal" {
                    "Decimal"
                } else if lhs == "Long" || rhs == "Long" {
                    "Long"
                } else {
                    "Integer"
                }
            }
            _ => {
                let (code, message) = if op.operator == Add && temporal && numeric(rhs) {
                    (
                        "FP0082",
                        format!(
                            "Cannot add a plain number to a date/time value. Use a quantity with units instead (e.g., + {} days)",
                            op.right
                        ),
                    )
                } else {
                    (
                        "FP0009",
                        format!(
                            "Operator '{}' is not defined for {lhs} and {rhs}",
                            op.operator
                        ),
                    )
                };
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: code.into(),
                        namespace: None,
                    },
                    message,
                    location: op.location.clone(),
                    related: Vec::new(),
                });
                return Ok(AnalysisMetadata::new());
            }
        };
        Ok(system_metadata(result))
    }

    /// Check if an expression is a call to an unordered collection method (children, descendants)
    fn is_unordered_collection_method(node: &ExpressionNode) -> bool {
        match node {
            ExpressionNode::MethodCall(method_call) => {
                method_call.method == "children" || method_call.method == "descendants"
            }
            ExpressionNode::FunctionCall(func_call) => {
                func_call.name == "children" || func_call.name == "descendants"
            }
            _ => false,
        }
    }

    /// Suggest property name fixes for typos
    #[allow(dead_code)]
    async fn suggest_property_fixes(
        &self,
        property_name: &str,
        context_type: &TypeInfo,
    ) -> Vec<String> {
        let mut suggestions = Vec::new();

        // Get available properties for the current type
        let properties = self.model_provider.get_element_names(context_type);
        // Simple distance-based suggestions (could be enhanced with better algorithms)
        for prop in properties.iter().take(5) {
            if self.string_distance(property_name, prop) <= 2 {
                suggestions.push(prop.clone());
            }
        }

        suggestions
    }

    /// Calculate simple edit distance between strings
    #[allow(dead_code)]
    fn string_distance(&self, a: &str, b: &str) -> usize {
        crate::analyzer::edit_distance::levenshtein_distance(a, b)
    }

    /// Analyze function call node
    async fn analyze_function_call(
        &mut self,
        func_call: &FunctionCallNode,
        analysis: &mut ExpressionAnalysis,
    ) -> Result<AnalysisMetadata, FhirPathError> {
        // Check for functions that require an input context but are called without one
        let functions_requiring_context = [
            "length",
            "empty",
            "count",
            "first",
            "last",
            "tail",
            "skip",
            "take",
            "exists",
            "all",
            "any",
            "allTrue",
            "anyTrue",
            "distinct",
            "children",
            "descendants",
            "where",
            "select",
            "single",
            "hasValue",
        ];

        if functions_requiring_context.contains(&func_call.name.as_str()) && self.is_chain_head {
            // This function requires an input context but is being called at the start of a chain
            analysis.success = false;
            analysis.add_diagnostic(Diagnostic {
                severity: DiagnosticSeverity::Error,
                code: DiagnosticCode {
                    code: "CONTEXT_REQUIRED".to_string(),
                    namespace: Some("fhirpath".to_string()),
                },
                message: format!("{} function requires an input context", func_call.name),
                location: func_call.location.clone(),
                related: vec![],
            });
        }

        // Check for specific function type validation
        if func_call.name == "iif" && !func_call.arguments.is_empty() {
            // Analyze the first argument (condition) - should be boolean
            let condition_expr = &func_call.arguments[0];
            let _metadata = self.analyze_node(condition_expr, analysis).await?;

            // Check if it's a literal non-boolean value
            if let ExpressionNode::Literal(literal) = condition_expr
                && !matches!(literal.value, LiteralValue::Boolean(_))
            {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "TYPE_MISMATCH".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: "iif function condition must be boolean".to_string(),
                    location: condition_expr.location().cloned(),
                    related: vec![],
                });
            }

            // Check if condition involves union operations (creates collections)
            if self.contains_union_operation(condition_expr) {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "COLLECTION_IN_BOOLEAN_CONTEXT".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: "iif function condition cannot be a collection, must be a single boolean value".to_string(),
                    location: condition_expr.location().cloned(),
                    related: vec![],
                });
            }
        }

        let boundary_result = matches!(func_call.name.as_str(), "lowBoundary" | "highBoundary")
            .then(|| self.boundary_metadata(self.input_type.as_ref()));

        // Analyze function arguments recursively with isolated parameter scopes
        for arg in func_call.arguments.iter() {
            let prev_chain_head = self.is_chain_head;
            self.is_chain_head = true; // Arguments start their own chains
            // Snapshot current scopes and analyze argument
            let snapshot = self.var_scopes.clone();
            let _arg_metadata = self.analyze_node(arg, analysis).await?;
            // Restore scopes so parameters don't collide
            self.var_scopes = snapshot;
            self.is_chain_head = prev_chain_head;
        }

        if let Some(result) = boundary_result {
            self.input_type = result.type_info.clone();
            return Ok(result);
        }

        // defineVariable-specific semantic checks: add variable to current scope when name is literal
        if func_call.name == "defineVariable"
            && let Some(first_arg) = func_call.arguments.first()
            && let ExpressionNode::Literal(lit) = first_arg
            && let LiteralValue::String(var_name) = &lit.value
        {
            let base = var_name.as_str();
            // Reserved names check
            let is_reserved = self.reserved_vars.contains(base)
                || base.starts_with("vs-")
                || base.starts_with("ext-");
            if is_reserved {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "RESERVED_VARIABLE".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: format!("Variable name '{base}' is reserved and cannot be redefined"),
                    location: first_arg.location().cloned(),
                    related: vec![],
                });
            } else {
                // Duplicate in current scope?
                if let Some(current) = self.var_scopes.last()
                    && current.contains(base)
                {
                    analysis.success = false;
                    analysis.add_diagnostic(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        code: DiagnosticCode {
                            code: "VARIABLE_REDEFINITION".to_string(),
                            namespace: Some("fhirpath".to_string()),
                        },
                        message: format!("Variable '{base}' is already defined in this scope"),
                        location: first_arg.location().cloned(),
                        related: vec![],
                    });
                }
                // Insert into current scope for subsequent chain
                if let Some(current) = self.var_scopes.last_mut() {
                    current.insert(base.to_string());
                }
            }
        }

        Ok(AnalysisMetadata::new())
    }

    /// Analyze method call node
    async fn analyze_method_call(
        &mut self,
        method_call: &MethodCallNode,
        analysis: &mut ExpressionAnalysis,
    ) -> Result<AnalysisMetadata, FhirPathError> {
        // Analyze the object first - this provides the context for the method
        let prev_chain_head = self.is_chain_head;
        let object_metadata = self.analyze_node(&method_call.object, analysis).await?;
        let object_type = self.input_type.clone();
        if method_call.method == "hasCoding"
            && !matches!(&*method_call.object, ExpressionNode::MethodCall(call) if matches!(call.method.as_str(), "children" | "descendants"))
            && let Some(info) = &object_type
            && !matches!(
                info.name.as_deref().unwrap_or(&info.type_name),
                "Coding" | "CodeableConcept" | "Any" | "Resource"
            )
        {
            analysis.add_diagnostic(Diagnostic {
                severity: DiagnosticSeverity::Error,
                code: DiagnosticCode {
                    code: "TYPE_MISMATCH".into(),
                    namespace: Some("fhirpath".into()),
                },
                message: "hasCoding() requires Coding or CodeableConcept input".into(),
                location: method_call.location.clone(),
                related: vec![],
            });
        }
        if crate::evaluator::functions::document::DOCUMENT_FUNCTIONS
            .contains(&method_call.method.as_str())
            && !crate::evaluator::functions::document::valid_arity(
                &method_call.method,
                method_call.arguments.len(),
            )
        {
            analysis.add_diagnostic(Diagnostic {
                severity: DiagnosticSeverity::Error,
                code: DiagnosticCode {
                    code: "FUNCTION_ARITY".into(),
                    namespace: Some("fhirpath".into()),
                },
                message: format!("Invalid argument count for {}()", method_call.method),
                location: method_call.location.clone(),
                related: vec![],
            });
        }

        // The method call is not at the chain head since it has an object
        self.is_chain_head = false;

        // Check for order-dependent functions (skip, take) on unordered collections (children, descendants)
        if (method_call.method == "skip" || method_call.method == "take")
            && Self::is_unordered_collection_method(&method_call.object)
        {
            analysis.success = false;
            analysis.add_diagnostic(Diagnostic {
                severity: DiagnosticSeverity::Error,
                code: DiagnosticCode {
                    code: "UNORDERED_COLLECTION".to_string(),
                    namespace: Some("fhirpath".to_string()),
                },
                message: format!(
                    "Function '{}' cannot be used on unordered collection. \
                     The result of children() and descendants() has no defined order",
                    method_call.method
                ),
                location: method_call.location.clone(),
                related: vec![],
            });
        }

        // Check for specific method type validation
        if method_call.method == "iif" && !method_call.arguments.is_empty() {
            // Analyze the first argument (condition) - should be boolean
            let condition_expr = &method_call.arguments[0];

            // Arguments start their own chains
            self.is_chain_head = true;
            let _metadata = self.analyze_node(condition_expr, analysis).await?;

            // Check if it's a literal non-boolean value
            if let ExpressionNode::Literal(literal) = condition_expr
                && !matches!(literal.value, LiteralValue::Boolean(_))
            {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "TYPE_MISMATCH".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: "iif function condition must be boolean".to_string(),
                    location: condition_expr.location().cloned(),
                    related: vec![],
                });
            }

            // Check if condition involves union operations (creates collections)
            if self.contains_union_operation(condition_expr) {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "COLLECTION_IN_BOOLEAN_CONTEXT".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: "iif function condition cannot be a collection, must be a single boolean value".to_string(),
                    location: condition_expr.location().cloned(),
                    related: vec![],
                });
            }
        }

        // Analyze any other method arguments with isolated scopes
        for arg in &method_call.arguments {
            self.is_chain_head = true; // Arguments start their own chains
            let snapshot = self.var_scopes.clone();
            self.input_type = object_type.clone();
            let _arg_metadata = self.analyze_node(arg, analysis).await?;
            self.input_type = object_type.clone();
            self.var_scopes = snapshot; // Restore to prevent leakage out of argument bodies
        }

        // defineVariable-specific handling for method calls
        if method_call.method == "defineVariable"
            && let Some(first_arg) = method_call.arguments.first()
            && let ExpressionNode::Literal(lit) = first_arg
            && let LiteralValue::String(var_name) = &lit.value
        {
            let base = var_name.as_str();
            let is_reserved = self.reserved_vars.contains(base)
                || base.starts_with("vs-")
                || base.starts_with("ext-");
            if is_reserved {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "RESERVED_VARIABLE".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: format!("Variable name '{base}' is reserved and cannot be redefined"),
                    location: first_arg.location().cloned(),
                    related: vec![],
                });
            } else {
                if let Some(current) = self.var_scopes.last()
                    && current.contains(base)
                {
                    analysis.success = false;
                    analysis.add_diagnostic(Diagnostic {
                        severity: DiagnosticSeverity::Error,
                        code: DiagnosticCode {
                            code: "VARIABLE_REDEFINITION".to_string(),
                            namespace: Some("fhirpath".to_string()),
                        },
                        message: format!("Variable '{base}' is already defined in this scope"),
                        location: first_arg.location().cloned(),
                        related: vec![],
                    });
                }
                if let Some(current) = self.var_scopes.last_mut() {
                    current.insert(base.to_string());
                }
            }
        }

        // Validate string function input types
        if Self::is_string_function(&method_call.method) {
            // Resolve the type of the object expression
            let object_type = self.resolve_node_type(&method_call.object).await;
            if let Some(obj_type) = object_type
                && !Self::is_string_compatible_type(&obj_type)
            {
                analysis.success = false;
                analysis.add_diagnostic(Diagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: DiagnosticCode {
                        code: "STRING_FUNCTION_TYPE_MISMATCH".to_string(),
                        namespace: Some("fhirpath".to_string()),
                    },
                    message: format!(
                        "String function '{}' called on non-string type '{}'",
                        method_call.method,
                        obj_type.name.as_deref().unwrap_or(&obj_type.type_name)
                    ),
                    location: method_call.location.clone(),
                    related: vec![],
                });
            }
        }

        if matches!(method_call.method.as_str(), "lowBoundary" | "highBoundary") {
            let result = self.boundary_metadata(object_metadata.type_info.as_ref());
            self.input_type = result.type_info.clone();
            self.is_chain_head = prev_chain_head;
            return Ok(result);
        }

        self.input_type = match method_call.method.as_str() {
            "ofType" | "as" => {
                let target = method_call.arguments.first().map(ToString::to_string);
                match target {
                    Some(target) => self
                        .model_provider
                        .get_type(crate::core::model_provider::utils::base_type_name(&target))
                        .await
                        .ok()
                        .flatten(),
                    None => object_type,
                }
            }
            "resources" | "resourcesIn" | "entry" | "entryIn" => {
                let type_index = if method_call.method == "resourcesIn" {
                    1
                } else {
                    2
                };
                let filter = if method_call.method.starts_with("resources") {
                    method_call.arguments.get(type_index).and_then(|a| match a {
                        ExpressionNode::Literal(l) => match &l.value {
                            LiteralValue::String(t) => Some(t.as_str()),
                            _ => None,
                        },
                        _ => None,
                    })
                } else {
                    None
                };
                self.model_provider
                    .get_type(filter.unwrap_or("Resource"))
                    .await
                    .ok()
                    .flatten()
            }
            "section" => match self
                .model_provider
                .get_type("Composition")
                .await
                .ok()
                .flatten()
            {
                Some(comp) => self
                    .model_provider
                    .get_element_type(&comp, "section")
                    .await
                    .ok()
                    .flatten(),
                None => None,
            },
            "children" | "descendants" => Some(TypeInfo::system_type("Any".into(), false)),
            "hasCoding" | "sameSubject" | "isKnown" | "hasData" => {
                Some(TypeInfo::system_type("Boolean".into(), true))
            }
            _ => object_type,
        };
        self.is_chain_head = prev_chain_head;
        Ok(match method_call.method.as_str() {
            "first" | "last" | "single" | "where" | "distinct" | "skip" | "take" | "tail" => {
                object_metadata
            }
            "count" | "length" | "toInteger" => system_metadata("Integer"),
            "toString" | "upper" | "lower" | "substring" | "trim" => system_metadata("String"),
            "not" | "exists" | "empty" | "is" | "isDistinct" => system_metadata("Boolean"),
            _ => AnalysisMetadata::new(),
        })
    }

    /// Check if a function name is a string function that requires string input
    fn is_string_function(name: &str) -> bool {
        matches!(
            name,
            "startsWith"
                | "endsWith"
                | "contains"
                | "matches"
                | "replaceMatches"
                | "replace"
                | "length"
                | "substring"
                | "upper"
                | "lower"
                | "toChars"
                | "indexOf"
                | "lastIndexOf"
                | "trim"
                | "split"
                | "join"
                | "encode"
                | "decode"
        )
    }

    /// Check if a type is compatible with string functions
    fn is_string_compatible_type(type_info: &TypeInfo) -> bool {
        let type_name = type_info
            .name
            .as_deref()
            .unwrap_or(&type_info.type_name)
            .to_lowercase();
        matches!(
            type_name.as_str(),
            "string"
                | "system.string"
                | "fhir.string"
                | "code"
                | "id"
                | "uri"
                | "url"
                | "canonical"
                | "markdown"
                | "oid"
                | "uuid"
                | "base64binary"
        )
    }

    /// Resolve the type of an expression node
    async fn resolve_node_type(&self, expr: &ExpressionNode) -> Option<TypeInfo> {
        match expr {
            ExpressionNode::Identifier(id) => {
                if let Ok(Some(info)) = self.model_provider.get_type(&id.name).await {
                    Some(info)
                } else if let Some(ref input_type) = self.input_type {
                    // Try to get element type from model provider
                    self.model_provider
                        .get_element_type(input_type, &id.name)
                        .await
                        .ok()
                        .flatten()
                } else {
                    None
                }
            }
            ExpressionNode::PropertyAccess(prop) => {
                // Recursively resolve object type, then get property type
                let object_type = Box::pin(self.resolve_node_type(&prop.object)).await;
                if let Some(obj_type) = object_type {
                    self.model_provider
                        .get_element_type(&obj_type, &prop.property)
                        .await
                        .ok()
                        .flatten()
                } else {
                    None
                }
            }
            ExpressionNode::MethodCall(method) => {
                // Return the type of the object the method is called on
                Box::pin(self.resolve_node_type(&method.object)).await
            }
            ExpressionNode::Literal(lit) => {
                // Literals have known types
                let type_name = match &lit.value {
                    LiteralValue::String(_) => "string",
                    LiteralValue::Integer(_) => "integer",
                    LiteralValue::Decimal(_) => "decimal",
                    LiteralValue::Boolean(_) => "boolean",
                    _ => "Any",
                };
                Some(TypeInfo {
                    type_name: type_name.to_string(),
                    singleton: Some(true),
                    is_empty: Some(false),
                    namespace: Some("System".to_string()),
                    name: Some(type_name.to_string()),
                })
            }
            _ => None,
        }
    }

    /// Reset analyzer state
    pub fn reset(&mut self) {
        self.input_type = None;
        self.is_chain_head = true;
    }

    /// Check if an expression contains union operations (creates collections)
    fn contains_union_operation(&self, expr: &ExpressionNode) -> bool {
        contains_union_operation(expr)
    }
}

fn system_metadata(name: &str) -> AnalysisMetadata {
    AnalysisMetadata::with_type_info(TypeInfo::system_type(name.into(), true))
}

fn contains_union_operation(expr: &ExpressionNode) -> bool {
    match expr {
        ExpressionNode::Union(_) => true,
        ExpressionNode::BinaryOperation(binary_op) => {
            contains_union_operation(&binary_op.left) || contains_union_operation(&binary_op.right)
        }
        ExpressionNode::FunctionCall(func_call) => {
            func_call.arguments.iter().any(contains_union_operation)
        }
        ExpressionNode::MethodCall(method_call) => {
            contains_union_operation(&method_call.object)
                || method_call.arguments.iter().any(contains_union_operation)
        }
        ExpressionNode::PropertyAccess(prop_access) => {
            contains_union_operation(&prop_access.object)
        }
        ExpressionNode::Literal(_) | ExpressionNode::Identifier(_) => false,
        _ => false,
    }
}

/// Enhanced parsing result that includes semantic analysis
#[derive(Debug, Clone)]
pub struct AnalyzedParseResult {
    /// The parsed AST
    pub ast: Option<ExpressionNode>,
    /// Semantic analysis results
    pub analysis: ExpressionAnalysis,
    /// Whether parsing succeeded
    pub success: bool,
}

impl AnalyzedParseResult {
    /// Create successful result
    pub fn success(ast: ExpressionNode, analysis: ExpressionAnalysis) -> Self {
        Self {
            ast: Some(ast),
            analysis,
            success: true,
        }
    }

    /// Create failed result
    pub fn failure(analysis: ExpressionAnalysis) -> Self {
        Self {
            ast: None,
            analysis,
            success: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::ExpressionNode;
    use octofhir_fhir_model::EmptyModelProvider;

    #[tokio::test]
    async fn test_semantic_analyzer_creation() {
        let model_provider = Arc::new(EmptyModelProvider);
        let analyzer = SemanticAnalyzer::new(model_provider);
        assert!(analyzer.input_type.is_none());
        assert!(analyzer.is_chain_head);
    }

    #[tokio::test]
    async fn test_resource_type_analysis() {
        let model_provider = Arc::new(EmptyModelProvider);
        let mut analyzer = SemanticAnalyzer::new(model_provider);

        let identifier = ExpressionNode::identifier("Patient");
        let result = analyzer
            .analyze_expression(&identifier, None)
            .await
            .unwrap();

        // Should succeed for known resource type
        assert!(result.success);
    }

    #[test]
    fn test_string_distance() {
        let model_provider = Arc::new(EmptyModelProvider);
        let analyzer = SemanticAnalyzer::new(model_provider);

        assert_eq!(analyzer.string_distance("test", "test"), 0);
        assert_eq!(analyzer.string_distance("test", "best"), 1);
        assert_eq!(analyzer.string_distance("kitten", "sitting"), 3);
    }
}
