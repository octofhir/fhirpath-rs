//! FHIRPath expression evaluator implementation
//!
//! This module provides the main Evaluator struct that replaces the stub implementation
//! with a registry-based architecture for operators and functions.

use async_recursion::async_recursion;
use std::sync::Arc;

use super::context::EvaluationContext;
use super::result::{EvaluationResult, EvaluationResultWithMetadata};
use crate::ast::ExpressionNode;
use crate::core::trace::SharedTraceProvider;
use crate::core::types::deferred::{PendingExtensions, SharedString, parse_extensions};
use crate::core::{Collection, FhirPathError, FhirPathValue, ModelProvider, Result};
use crate::evaluator::operations::union_operator::UnionOperatorEvaluator;
use crate::evaluator::operator_registry::OperationEvaluator;
use octofhir_fhir_model::{TerminologyProvider, ValidationProvider};

use super::function_registry::FunctionRegistry;
use super::operator_registry::OperatorRegistry;

/// The type part of a choice property name (`Quantity` in `valueQuantity`): the FHIR
/// datatypes an element `x[x]` can have, R4 to R5. Sorted, for a binary search.
const CHOICE_TYPE_SUFFIXES: &[&str] = &[
    "Address",
    "Age",
    "Annotation",
    "Attachment",
    "Availability",
    "Base64Binary",
    "Boolean",
    "Canonical",
    "Code",
    "CodeableConcept",
    "CodeableReference",
    "Coding",
    "ContactDetail",
    "ContactPoint",
    "Contributor",
    "Count",
    "DataRequirement",
    "Date",
    "DateTime",
    "Decimal",
    "Distance",
    "Dosage",
    "Duration",
    "Expression",
    "ExtendedContactDetail",
    "HumanName",
    "Id",
    "Identifier",
    "Instant",
    "Integer",
    "Integer64",
    "Markdown",
    "Meta",
    "Money",
    "Oid",
    "ParameterDefinition",
    "Period",
    "PositiveInt",
    "Quantity",
    "Range",
    "Ratio",
    "RatioRange",
    "Reference",
    "RelatedArtifact",
    "SampledData",
    "Signature",
    "String",
    "Time",
    "Timing",
    "TriggerDefinition",
    "UnsignedInt",
    "Uri",
    "Url",
    "UsageContext",
    "Uuid",
];

/// Main FHIRPath expression evaluator with registry-based architecture
pub struct Evaluator {
    /// Registry for operators (=, +, -, etc.)
    pub(super) operator_registry: Arc<OperatorRegistry>,
    /// Registry for functions (count(), where(), select(), etc.)
    pub(super) function_registry: Arc<FunctionRegistry>,
    /// Model provider for type information
    model_provider: Arc<dyn ModelProvider + Send + Sync>,
    /// Optional terminology provider for terminology functions
    terminology_provider: Option<Arc<dyn TerminologyProvider>>,
    /// Optional validation provider for profile validation functions
    validation_provider: Option<Arc<dyn ValidationProvider>>,
    /// Optional trace provider for trace function
    trace_provider: Option<SharedTraceProvider>,
}

impl Evaluator {
    /// Create a new evaluator with the provided registries and providers
    pub fn new(
        operator_registry: Arc<OperatorRegistry>,
        function_registry: Arc<FunctionRegistry>,
        model_provider: Arc<dyn ModelProvider + Send + Sync>,
        terminology_provider: Option<Arc<dyn TerminologyProvider>>,
    ) -> Self {
        Self {
            operator_registry,
            function_registry,
            model_provider,
            terminology_provider,
            validation_provider: None,
            trace_provider: None,
        }
    }

    /// Get the function registry
    pub fn function_registry(&self) -> &Arc<FunctionRegistry> {
        &self.function_registry
    }

    /// Get the operator registry
    pub fn operator_registry(&self) -> &Arc<OperatorRegistry> {
        &self.operator_registry
    }

    /// Get the model provider
    pub fn model_provider(&self) -> Arc<dyn ModelProvider + Send + Sync> {
        self.model_provider.clone()
    }

    /// Get the terminology provider
    pub fn terminology_provider(&self) -> Option<Arc<dyn TerminologyProvider>> {
        self.terminology_provider.clone()
    }

    /// Add terminology provider to the evaluator
    pub fn with_terminology_provider(mut self, provider: Arc<dyn TerminologyProvider>) -> Self {
        self.terminology_provider = Some(provider);
        self
    }

    /// Add validation provider to the evaluator
    pub fn with_validation_provider(mut self, provider: Arc<dyn ValidationProvider>) -> Self {
        self.validation_provider = Some(provider);
        self
    }

    /// Get the trace provider
    pub fn trace_provider(&self) -> Option<SharedTraceProvider> {
        self.trace_provider.clone()
    }

    /// Add trace provider to the evaluator
    pub fn with_trace_provider(mut self, provider: SharedTraceProvider) -> Self {
        self.trace_provider = Some(provider);
        self
    }

    /// Evaluate an AST node within the given context
    #[cfg(test)]
    pub(super) async fn evaluate_reference(
        &self,
        node: &ExpressionNode,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        self.evaluate_node_inner(node, context).await
    }

    /// Evaluate an AST with the stack machine. Retain a compiled plan to avoid compilation here.
    pub async fn evaluate_node(
        &self,
        node: &ExpressionNode,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        context
            .value_limits()
            .check_values(context.input_collection())?;
        if context.debug_recorder().is_some() {
            return self.evaluate_node_inner(node, context).await;
        }
        let program = super::vm::Program::compile(Arc::new(node.clone()), self);
        super::vm::run(program, self, context).await
    }

    fn is_this_variable(node: &ExpressionNode) -> bool {
        match node {
            ExpressionNode::Variable(variable) => {
                variable.name == "$this" || variable.name == "this"
            }
            ExpressionNode::Parenthesized(inner) => Self::is_this_variable(inner),
            _ => false,
        }
    }

    pub(super) fn is_reference_type_check(node: &ExpressionNode) -> bool {
        match node {
            ExpressionNode::TypeCheck(check) => {
                check.target_type == "Reference" && Self::is_this_variable(&check.expression)
            }
            ExpressionNode::Parenthesized(inner) => Self::is_reference_type_check(inner),
            _ => false,
        }
    }

    pub(super) fn descendants_receiver(node: &ExpressionNode) -> Option<&ExpressionNode> {
        match node {
            ExpressionNode::MethodCall(method_call)
                if method_call.method == "descendants" && method_call.arguments.is_empty() =>
            {
                Some(&method_call.object)
            }
            ExpressionNode::Parenthesized(inner) => Self::descendants_receiver(inner),
            _ => None,
        }
    }

    pub(super) fn collect_reference_descendants(
        &self,
        root: &crate::core::node::FhirNode,
        results: &mut Vec<FhirPathValue>,
    ) {
        use crate::core::node::FhirNode;
        let mut stack: Vec<&FhirNode> = vec![root];
        while let Some(value) = stack.pop() {
            match value {
                FhirNode::Object(_) => {
                    let is_resource = value.get("resourceType").and_then(|v| v.as_str()).is_some();
                    if !is_resource && value.get("reference").is_some() {
                        let type_info = Arc::new(crate::core::model_provider::TypeInfo {
                            type_name: "Reference".to_string(),
                            singleton: Some(true),
                            namespace: Some("FHIR".to_string()),
                            name: Some("Reference".to_string()),
                            is_empty: Some(false),
                        });
                        results.push(FhirPathValue::Resource(value.clone(), type_info, None));
                    }
                    for (_k, child) in value.entries() {
                        if child.is_object() || child.is_array() {
                            stack.push(child);
                        }
                    }
                }
                FhirNode::Array(arr) => {
                    for item in arr.iter() {
                        if item.is_object() || item.is_array() {
                            stack.push(item);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    async fn try_evaluate_descendants_reference_where(
        &self,
        method_call: &crate::ast::expression::MethodCallNode,
        context: &EvaluationContext,
    ) -> Result<Option<EvaluationResult>> {
        if method_call.method != "where" || method_call.arguments.len() != 1 {
            return Ok(None);
        }

        if !Self::is_reference_type_check(&method_call.arguments[0]) {
            return Ok(None);
        }

        let receiver = match Self::descendants_receiver(&method_call.object) {
            Some(receiver) => receiver,
            None => return Ok(None),
        };

        let receiver_result = self.evaluate_node_inner(receiver, context).await?;
        let mut results = Vec::new();
        for item in receiver_result.value.iter() {
            if let FhirPathValue::Resource(json, _, _) = item {
                self.collect_reference_descendants(json, &mut results);
            }
        }

        Ok(Some(EvaluationResult {
            value: Collection::from(results),
        }))
    }

    /// Inner evaluation method to handle recursion
    async fn evaluate_node_inner(
        &self,
        node: &ExpressionNode,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        let recorder = context.debug_recorder();
        if let Some(recorder) = &recorder {
            recorder.enter(node, context);
        }
        let result = self.evaluate_tree(node, context).await.and_then(|result| {
            context.value_limits().check_values(&result.value)?;
            Ok(result)
        });
        if let Some(recorder) = recorder {
            recorder.exit(node, &result);
        }
        result
    }

    #[async_recursion]
    async fn evaluate_tree(
        &self,
        node: &ExpressionNode,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        // An enclosing lambda may have already evaluated this exact subexpression
        // because it does not depend on the item being iterated.
        if context.hoist_scope().is_some()
            && let Some(value) = context.hoisted_value(node as *const ExpressionNode as usize)
        {
            return Ok(EvaluationResult { value });
        }

        match node {
            ExpressionNode::Literal(literal_node) => {
                // Convert literal to FhirPathValue
                let value = self.evaluate_literal(&literal_node.value)?;
                Ok(EvaluationResult {
                    value: Collection::single(value),
                })
            }
            ExpressionNode::Identifier(identifier_node) => {
                // Navigate to property on input collection
                self.evaluate_path(&identifier_node.name, context).await
            }
            ExpressionNode::BinaryOperation(binary_op) => {
                // Evaluate the left operand first: for the logical operators it
                // can already decide the result, in which case the right operand
                // must not be evaluated at all (see `short_circuit`).
                let left_result = self.evaluate_node_inner(&binary_op.left, context).await?;

                if let Some(value) = Self::short_circuit(&binary_op.operator, &left_result.value) {
                    return Ok(EvaluationResult {
                        value: Collection::single(value),
                    });
                }

                let right_result = self.evaluate_node_inner(&binary_op.right, context).await?;

                // Dispatch to operator registry
                self.evaluate_binary_operation(
                    &binary_op.operator,
                    left_result.value,
                    right_result.value,
                    context,
                )
                .await
            }
            ExpressionNode::UnaryOperation(unary_op) => {
                // Evaluate operand first
                let operand_result = self.evaluate_node_inner(&unary_op.operand, context).await?;

                // Dispatch to operator registry for unary operations
                self.evaluate_unary_operation(&unary_op.operator, operand_result.value, context)
                    .await
            }
            ExpressionNode::FunctionCall(function_call) => {
                // Dispatch to function registry
                self.evaluate_function_call(
                    &function_call.name,
                    &function_call.arguments,
                    context,
                    None,
                )
                .await
            }
            ExpressionNode::IndexAccess(index_access) => {
                // Evaluate collection first, then apply index
                let collection_result = self
                    .evaluate_node_inner(&index_access.object, context)
                    .await?;
                let index_result = self
                    .evaluate_node_inner(&index_access.index, context)
                    .await?;

                self.evaluate_index_operation(collection_result.value, index_result.value)
                    .await
            }
            ExpressionNode::PropertyAccess(property_access) => {
                // Evaluate object first, then navigate to member
                let object_result = self
                    .evaluate_node_inner(&property_access.object, context)
                    .await?;
                self.evaluate_path_from(&property_access.property, &object_result.value, context)
                    .await
            }
            ExpressionNode::MethodCall(method_call) => {
                if let Some(result) = self
                    .try_evaluate_descendants_reference_where(method_call, context)
                    .await?
                {
                    return Ok(result);
                }

                // Evaluate receiver first, then call method with receiver as input
                let object_result = self
                    .evaluate_node_inner(&method_call.object, context)
                    .await?;

                self.evaluate_function_call(
                    &method_call.method,
                    &method_call.arguments,
                    context,
                    Some(object_result.value),
                )
                .await
            }
            ExpressionNode::Collection(collection_node) => {
                // Evaluate collection literal
                self.evaluate_collection(&collection_node.elements, context)
                    .await
            }
            ExpressionNode::InstanceSelector(selector) => {
                self.evaluate_instance_selector(selector, None, context)
                    .await
            }
            ExpressionNode::Variable(variable_node) => {
                // Evaluate variable access ($this, $index, $total, user variables)
                self.evaluate_variable(&variable_node.name, context).await
            }
            ExpressionNode::Parenthesized(expr) => self.evaluate_node_inner(expr, context).await,
            ExpressionNode::Union(union_node) => {
                // Each side of union should be evaluated in separate child contexts
                // Variables defined in one side should not be visible to the other side
                // but variables defined within each side should be preserved for that side
                // Use nest() to preserve parent variables like $this
                let left_context = context.nest();
                let right_context = context.nest();

                let left_result = self
                    .evaluate_node_inner(&union_node.left, &left_context)
                    .await?;
                let right_result = self
                    .evaluate_node_inner(&union_node.right, &right_context)
                    .await?;

                self.evaluate_union_operator(left_result.value, right_result.value, context)
                    .await
            }
            ExpressionNode::TypeCheck(type_check) => {
                // Evaluate the expression being type-checked
                let expression_result = self
                    .evaluate_node_inner(&type_check.expression, context)
                    .await?;

                // Create an identifier node for the type name to pass to the is function
                let type_arg = ExpressionNode::Identifier(crate::ast::expression::IdentifierNode {
                    name: type_check.target_type.clone(),
                    location: None,
                });

                // Delegate to the is function
                self.evaluate_function_call(
                    "is",
                    &[type_arg],
                    context,
                    Some(expression_result.value),
                )
                .await
            }
            ExpressionNode::TypeCast(type_cast) => {
                // Evaluate the expression being type-casted
                let expression_result = self
                    .evaluate_node_inner(&type_cast.expression, context)
                    .await?;

                // Create an identifier node for the type name to pass to the as function
                let type_arg = ExpressionNode::Identifier(crate::ast::expression::IdentifierNode {
                    name: type_cast.target_type.clone(),
                    location: None,
                });
                // Delegate to the as function
                self.evaluate_function_call(
                    "as",
                    &[type_arg],
                    context,
                    Some(expression_result.value),
                )
                .await
            }
            _ => Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                format!("Expression type not yet implemented: {node:?}"),
            )),
        }
    }

    /// Evaluate an AST node with metadata collection
    pub async fn evaluate_node_with_metadata(
        &self,
        node: &ExpressionNode,
        context: &EvaluationContext,
    ) -> Result<EvaluationResultWithMetadata> {
        context
            .value_limits()
            .check_values(context.input_collection())?;
        // The metadata walker evaluates receivers before their method calls.
        // Capture paths from the root, just as the VM does.
        if super::vm::calls_pathname(node) {
            context.enable_path_tracking();
        }
        // Create metadata collector for this evaluation session
        let metadata_collector = Arc::new(super::metadata_collector::MetadataCollector::new());

        // Evaluate with metadata collection
        let result = self
            .evaluate_node_with_collector(node, context, &metadata_collector, 0)
            .await?;

        let metadata_summary = metadata_collector.generate_summary();

        Ok(EvaluationResultWithMetadata::new(result, metadata_summary))
    }

    fn node_kind(node: &ExpressionNode) -> &'static str {
        match node {
            ExpressionNode::Literal(_) => "Literal",
            ExpressionNode::Identifier(_) => "Identifier",
            ExpressionNode::BinaryOperation(_) => "BinaryOperation",
            ExpressionNode::UnaryOperation(_) => "UnaryOperation",
            ExpressionNode::FunctionCall(_) => "FunctionCall",
            ExpressionNode::IndexAccess(_) => "IndexAccess",
            ExpressionNode::PropertyAccess(_) => "PropertyAccess",
            ExpressionNode::MethodCall(_) => "MethodCall",
            ExpressionNode::Collection(_) => "Collection",
            ExpressionNode::InstanceSelector(_) => "InstanceSelector",
            ExpressionNode::Variable(_) => "Variable",
            ExpressionNode::Parenthesized(_) => "Parenthesized",
            ExpressionNode::Union(_) => "Union",
            ExpressionNode::TypeCheck(_) => "TypeCheck",
            ExpressionNode::TypeCast(_) => "TypeCast",
            _ => "Unknown",
        }
    }

    /// Evaluate an AST node with metadata collection tracking
    #[async_recursion]
    async fn evaluate_node_with_collector(
        &self,
        node: &ExpressionNode,
        context: &EvaluationContext,
        collector: &Arc<super::metadata_collector::MetadataCollector>,
        depth: usize,
    ) -> Result<EvaluationResult> {
        use super::metadata_collector::{NodeEvaluationInfo, TraceEvent};
        use std::time::Instant;

        let start_time = Instant::now();
        let node_type = Self::node_kind(node).to_string();
        let evaluation_id = collector.next_evaluation_id();

        // Record evaluation start
        collector.record_trace_event(TraceEvent::EvaluationStart {
            node_type: node_type.clone(),
            input_count: context.input_collection().len(),
            depth,
            timestamp: start_time.elapsed(),
        });

        // Update depth statistics
        collector.update_depth_stats(depth);

        // Perform the actual evaluation
        let result = match node {
            ExpressionNode::Literal(literal_node) => {
                let value = self.evaluate_literal(&literal_node.value)?;
                Ok(EvaluationResult {
                    value: Collection::single(value),
                })
            }
            ExpressionNode::Identifier(identifier_node) => {
                // Record property access timing
                let prop_start = Instant::now();
                let result = self.evaluate_path(&identifier_node.name, context).await;
                let prop_time = prop_start.elapsed();
                collector.record_property_timing(
                    &identifier_node.name,
                    prop_time,
                    std::time::Duration::ZERO,
                );

                // Record property access trace
                collector.record_trace_event(TraceEvent::PropertyAccess {
                    property_name: identifier_node.name.clone(),
                    input_count: context.input_collection().len(),
                    timestamp: start_time.elapsed(),
                });

                result
            }
            ExpressionNode::BinaryOperation(binary_op) => {
                let left_result = self
                    .evaluate_node_with_collector(&binary_op.left, context, collector, depth + 1)
                    .await?;

                // The left operand can already decide a logical operator; the
                // right operand must not be evaluated in that case.
                if let Some(value) = Self::short_circuit(&binary_op.operator, &left_result.value) {
                    return Ok(EvaluationResult {
                        value: Collection::single(value),
                    });
                }

                let right_result = self
                    .evaluate_node_with_collector(&binary_op.right, context, collector, depth + 1)
                    .await?;

                // Record counts before moving values
                let left_count = left_result.value.len();
                let right_count = right_result.value.len();

                // Record operator timing
                let op_start = Instant::now();
                let result = self
                    .evaluate_binary_operation(
                        &binary_op.operator,
                        left_result.value,
                        right_result.value,
                        context,
                    )
                    .await;
                let op_time = op_start.elapsed();
                collector.record_operator_timing(&format!("{:?}", binary_op.operator), op_time);

                // Record operator trace
                collector.record_trace_event(TraceEvent::OperatorEvaluation {
                    operator: format!("{:?}", binary_op.operator),
                    left_count,
                    right_count,
                    timestamp: start_time.elapsed(),
                });

                result
            }
            ExpressionNode::UnaryOperation(unary_op) => {
                let operand_result = self
                    .evaluate_node_with_collector(&unary_op.operand, context, collector, depth + 1)
                    .await?;

                // Record operator timing
                let op_start = Instant::now();
                let result = self
                    .evaluate_unary_operation(&unary_op.operator, operand_result.value, context)
                    .await;
                let op_time = op_start.elapsed();
                collector.record_operator_timing(&format!("{:?}", unary_op.operator), op_time);

                result
            }
            ExpressionNode::FunctionCall(function_call) => {
                // Record function timing
                let func_start = Instant::now();
                let result = self
                    .evaluate_function_call(
                        &function_call.name,
                        &function_call.arguments,
                        context,
                        None,
                    )
                    .await;
                let func_time = func_start.elapsed();
                collector.record_function_timing(&function_call.name, func_time);

                // Record function call trace
                collector.record_trace_event(TraceEvent::FunctionCall {
                    function_name: function_call.name.clone(),
                    input_count: context.input_collection().len(),
                    parameter_count: function_call.arguments.len(),
                    timestamp: start_time.elapsed(),
                });

                result
            }
            ExpressionNode::IndexAccess(index_access) => {
                let collection_result = self
                    .evaluate_node_with_collector(
                        &index_access.object,
                        context,
                        collector,
                        depth + 1,
                    )
                    .await?;
                let index_result = self
                    .evaluate_node_with_collector(
                        &index_access.index,
                        context,
                        collector,
                        depth + 1,
                    )
                    .await?;

                self.evaluate_index_operation(collection_result.value, index_result.value)
                    .await
            }
            ExpressionNode::PropertyAccess(property_access) => {
                let object_result = self
                    .evaluate_node_with_collector(
                        &property_access.object,
                        context,
                        collector,
                        depth + 1,
                    )
                    .await?;
                // Record property access timing
                let prop_start = Instant::now();
                let result = self
                    .evaluate_path_from(&property_access.property, &object_result.value, context)
                    .await;
                let prop_time = prop_start.elapsed();
                collector.record_property_timing(
                    &property_access.property,
                    prop_time,
                    std::time::Duration::ZERO,
                );

                result
            }
            ExpressionNode::MethodCall(method_call) => {
                let object_result = self
                    .evaluate_node_with_collector(
                        &method_call.object,
                        context,
                        collector,
                        depth + 1,
                    )
                    .await?;
                // Record method call timing
                let method_start = Instant::now();
                let result = self
                    .evaluate_function_call(
                        &method_call.method,
                        &method_call.arguments,
                        context,
                        Some(object_result.value),
                    )
                    .await;
                let method_time = method_start.elapsed();
                collector.record_function_timing(&method_call.method, method_time);

                result
            }
            ExpressionNode::Collection(collection_node) => {
                self.evaluate_collection(&collection_node.elements, context)
                    .await
            }
            ExpressionNode::InstanceSelector(selector) => {
                self.evaluate_instance_selector(selector, None, context)
                    .await
            }
            ExpressionNode::Variable(variable_node) => {
                self.evaluate_variable(&variable_node.name, context).await
            }
            ExpressionNode::Parenthesized(expr) => {
                self.evaluate_node_with_collector(expr, context, collector, depth)
                    .await
            }
            ExpressionNode::Union(union_node) => {
                // Each side of union should be evaluated in separate child contexts
                // Variables defined in one side should not be visible to the other side
                // but variables defined within each side should be preserved for that side
                // Use nest() to preserve parent variables like $this
                let left_context = context.nest();
                let right_context = context.nest();

                let left_result = self
                    .evaluate_node_with_collector(
                        &union_node.left,
                        &left_context,
                        collector,
                        depth + 1,
                    )
                    .await?;
                let right_result = self
                    .evaluate_node_with_collector(
                        &union_node.right,
                        &right_context,
                        collector,
                        depth + 1,
                    )
                    .await?;

                self.evaluate_union_operator(left_result.value, right_result.value, context)
                    .await
            }
            ExpressionNode::TypeCheck(type_check) => {
                // Evaluate the expression being type-checked
                let expression_result = self
                    .evaluate_node_with_collector(
                        &type_check.expression,
                        context,
                        collector,
                        depth + 1,
                    )
                    .await?;

                // Create an identifier node for the type name to pass to the is function
                let type_arg = ExpressionNode::Identifier(crate::ast::expression::IdentifierNode {
                    name: type_check.target_type.clone(),
                    location: None,
                });

                // Record type check timing
                let type_check_start = Instant::now();
                let result = self
                    .evaluate_function_call(
                        "is",
                        &[type_arg],
                        context,
                        Some(expression_result.value),
                    )
                    .await;
                let type_check_time = type_check_start.elapsed();
                collector.record_function_timing("is", type_check_time);

                result
            }
            ExpressionNode::TypeCast(type_cast) => {
                // Evaluate the expression being type-casted
                let expression_result = self
                    .evaluate_node_with_collector(
                        &type_cast.expression,
                        context,
                        collector,
                        depth + 1,
                    )
                    .await?;

                // Create an identifier node for the type name to pass to the as function
                let type_arg = ExpressionNode::Identifier(crate::ast::expression::IdentifierNode {
                    name: type_cast.target_type.clone(),
                    location: None,
                });
                // Record type cast timing
                let type_cast_start = Instant::now();
                let result = self
                    .evaluate_function_call(
                        "as",
                        &[type_arg],
                        context,
                        Some(expression_result.value),
                    )
                    .await;
                let type_cast_time = type_cast_start.elapsed();
                collector.record_function_timing("as", type_cast_time);

                result
            }
            _ => Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                format!("Expression type not yet implemented: {node:?}"),
            )),
        };

        let result = result.and_then(|result| {
            context.value_limits().check_values(&result.value)?;
            Ok(result)
        });

        // Record execution time and result
        let execution_time = start_time.elapsed();
        let (output_count, error_msg) = match &result {
            Ok(res) => (res.value.len(), None),
            Err(err) => (0, Some(err.to_string())),
        };

        // Record node evaluation info
        collector.record_node_evaluation(NodeEvaluationInfo {
            node_type: node_type.clone(),
            node_location: None, // TODO: Add source location when parser provides it
            input_count: context.input_collection().len(),
            output_count,
            execution_time,
            error: error_msg,
            input_types: context
                .input_collection()
                .iter()
                .map(|v| {
                    format!("{v:?}")
                        .split('(')
                        .next()
                        .unwrap_or("Unknown")
                        .to_string()
                })
                .collect(),
            output_types: result
                .as_ref()
                .map(|res| {
                    res.value
                        .iter()
                        .map(|v| {
                            format!("{v:?}")
                                .split('(')
                                .next()
                                .unwrap_or("Unknown")
                                .to_string()
                        })
                        .collect()
                })
                .unwrap_or_default(),
            depth,
            evaluation_id,
        });

        // Record evaluation end
        collector.record_trace_event(TraceEvent::EvaluationEnd {
            node_type,
            execution_time,
            success: result.is_ok(),
            output_count,
            timestamp: start_time.elapsed(),
        });

        result
    }

    /// Evaluate a literal value
    pub(super) fn evaluate_literal(
        &self,
        literal: &crate::ast::LiteralValue,
    ) -> Result<FhirPathValue> {
        use crate::ast::LiteralValue;

        match literal {
            LiteralValue::Boolean(b) => Ok(FhirPathValue::boolean(*b)),
            LiteralValue::Integer(i) => Ok(FhirPathValue::integer(*i)),
            LiteralValue::Long(i) => Ok(FhirPathValue::long(*i)),
            LiteralValue::Decimal(d) => Ok(FhirPathValue::decimal(*d)),
            LiteralValue::String(s) => Ok(FhirPathValue::string(s.clone())),
            LiteralValue::Date(date) => Ok(FhirPathValue::date(date.clone())),
            LiteralValue::DateTime(datetime) => Ok(FhirPathValue::datetime(datetime.clone())),
            LiteralValue::Time(time) => Ok(FhirPathValue::time(time.clone())),
            LiteralValue::Quantity { value, unit } => Ok(FhirPathValue::quantity_with_components(
                *value,
                unit.clone(),
                unit.clone(),
                None,
            )),
        }
    }

    /// Evaluate a path navigation (property access) with enhanced ModelProvider integration
    /// Give the values navigated from `parent` along `name` their [`ValueOrigin`]: the
    /// parent's origin (the root resource's type when `parent` is the root) plus `name`
    /// and, for an array element, its index. Values of a parent with no known place in
    /// the root resource (computed objects, resolved references) get none.
    fn attach_origins(
        parent: &FhirPathValue,
        name: &str,
        context: &EvaluationContext,
        children: &mut [FhirPathValue],
    ) {
        use crate::core::ValueOrigin;
        if !context.tracks_paths() {
            return;
        }
        let FhirPathValue::Resource(node, type_info, _) = parent else {
            return;
        };
        if children.is_empty() {
            return;
        }
        let parent_origin = match parent.origin() {
            Some(origin) => origin.clone(),
            None => {
                let is_root = context.root_resource_value().is_some_and(|root| {
                    matches!(&root, FhirPathValue::Resource(root_node, _, _)
                        if root_node.identity().is_some() && root_node.identity() == node.identity())
                });
                if !is_root {
                    return;
                }
                let root_name = node
                    .get("resourceType")
                    .and_then(crate::core::node::FhirNode::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| type_info.type_name.clone());
                ValueOrigin::root(root_name)
            }
        };
        // The JSON key holding the element: the name itself, or `name` + type for a choice.
        let element = node.get(name).or_else(|| {
            node.entries()
                .find(|(key, _)| {
                    key.len() > name.len()
                        && key.starts_with(name)
                        && key[name.len()..].starts_with(|c: char| c.is_ascii_uppercase())
                })
                .map(|(_, value)| value)
        });
        let Some(element) = element else {
            return;
        };
        let name: std::sync::Arc<str> = name.into();
        match element.as_array() {
            None if children.len() == 1 => {
                children[0].set_origin(parent_origin.child(name, None));
            }
            None => {}
            Some(items) => {
                // Values come in array order; `null` entries (a primitive with only an
                // extension) may or may not have produced one.
                let positions: Vec<usize> = if children.len() == items.len() {
                    (0..items.len()).collect()
                } else {
                    items
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| !item.is_null())
                        .map(|(i, _)| i)
                        .collect()
                };
                if positions.len() == children.len() {
                    for (child, index) in children.iter_mut().zip(positions) {
                        child.set_origin(parent_origin.child(name.clone(), Some(index)));
                    }
                }
            }
        }
    }

    /// Only called for the finite set of primitive names accepted by
    /// is_primitive_type. Never intern arbitrary user keys or provider types.
    fn primitive_fallback_type(name: &str) -> Arc<crate::core::model_provider::TypeInfo> {
        use crate::core::model_provider::TypeInfo;
        use std::sync::LazyLock;
        static TYPES: LazyLock<papaya::HashMap<String, Arc<TypeInfo>>> =
            LazyLock::new(papaya::HashMap::new);
        debug_assert!(crate::typing::is_primitive_type(name));
        let types = TYPES.pin();
        if let Some(ty) = types.get(name) {
            return ty.clone();
        }
        types
            .get_or_insert_with(name.to_owned(), || {
                Arc::new(TypeInfo {
                    type_name: name.to_owned(),
                    singleton: Some(true),
                    namespace: Some("FHIR".into()),
                    name: Some(name.to_owned()),
                    is_empty: Some(false),
                })
            })
            .clone()
    }

    pub(super) async fn evaluate_path(
        &self,
        identifier: &str,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        self.evaluate_path_from(identifier, context.input_collection(), context)
            .await
    }

    pub(super) async fn evaluate_path_from(
        &self,
        identifier: &str,
        input: &Collection,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        if identifier == "extension"
            && !context.tracks_paths()
            && let Some(value) = input.projected_extensions(None)
        {
            return Ok(EvaluationResult { value });
        }
        use crate::core::node::FhirNode;
        // Keep a homogeneous prefix compact. Once an ordinary value is
        // emitted, all following values use the original ordered buffer.
        let mut strings: Vec<SharedString> = Vec::new();
        let mut pending = PendingExtensions::default();
        // Check if identifier starts with capital letter (potential resource type)
        let is_resource_type_check = identifier
            .chars()
            .next()
            .map(|c| c.is_uppercase())
            .unwrap_or(false);

        let mut result_values = smallvec::SmallVec::<[FhirPathValue; 1]>::new();

        // An undeclared scalar named after a FHIR primitive (e.g. id)
        // has the same fallback type across this projection.
        let mut primitive_fallback = None;
        let mut unknown_fallback = None;
        // Repeating siblings often share one declared type. Keep only the
        // last normalized element type, local to this projection.
        let mut flattened_type = None;
        // A projection has one property and one provider. Siblings with
        // the same parent type share its declaration (including absence).
        // Keep it local: ordinary providers can change between evaluations.
        let mut previous_parent = None;
        let mut declared_element_type = None;
        for (position, item) in input.iter().enumerate() {
            let owned_start = result_values.len();
            let start = strings.len() + owned_start;
            match item {
                FhirPathValue::Resource(json, type_info, _) => {
                    // Handle resource type validation when identifier starts with capital letter
                    if is_resource_type_check {
                        // Extract resourceType from JSON
                        let actual_resource_type = json
                            .get("resourceType")
                            .and_then(|rt| rt.as_str())
                            .ok_or_else(|| {
                                FhirPathError::evaluation_error(
                                    crate::core::error_code::FP0054,
                                    "Resource does not have a resourceType field".to_string(),
                                )
                            })?;

                        // Validate that the resource type matches the identifier
                        if actual_resource_type == identifier {
                            // Resource type matches - return the resource with proper type info
                            let resource_type_info = self
                                .model_provider
                                .get_type(identifier)
                                .await
                                .map_err(|e| {
                                    FhirPathError::evaluation_error(
                                        crate::core::error_code::FP0054,
                                        format!(
                                            "ModelProvider error getting type '{identifier}': {e}"
                                        ),
                                    )
                                })?
                                .unwrap_or_else(|| crate::core::model_provider::TypeInfo {
                                    type_name: identifier.to_string(),
                                    singleton: Some(true),
                                    namespace: Some("FHIR".to_string()),
                                    name: Some(identifier.to_string()),
                                    is_empty: Some(false),
                                });

                            let mut resource_value = FhirPathValue::Resource(
                                json.clone(),
                                std::sync::Arc::new(resource_type_info),
                                None,
                            );
                            // `Patient` on the root resource is the root of every pathname().
                            let is_root = context.tracks_paths()
                                && context.root_resource_value().is_some_and(|root| {
                                    matches!(&root, FhirPathValue::Resource(root_node, _, _)
                                    if root_node.identity().is_some()
                                        && root_node.identity() == json.identity())
                                });
                            if is_root {
                                resource_value
                                    .set_origin(crate::core::ValueOrigin::root(identifier));
                            }
                            result_values.push(resource_value);
                        } else {
                            // Resource type mismatch - return empty per FHIRPath spec
                            // Semantic analysis will catch this during development, but runtime should be lenient
                            continue;
                        }
                        continue;
                    }

                    if previous_parent.is_none_or(|parent| !Arc::ptr_eq(parent, type_info))
                        || !context.schema_is_current()
                    {
                        declared_element_type = context
                            .navigation_element_type(&self.model_provider, type_info, identifier)
                            .await
                            .map_err(|e| {
                                FhirPathError::evaluation_error(
                                    crate::core::error_code::FP0054,
                                    format!("Model provider error getting element type: {e}"),
                                )
                            })?;
                        previous_parent = Some(type_info);
                    }
                    // Tag undeclared scalars directly even with extensions.
                    let property = json.get(identifier);
                    // Two equally sized results suggest a dense projection.
                    // Bound the reservation for sparse or irregular inputs.
                    if position == 1
                        && input.len() > 2
                        && (1..=256).contains(&start)
                        && let Some(raw) = property
                        && raw.as_array().map_or(1, |values| values.len()) == start
                    {
                        pending.reserve_siblings(input.len() - 1);
                        let additional = (input.len() - 1).saturating_mul(start).min(256);
                        if strings.is_empty() {
                            result_values.reserve_exact(additional);
                        } else {
                            strings.reserve_exact(additional);
                        }
                    }
                    // Preserve the existing scalar conversion for temporal
                    // types, model-specific Unknown tags and path tracking.
                    if input.len() > 1
                        && result_values.is_empty()
                        && let Some(FhirNode::Str(text)) = property
                        && !context.tracks_paths()
                        && declared_element_type.as_ref().is_none_or(|ty| {
                            ty.type_name != "Unknown" && !self.is_temporal_type(&ty.type_name)
                        })
                    {
                        let ty = declared_element_type.clone().unwrap_or_else(|| {
                            if crate::typing::is_primitive_type(identifier) {
                                primitive_fallback
                                    .get_or_insert_with(|| {
                                        Self::primitive_fallback_type(identifier)
                                    })
                                    .clone()
                            } else {
                                octofhir_fhir_model::type_constants::STRING_TYPE.clone()
                            }
                        });
                        let meta = json.primitive_sibling(identifier);
                        if let Some(node) = meta {
                            pending.record(start, node);
                        }
                        strings.push(SharedString {
                            text: text.clone(),
                            ty,
                            has_element: meta.is_some(),
                        });
                        continue;
                    }
                    if declared_element_type.is_none()
                        && let Some(raw) = property
                        && !raw.is_array()
                        && !raw.is_object()
                    {
                        let mut value = crate::core::value::utils::node_to_fhirpath_value(raw);
                        let metadata = json
                            .primitive_sibling(identifier)
                            .map(|node| pending.record(start, node));
                        if crate::typing::is_primitive_type(identifier) {
                            let ty = primitive_fallback
                                .get_or_insert_with(|| Self::primitive_fallback_type(identifier));
                            value = FhirPathValue::wrap_value(value, ty.clone(), metadata);
                        } else if metadata.is_some() {
                            let ty = value.type_info().clone();
                            value = FhirPathValue::wrap_value(value, ty, metadata);
                        }
                        result_values.push(value);
                        Self::attach_origins(
                            item,
                            identifier,
                            context,
                            &mut result_values[owned_start..],
                        );
                        continue;
                    }

                    // An element the model declares under this exact name is not the base of
                    // a choice (`Coverage.subscriber` beside `Coverage.subscriberId`): when it
                    // is absent, it is empty.
                    let is_declared_element = declared_element_type.is_some();
                    let property_type_info =
                        if let Some(element_type) = declared_element_type.as_ref() {
                            element_type
                        } else {
                            // Fallback type info
                            unknown_fallback.get_or_insert_with(|| {
                                Arc::new(crate::core::model_provider::TypeInfo {
                                    type_name: "Unknown".to_string(),
                                    singleton: Some(true),
                                    namespace: Some("FHIR".to_string()),
                                    name: Some(identifier.to_string()),
                                    is_empty: Some(false),
                                })
                            })
                        };

                    // Extract the value directly from JSON
                    if let Some(property_value) = property {
                        // If the property is a primitive (non-array, non-object), wrap with primitive element support
                        if !property_value.is_array() && !property_value.is_object() {
                            let meta = json.primitive_sibling(identifier);
                            let wrapped = self.wrap_primitive(
                                property_value,
                                property_type_info,
                                meta.map(|node| pending.record(start, node)),
                            )?;
                            result_values.push(wrapped);
                        } else {
                            let element =
                                Self::flattened_type(property_type_info, &mut flattened_type);
                            if let Some(items) = property_value.as_array() {
                                if result_values.is_empty()
                                    && !items.is_empty()
                                    && (items.len() > 1 || input.len() > 1)
                                    && items.iter().all(|v| matches!(v, FhirNode::Str(_)))
                                    && !context.tracks_paths()
                                    && element.type_name != "Unknown"
                                    && !self.is_temporal_type(&element.type_name)
                                {
                                    let metadata = json
                                        .primitive_sibling(identifier)
                                        .and_then(FhirNode::as_array)
                                        .unwrap_or_default();
                                    // Longer metadata arrays may add value-less siblings.
                                    if metadata.len() <= items.len() {
                                        strings.reserve(items.len());
                                        for (index, item) in items.iter().enumerate() {
                                            let FhirNode::Str(text) = item else {
                                                unreachable!()
                                            };
                                            let meta =
                                                metadata.get(index).filter(|node| node.is_object());
                                            if let Some(node) = meta {
                                                pending.record(start + index, node);
                                            }
                                            strings.push(SharedString {
                                                text: text.clone(),
                                                ty: element.clone(),
                                                has_element: meta.is_some(),
                                            });
                                        }
                                        continue;
                                    }
                                }
                                result_values.reserve(items.len());
                            }
                            self.append_flattened(
                                property_value,
                                element,
                                json,
                                identifier,
                                Some((&mut pending, start)),
                                |value| result_values.push(value),
                            )?;
                        }
                    } else if let Some(primitive) = json.primitive_sibling(identifier) {
                        // A primitive with only extensions (`_issued` and no `issued`) is
                        // there: an element without a value.
                        result_values.extend(Self::extension_only_primitives(
                            primitive,
                            property_type_info,
                        ));
                    } else {
                        // Only try type suffixes when the model has no exact element.
                        let choice_results = if is_declared_element {
                            Vec::new()
                        } else {
                            self.detect_choice_values(json, identifier).await?
                        };
                        if !choice_results.is_empty() {
                            result_values.extend(choice_results);
                        }
                        // Check for extension access
                        else if identifier.starts_with("extension") {
                            let extension_results =
                                self.navigate_extension_property(json, identifier).await?;
                            result_values.extend(extension_results);
                        }
                        // Check for contained resource navigation
                        else if identifier == "contained" {
                            let contained_results = self.navigate_contained_resources(json).await?;
                            result_values.extend(contained_results);
                        }
                        // Check for Bundle resource navigation patterns
                        else if identifier == "resource" && type_info.type_name == "Bundle" {
                            let bundle_results = self.navigate_bundle_resources(json).await?;
                            result_values.extend(bundle_results);
                        }
                        // Fallback to direct JSON navigation for unknown properties
                        else if let Some(property_value) = json.get(identifier) {
                            let fallback_type_info = crate::core::model_provider::TypeInfo {
                                type_name: "Unknown".to_string(),
                                singleton: Some(true),
                                namespace: Some("FHIR".to_string()),
                                name: Some(identifier.to_string()),
                                is_empty: Some(false),
                            };
                            let flattened_values = self
                                .navigate_property_with_flattening(
                                    property_value,
                                    &fallback_type_info,
                                    json,
                                    identifier,
                                )
                                .await?;
                            result_values.extend(flattened_values);
                        }
                        // Property not found - return empty collection (standard FHIRPath)
                        else {
                            // Standard FHIRPath behavior: unknown properties return empty
                        }
                    }
                }
                FhirPathValue::Collection(collection) => {
                    // Navigate into each item of the collection
                    for sub_item in collection.iter() {
                        if let FhirPathValue::Resource(json, type_info, _) = sub_item {
                            // Use ModelProvider to get element type for collection items
                            let property_type_info = if let Some(element_type) = context
                                .navigation_element_type(
                                    &self.model_provider,
                                    type_info,
                                    identifier,
                                )
                                .await
                                .map_err(|e| {
                                    FhirPathError::evaluation_error(
                                        crate::core::error_code::FP0054,
                                        format!("Model provider error getting element type: {e}"),
                                    )
                                })? {
                                element_type
                            } else {
                                // Fallback type info
                                Arc::new(crate::core::model_provider::TypeInfo {
                                    type_name: "Unknown".to_string(),
                                    singleton: Some(true),
                                    namespace: Some("FHIR".to_string()),
                                    name: Some(identifier.to_string()),
                                    is_empty: Some(false),
                                })
                            };

                            // Extract the value directly from JSON
                            if let Some(property_value) = json.get(identifier) {
                                if !property_value.is_array() && !property_value.is_object() {
                                    let wrapped = self
                                        .wrap_json_with_type(
                                            property_value,
                                            &property_type_info,
                                            identifier,
                                            json,
                                        )
                                        .await?;
                                    result_values.push(wrapped);
                                } else {
                                    let flattened_values = self
                                        .navigate_property_with_flattening(
                                            property_value,
                                            &property_type_info,
                                            json,
                                            identifier,
                                        )
                                        .await?;
                                    result_values.extend(flattened_values);
                                }
                            } else if let Some(primitive) = json.primitive_sibling(identifier) {
                                result_values.extend(Self::extension_only_primitives(
                                    primitive,
                                    &property_type_info,
                                ));
                            } else {
                                // Apply same fallback logic as above
                                if identifier.starts_with("value") && identifier.len() > 5 {
                                    let choice_results = self
                                        .navigate_choice_property(
                                            json,
                                            identifier,
                                            &type_info.type_name,
                                        )
                                        .await?;
                                    result_values.extend(choice_results);
                                } else if identifier.starts_with("extension") {
                                    let extension_results =
                                        self.navigate_extension_property(json, identifier).await?;
                                    result_values.extend(extension_results);
                                } else if let Some(property_value) = json.get(identifier) {
                                    let fallback_type_info =
                                        crate::core::model_provider::TypeInfo {
                                            type_name: "Unknown".to_string(),
                                            singleton: Some(true),
                                            namespace: Some("FHIR".to_string()),
                                            name: Some(identifier.to_string()),
                                            is_empty: Some(false),
                                        };
                                    let flattened_values = self
                                        .navigate_property_with_flattening(
                                            property_value,
                                            &fallback_type_info,
                                            json,
                                            identifier,
                                        )
                                        .await?;
                                    result_values.extend(flattened_values);
                                } else {
                                    // Check if this property is valid for the current type
                                    match context
                                        .navigation_element_type(
                                            &self.model_provider,
                                            type_info,
                                            identifier,
                                        )
                                        .await
                                    {
                                        Ok(Some(_)) => {
                                            // Property exists but has no value - return empty (standard FHIRPath)
                                        }
                                        Ok(None) => {
                                            // Property is known but not present - return empty (standard FHIRPath)
                                        }
                                        Err(_) => {
                                            // Property is completely unknown for this type - semantic error
                                            return Err(FhirPathError::evaluation_error(
                                                crate::core::error_code::FP0054,
                                                format!(
                                                    "Unknown property '{}' on type '{}'",
                                                    identifier, type_info.type_name
                                                ),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                FhirPathValue::Quantity {
                    value,
                    unit,
                    code,
                    system,
                    primitive_element,
                    type_info,
                    ..
                } => {
                    // A Quantity's elements. A Quantity read from a resource
                    // keeps value, unit, code and system; its comparator, id
                    // and extensions are not kept, so they are empty here.
                    let text = match identifier {
                        "value" => {
                            let mut decimal = FhirPathValue::decimal(*value);
                            if let FhirPathValue::Decimal(_, _, element) = &mut decimal {
                                *element = primitive_element.as_ref().and_then(|source| {
                                    source.numeric_source.as_ref().map(|token| {
                                        let mut metadata =
                                            crate::core::types::WrappedPrimitiveElement::new();
                                        metadata.numeric_source = Some(token.clone());
                                        metadata
                                    })
                                });
                            }
                            result_values.push(decimal);
                            None
                        }
                        "unit" => unit.as_ref(),
                        "code" if type_info.namespace.as_deref() == Some("FHIR") => code.as_ref(),
                        "code" => code.as_ref().or(unit.as_ref()),
                        "system" => system.as_ref(),
                        _ => None,
                    };
                    if let Some(text) = text {
                        result_values.push(FhirPathValue::string(text.clone()));
                    }
                }
                // FHIR defines each primitive type with a `value` element of the
                // matching System type (`string.value` is a System.String), so
                // `Patient.birthDate.value` is the primitive's value. System
                // values themselves (`'abc'`) have no elements.
                FhirPathValue::Boolean(..)
                | FhirPathValue::Integer(..)
                | FhirPathValue::Decimal(..)
                | FhirPathValue::String(..)
                | FhirPathValue::Date(..)
                | FhirPathValue::DateTime(..)
                | FhirPathValue::Time(..)
                    if identifier == "value"
                        && item.type_info().namespace.as_deref() == Some("FHIR") =>
                {
                    let system_type = match item {
                        FhirPathValue::Boolean(..) => "Boolean",
                        FhirPathValue::Integer(..) => "Integer",
                        FhirPathValue::Decimal(..) => "Decimal",
                        FhirPathValue::String(..) => "String",
                        FhirPathValue::Date(..) => "Date",
                        FhirPathValue::DateTime(..) => "DateTime",
                        _ => "Time",
                    };
                    result_values.push(FhirPathValue::wrap_value(
                        item.clone(),
                        std::sync::Arc::new(crate::core::model_provider::TypeInfo::system_type(
                            system_type.to_string(),
                            true,
                        )),
                        None,
                    ));
                }
                _ => {
                    // Other types don't have standard navigable properties
                    // But support extension(...) on primitives via wrapped primitive element
                    if identifier.starts_with("extension") && item.has_primitive_extensions() {
                        // Parse optional URL argument if provided: extension('...')
                        let url_filter: Option<&str> =
                            if identifier.starts_with("extension(") && identifier.ends_with(')') {
                                let inner = &identifier[10..identifier.len() - 1];
                                let trimmed = inner.trim().trim_matches('\'').trim_matches('"');
                                if !trimmed.is_empty() {
                                    Some(trimmed)
                                } else {
                                    None
                                }
                            } else {
                                None
                            };

                        if let Some(pe) = item.wrapped_primitive_element() {
                            for ext in &pe.extensions {
                                if url_filter.is_none_or(|u| u == ext.url) {
                                    result_values
                                        .push(FhirPathValue::extension_resource(ext.to_node()));
                                }
                            }
                        }
                    }
                }
            }
            // Record where each value navigated from a resource sits, for pathname().
            Self::attach_origins(item, identifier, context, &mut result_values[owned_start..]);
        }

        if !strings.is_empty() {
            if result_values.is_empty() {
                return Ok(EvaluationResult {
                    value: Collection::shared_strings(strings, pending),
                });
            }
            // A heterogeneous projection must expose a single ordered slice.
            let mut combined = Vec::with_capacity(strings.len() + result_values.len());
            combined.extend(strings.into_iter().map(SharedString::into_value));
            combined.extend(result_values);
            result_values = smallvec::SmallVec::from_vec(combined);
        }
        let value = match result_values.len() {
            _ if !pending.is_empty() => Collection::deferred(result_values.into_vec(), pending),
            0 => Collection::empty(),
            1 => Collection::single(result_values.pop().unwrap()),
            _ => Collection::from_values(result_values.into_vec()),
        };
        Ok(EvaluationResult { value })
    }

    /// Navigate choice type properties (valueX patterns) with enhanced ModelProvider integration
    async fn navigate_choice_property(
        &self,
        json: &crate::core::node::FhirNode,
        base_property: &str,
        parent_type: &str,
    ) -> Result<Vec<FhirPathValue>> {
        use crate::core::node::FhirNode;
        let mut results = Vec::new();

        // Use ModelProvider to get choice type metadata
        if let Some(choice_types) = self
            .model_provider
            .get_choice_types(parent_type, base_property)
            .await
            .map_err(|e| {
                FhirPathError::evaluation_error(
                    crate::core::error_code::FP0054,
                    format!("ModelProvider error getting choice types: {e}"),
                )
            })?
        {
            for choice in choice_types {
                let property_name = format!("{}{}", base_property, choice.suffix);

                if let Some(property_value) = json.get(&property_name) {
                    // Get precise TypeInfo from ModelProvider
                    let choice_type_info = self
                        .model_provider
                        .get_type(&choice.type_name)
                        .await
                        .map_err(|e| {
                            FhirPathError::evaluation_error(
                                crate::core::error_code::FP0054,
                                format!(
                                    "ModelProvider error getting type '{}': {}",
                                    choice.type_name, e
                                ),
                            )
                        })?
                        .unwrap_or_else(|| crate::core::model_provider::TypeInfo {
                            type_name: choice.type_name.clone(),
                            singleton: Some(true),
                            namespace: Some("FHIR".to_string()),
                            name: Some(choice.type_name.clone()),
                            is_empty: Some(false),
                        });

                    let choice_type_info = Arc::new(choice_type_info);

                    // Handle array vs single values
                    match property_value {
                        FhirNode::Array(_) => {
                            results.extend(
                                self.navigate_property_with_flattening(
                                    property_value,
                                    &choice_type_info,
                                    json,
                                    &property_name,
                                )
                                .await?,
                            );
                        }
                        _ => {
                            let wrapped_value = self
                                .wrap_json_with_type(
                                    property_value,
                                    &choice_type_info,
                                    &property_name,
                                    json,
                                )
                                .await?;
                            results.push(wrapped_value);
                        }
                    }
                }
            }
        } else {
            for (property_name, property_value) in json.entries() {
                let Some(type_suffix) = property_name.strip_prefix(base_property) else {
                    continue;
                };
                if !self.is_choice_type_suffix(type_suffix).await {
                    continue;
                }

                let type_info = crate::core::model_provider::TypeInfo {
                    type_name: type_suffix.to_string(),
                    singleton: Some(true),
                    namespace: Some("FHIR".to_string()),
                    name: Some(type_suffix.to_string()),
                    is_empty: Some(false),
                };

                let type_info = Arc::new(type_info);
                let wrapped_value = self
                    .wrap_json_with_type(property_value, &type_info, property_name, json)
                    .await?;
                results.push(wrapped_value);
            }
        }

        Ok(results)
    }

    /// Enhanced extension handling with proper URL filtering and nested support
    async fn navigate_extension_property(
        &self,
        json: &crate::core::node::FhirNode,
        property_name: &str,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results = Vec::new();

        // Handle different extension access patterns
        if property_name == "extension" {
            // Access all extensions
            results.extend(self.get_extensions(json, "extension").await?);
        } else if property_name == "modifierExtension" {
            // Access all modifier extensions
            results.extend(self.get_extensions(json, "modifierExtension").await?);
        } else if property_name.starts_with("extension(") && property_name.ends_with(')') {
            // Access extension by URL: extension('http://example.com/ext')
            let url = &property_name[10..property_name.len() - 1]
                .trim_matches('\'')
                .trim_matches('"');
            results.extend(self.filter_extensions_by_url(json, url).await?);
        }

        Ok(results)
    }

    /// Get all extensions from a property
    async fn get_extensions(
        &self,
        json: &crate::core::node::FhirNode,
        extension_property: &str,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results = Vec::new();

        if let Some(extensions) = json.get(extension_property).and_then(|e| e.as_array()) {
            for ext in extensions.iter() {
                let extension_value = self.wrap_extension(ext.to_json()).await?;
                results.push(extension_value);
            }
        }

        Ok(results)
    }

    /// Filter extensions by URL with support for nested extensions
    async fn filter_extensions_by_url(
        &self,
        json: &crate::core::node::FhirNode,
        target_url: &str,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results = Vec::new();

        // Check main extensions
        if let Some(extensions) = json.get("extension").and_then(|e| e.as_array()) {
            let exts: Vec<serde_json::Value> = extensions.iter().map(|e| e.to_json()).collect();
            results.extend(self.find_extensions_by_url(&exts, target_url).await?);
        }

        // Check modifier extensions
        if let Some(modifier_extensions) = json.get("modifierExtension").and_then(|e| e.as_array())
        {
            let exts: Vec<serde_json::Value> =
                modifier_extensions.iter().map(|e| e.to_json()).collect();
            results.extend(self.find_extensions_by_url(&exts, target_url).await?);
        }

        // Check primitive element extensions (e.g., _value.extension)
        for (key, value) in json.entries() {
            if key.starts_with('_')
                && let Some(primitive_extensions) =
                    value.get("extension").and_then(|e| e.as_array())
            {
                let exts: Vec<serde_json::Value> =
                    primitive_extensions.iter().map(|e| e.to_json()).collect();
                results.extend(self.find_extensions_by_url(&exts, target_url).await?);
            }
        }

        Ok(results)
    }

    /// Find extensions with matching URL in an array, including nested extensions
    #[async_recursion]
    async fn find_extensions_by_url(
        &self,
        extensions: &[serde_json::Value],
        target_url: &str,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results = Vec::new();

        for ext in extensions {
            if let Some(ext_obj) = ext.as_object() {
                if let Some(url) = ext_obj.get("url").and_then(|u| u.as_str())
                    && url == target_url
                {
                    let extension_value = self.wrap_extension(ext.clone()).await?;
                    results.push(extension_value);
                }

                // Check nested extensions
                if let Some(nested_extensions) = ext_obj.get("extension").and_then(|e| e.as_array())
                {
                    let nested_results = self
                        .find_extensions_by_url(nested_extensions, target_url)
                        .await?;
                    results.extend(nested_results);
                }
            }
        }

        Ok(results)
    }

    /// Wrap an extension JSON as a FhirPathValue with proper type info
    async fn wrap_extension(&self, extension_json: serde_json::Value) -> Result<FhirPathValue> {
        let type_info = std::sync::Arc::new(crate::core::model_provider::TypeInfo {
            type_name: "Extension".to_string(),
            singleton: Some(true),
            namespace: Some("FHIR".to_string()),
            name: Some("Extension".to_string()),
            is_empty: Some(false),
        });

        let base_value = crate::core::value::utils::json_to_fhirpath_value(extension_json);
        Ok(FhirPathValue::wrap_value(base_value, type_info, None))
    }

    /// Whether `suffix` can be the type part of a choice property name: `Quantity` in
    /// `valueQuantity`. It has to name a FHIR datatype or a type the model provider knows.
    async fn is_choice_type_suffix(&self, suffix: &str) -> bool {
        if !suffix.chars().next().is_some_and(|c| c.is_uppercase()) {
            return false;
        }
        if CHOICE_TYPE_SUFFIXES.binary_search(&suffix).is_ok() {
            return true;
        }
        matches!(self.model_provider.get_type(suffix).await, Ok(Some(_)))
    }

    /// Resolve a choice element by matching its base name and a valid FHIR type
    /// suffix, including extension-only primitives such as `_valueDateTime`.
    async fn detect_choice_values(
        &self,
        json: &crate::core::node::FhirNode,
        base_property: &str,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results = Vec::new();

        // Get the JSON object to scan for choice properties
        let json_obj = match json.as_object() {
            Some(obj) => obj,
            None => return Ok(results),
        };

        // Find all properties that are base_property followed by a type name
        // (`valueQuantity` for `value`). A sibling that only starts the same way
        // (`boundaryType` for `boundary`) is another element, not a choice.
        let mut possible_choices: Vec<String> = Vec::new();
        for (key, _) in json_obj.iter() {
            let key: &str = key.as_ref();
            if let Some(suffix) = key.strip_prefix(base_property)
                && self.is_choice_type_suffix(suffix).await
            {
                possible_choices.push(key.to_string());
            }
        }

        // A choice whose value is only extensions (`_valueDateTime` and no `valueDateTime`) is
        // there too: an element without a value, of the type its name says.
        for (key, node) in json_obj.iter() {
            let key: &str = key.as_ref();
            let Some(name) = key.strip_prefix('_') else {
                continue;
            };
            let Some(suffix) = name.strip_prefix(base_property) else {
                continue;
            };
            if !self.is_choice_type_suffix(suffix).await || json.get(name).is_some() {
                continue;
            }
            let mut type_name = suffix.to_string();
            type_name[..1].make_ascii_lowercase();
            let type_info = crate::core::model_provider::TypeInfo {
                type_name: type_name.clone(),
                singleton: Some(true),
                namespace: Some("FHIR".to_string()),
                name: Some(type_name),
                is_empty: Some(false),
            };
            results.extend(Self::extension_only_primitives(node, &type_info));
        }

        if possible_choices.is_empty() {
            return Ok(results);
        }

        // Process each potential choice property
        for choice_property in possible_choices {
            if let Some(property_value) = json.get(&choice_property) {
                // Skip null or undefined values
                if property_value.is_null() {
                    continue;
                }

                // Extract the type suffix (e.g., "valueAge" -> "Age")
                let type_suffix = &choice_property[base_property.len()..];

                // Get type info from ModelProvider if available
                let base_info =
                    if let Ok(Some(type_info)) = self.model_provider.get_type(type_suffix).await {
                        type_info
                    } else {
                        // Fallback type info - handle common FHIR primitive type mappings
                        let mapped_type = match type_suffix {
                            "String" => "string",
                            "Integer" => "integer",
                            "Decimal" => "decimal",
                            "Boolean" => "boolean",
                            "Date" => "date",
                            "DateTime" => "dateTime",
                            "Time" => "time",
                            "Uri" => "uri",
                            "Url" => "url",
                            "Canonical" => "canonical",
                            "Code" => "code",
                            "Id" => "id",
                            "Markdown" => "markdown",
                            "Uuid" => "uuid",
                            "Oid" => "oid",
                            _ => type_suffix,
                        };

                        crate::core::model_provider::TypeInfo {
                            type_name: mapped_type.to_string(),
                            singleton: Some(!property_value.is_array()),
                            namespace: Some("FHIR".to_string()),
                            name: Some(mapped_type.to_string()),
                            is_empty: Some(false),
                        }
                    };

                // Normalize primitives to FHIR namespace with canonical lowercase names
                let choice_type_info = {
                    // Recognize known FHIR primitives (valueX)
                    let lower = type_suffix.to_ascii_lowercase();
                    let is_fhir_primitive = matches!(
                        lower.as_str(),
                        "string"
                            | "integer"
                            | "decimal"
                            | "boolean"
                            | "date"
                            | "datetime"
                            | "time"
                            | "uri"
                            | "url"
                            | "canonical"
                            | "code"
                            | "id"
                            | "markdown"
                            | "uuid"
                            | "oid"
                    );

                    if is_fhir_primitive {
                        crate::core::model_provider::TypeInfo {
                            type_name: lower.clone(),
                            singleton: Some(!property_value.is_array()),
                            namespace: Some("FHIR".to_string()),
                            name: Some(lower),
                            is_empty: Some(false),
                        }
                    } else {
                        base_info
                    }
                };

                // Process the value(s) with proper type information
                let choice_values = self
                    .navigate_property_with_flattening(
                        property_value,
                        &choice_type_info,
                        json,
                        &choice_property,
                    )
                    .await?;
                results.extend(choice_values);
            }
        }

        Ok(results)
    }

    /// Legacy method for compatibility - now uses detect_choice_values
    #[allow(dead_code)]
    async fn find_choice_type_value(
        &self,
        json: &crate::core::node::FhirNode,
        base_property: &str,
        _choices: &[crate::core::model_provider::ChoiceTypeInfo],
    ) -> Result<Vec<FhirPathValue>> {
        // Use the new detect_choice_values approach
        self.detect_choice_values(json, base_property).await
    }

    /// Evaluate variable access ($this, $index, $total, user variables)
    pub(super) async fn evaluate_variable(
        &self,
        variable_name: &str,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        self.evaluate_variable_sync(variable_name, context)
    }

    pub(super) fn evaluate_variable_sync(
        &self,
        variable_name: &str,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        match variable_name {
            "this" => {
                // System variable $this
                // Prefer the most local "$this" binding (set by lambdas/functions) over inherited "this"
                if let Some(this_value) = context
                    .get_variable("$this")
                    .or_else(|| context.get_variable("this"))
                {
                    Ok(EvaluationResult {
                        value: Collection::single(this_value),
                    })
                } else {
                    // If $this is not set, return current input collection
                    Ok(EvaluationResult {
                        value: context.input_collection().clone(),
                    })
                }
            }
            "index" => {
                // System variable $index
                // Prefer local "$index" over inherited "index"
                if let Some(index_value) = context
                    .get_variable("$index")
                    .or_else(|| context.get_variable("index"))
                {
                    Ok(EvaluationResult {
                        value: Collection::single(index_value),
                    })
                } else {
                    // Return empty if $index is not set
                    Ok(EvaluationResult {
                        value: Collection::empty(),
                    })
                }
            }
            "total" => {
                // System variable $total. An accumulator holding several
                // items, or none (`aggregate()` without `init` starts with
                // `{}`), is stored as a collection value: it reads back as
                // that collection, so `$total.empty()` is true at the start.
                if let Some(total_value) = context
                    .get_variable("total")
                    .or_else(|| context.get_variable("$total"))
                {
                    Ok(EvaluationResult {
                        value: match total_value {
                            FhirPathValue::Collection(items) => items,
                            single => Collection::single(single),
                        },
                    })
                } else {
                    // Return empty if $total is not set
                    Ok(EvaluationResult {
                        value: Collection::empty(),
                    })
                }
            }
            _ => {
                // Check for user-defined variables first
                if let Some(user_variable) = context.get_variable(variable_name) {
                    Ok(EvaluationResult {
                        value: Collection::single(user_variable),
                    })
                } else if let Some(env_var_name) = variable_name.strip_prefix('%') {
                    // Handle environment variables with % prefix
                    // Remove % prefix

                    // Check for standard environment variables
                    if let Some(env_value) = context.get_variable(env_var_name) {
                        Ok(EvaluationResult {
                            value: Collection::single(env_value),
                        })
                    } else {
                        // Check for dynamic %vs-[name] and %ext-[name] variables
                        if let Some(resolved_value) =
                            context.resolve_environment_variable(env_var_name)
                        {
                            Ok(EvaluationResult {
                                value: Collection::single(resolved_value),
                            })
                        } else {
                            // Variable not found
                            Err(FhirPathError::evaluation_error(
                                crate::core::error_code::FP0054,
                                format!("Unknown variable: {variable_name}"),
                            ))
                        }
                    }
                } else {
                    // Variable not found
                    Err(FhirPathError::evaluation_error(
                        crate::core::error_code::FP0054,
                        format!("Unknown variable: {variable_name}"),
                    ))
                }
            }
        }
    }

    /// Evaluate a collection literal (e.g., {1, 2, 3})
    async fn evaluate_collection(
        &self,
        elements: &[ExpressionNode],
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        let mut collection_values = Vec::new();

        // Evaluate each element in the collection
        for element in elements {
            let element_result = self.evaluate_node_inner(element, context).await?;

            // Add all values from the element result to the collection
            // This handles both single values and collections properly
            for value in element_result.value.into_iter() {
                collection_values.push(value);
            }
        }

        // Create collection with proper ordering
        // Collection literals maintain the order of their elements
        Ok(EvaluationResult {
            value: Collection::from_values_with_ordering(collection_values, true),
        })
    }

    fn flattened_type(
        ty: &crate::core::model_provider::TypeInfo,
        last: &mut Option<Arc<crate::core::model_provider::TypeInfo>>,
    ) -> Arc<crate::core::model_provider::TypeInfo> {
        let name = ty.name.as_deref().unwrap_or(&ty.type_name);
        if let Some(prev) = last
            && prev.type_name == name
            && prev.namespace == ty.namespace
            && prev.name == ty.name
        {
            return prev.clone();
        }
        let element = Arc::new(crate::core::model_provider::TypeInfo {
            type_name: name.to_owned(),
            singleton: Some(true),
            namespace: ty.namespace.clone(),
            name: ty.name.clone(),
            is_empty: Some(false),
        });
        *last = Some(element.clone());
        element
    }

    /// Navigate property with array flattening (following FHIRPath semantics)
    async fn navigate_property_with_flattening(
        &self,
        property_value: &crate::core::node::FhirNode,
        type_info: &crate::core::model_provider::TypeInfo,
        parent: &crate::core::node::FhirNode,
        property: &str,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results =
            Vec::with_capacity(property_value.as_array().map_or(1, |items| items.len()));
        let element = Self::flattened_type(type_info, &mut None);
        self.append_flattened(property_value, element, parent, property, None, |value| {
            results.push(value)
        })?;
        Ok(results)
    }

    fn append_flattened(
        &self,
        property_value: &crate::core::node::FhirNode,
        element_type_info: Arc<crate::core::model_provider::TypeInfo>,
        parent: &crate::core::node::FhirNode,
        property: &str,
        mut pending: Option<(&mut PendingExtensions, usize)>,
        mut push: impl FnMut(FhirPathValue),
    ) -> Result<()> {
        use crate::core::node::FhirNode;
        match property_value {
            FhirNode::Array(arr) => {
                // Repeating FHIR primitives use parallel JSON arrays. A null in
                // the value array can still represent an element, and omitted
                // suffixes on either side are implicitly padded with nulls.
                if let Some(metadata) = parent
                    .primitive_sibling(property)
                    .and_then(FhirNode::as_array)
                {
                    for index in 0..arr.len().max(metadata.len()) {
                        let meta = metadata.get(index).filter(|node| node.is_object());
                        if let Some(value) = arr.get(index).filter(|node| !node.is_null()) {
                            let element = meta.map(|node| match &mut pending {
                                Some((deferred, pos)) => deferred.record(*pos, node),
                                None => Self::primitive_metadata(node),
                            });
                            push(self.wrap_primitive(value, &element_type_info, element)?);
                        } else if let Some(meta) = meta {
                            push(FhirPathValue::Resource(
                                meta.clone(),
                                element_type_info.clone(),
                                None,
                            ));
                        } else {
                            continue;
                        }
                        if let Some((_, pos)) = &mut pending {
                            *pos += 1;
                        }
                    }
                    return Ok(());
                }

                let temporal = self.is_temporal_type(&element_type_info.type_name);
                for element in arr.iter() {
                    let fhir_value = match element {
                        // A contained resource's children are declared on its concrete type.
                        FhirNode::Object(_) if element.get("resourceType").is_some() => {
                            FhirPathValue::resource_from_node(element.clone())
                        }
                        FhirNode::Object(_) => {
                            // Check if this is a Quantity type that should be converted to FhirPathValue::Quantity
                            if element_type_info.type_name == "Quantity"
                                || element_type_info.name.as_deref() == Some("Quantity")
                            {
                                // Convert FHIR Quantity JSON to FhirPathValue::Quantity
                                if let Some(quantity_value) =
                                    FhirPathValue::quantity_from_node(element, &element_type_info)
                                {
                                    quantity_value
                                } else {
                                    // If quantity extraction fails, fall back to Resource
                                    FhirPathValue::Resource(
                                        element.clone(),
                                        element_type_info.clone(),
                                        None,
                                    )
                                }
                            } else {
                                FhirPathValue::Resource(
                                    element.clone(),
                                    element_type_info.clone(),
                                    None,
                                )
                            }
                        }
                        // Project strings with their final type. Constructing
                        // a System.String only to replace its tag costs two
                        // atomic reference count operations per element.
                        FhirNode::Str(text) if !temporal => FhirPathValue::String(
                            text.as_ref().to_owned(),
                            element_type_info.clone(),
                            None,
                        ),
                        _ => {
                            // Check for temporal types in arrays
                            if temporal {
                                self.convert_temporal_value(element, &element_type_info)?
                            } else {
                                FhirPathValue::wrap_value(
                                    crate::core::value::utils::node_to_fhirpath_value(element),
                                    element_type_info.clone(),
                                    None,
                                )
                            }
                        }
                    };
                    push(fhir_value);
                }
            }
            _ => {
                if property_value.is_object() && property_value.get("resourceType").is_some() {
                    // Bundle.entry.resource is statically Resource. Preserve its concrete
                    // type so subsequent navigation resolves against the correct schema.
                    push(FhirPathValue::resource_from_node(property_value.clone()));
                } else if property_value.is_object() {
                    // Check if this is a Quantity type that should be converted to FhirPathValue::Quantity
                    if element_type_info.type_name == "Quantity"
                        || element_type_info.name.as_deref() == Some("Quantity")
                    {
                        // Convert FHIR Quantity JSON to FhirPathValue::Quantity
                        if let Some(quantity_value) =
                            FhirPathValue::quantity_from_node(property_value, &element_type_info)
                        {
                            push(quantity_value);
                        } else {
                            // If quantity extraction fails, fall back to Resource
                            let fhir_value = FhirPathValue::Resource(
                                property_value.clone(),
                                element_type_info.clone(),
                                None,
                            );
                            push(fhir_value);
                        }
                    } else {
                        // This is a complex FHIR type - create Resource with correct type info from model provider
                        let fhir_value = FhirPathValue::Resource(
                            property_value.clone(),
                            element_type_info.clone(),
                            None,
                        );
                        push(fhir_value);
                    }
                } else {
                    // Primitive values - check for temporal types first
                    if self.is_temporal_type(&element_type_info.type_name) {
                        // Convert temporal values to proper FhirPathValue types
                        let temporal_value =
                            self.convert_temporal_value(property_value, &element_type_info)?;
                        push(temporal_value);
                    } else {
                        // Use json conversion but wrap with correct type info
                        let base_value =
                            crate::core::value::utils::node_to_fhirpath_value(property_value);
                        push(FhirPathValue::wrap_value(
                            base_value,
                            element_type_info.clone(),
                            None,
                        ));
                    }
                }
            }
        }

        Ok(())
    }

    /// Convert JSON to FhirPathValue with specific type information
    #[allow(dead_code)]
    async fn convert_json_to_fhirpath_with_type(
        &self,
        json: serde_json::Value,
        type_info: &crate::core::model_provider::TypeInfo,
    ) -> Result<FhirPathValue> {
        // Convert JSON to basic FhirPathValue first
        let base_value = crate::core::value::utils::json_to_fhirpath_value(json);

        // Wrap with the provided type information
        Ok(FhirPathValue::wrap_value(
            base_value,
            std::sync::Arc::new(type_info.clone()),
            None,
        ))
    }

    /// Convert JSON value to FhirPathValue using ModelProvider for type information
    #[allow(dead_code)]
    async fn convert_json_with_type_info(
        &self,
        json: serde_json::Value,
        property_name: &str,
        parent_type_info: &crate::core::model_provider::TypeInfo,
    ) -> Result<FhirPathValue> {
        // Use ModelProvider to get property type information
        let property_type_info = self
            .model_provider
            .get_element_type(parent_type_info, property_name)
            .await
            .unwrap_or(None)
            .unwrap_or_else(|| {
                // Default type info if not found
                crate::core::model_provider::TypeInfo {
                    type_name: "Unknown".to_string(),
                    singleton: Some(true),
                    namespace: None,
                    name: Some(property_name.to_string()),
                    is_empty: Some(false),
                }
            });

        // Convert JSON to FhirPathValue using type information
        let value = crate::core::value::utils::json_to_fhirpath_value(json);

        // Wrap with proper type information
        Ok(FhirPathValue::wrap_value(
            value,
            std::sync::Arc::new(property_type_info),
            None,
        ))
    }

    /// Wrap JSON with type info for choice types, handling primitive elements
    async fn wrap_json_with_type(
        &self,
        value: &crate::core::node::FhirNode,
        type_info: &Arc<crate::core::model_provider::TypeInfo>,
        property_name: &str,
        parent_object: &crate::core::node::FhirNode,
    ) -> Result<FhirPathValue> {
        self.wrap_primitive(
            value,
            type_info,
            parent_object
                .primitive_sibling(property_name)
                .map(Self::primitive_metadata),
        )
    }

    fn primitive_metadata(
        node: &crate::core::node::FhirNode,
    ) -> crate::core::WrappedPrimitiveElement {
        use crate::core::node::FhirNode;
        // Parse primitive element JSON to extract extensions
        let mut wrapped = crate::core::WrappedPrimitiveElement::new();
        if let Some(exts) = node.get("extension").and_then(FhirNode::as_array) {
            wrapped.extensions = parse_extensions(exts);
        }
        wrapped
    }

    fn wrap_primitive(
        &self,
        value: &crate::core::node::FhirNode,
        type_info: &Arc<crate::core::model_provider::TypeInfo>,
        wrapped_primitive: Option<crate::core::WrappedPrimitiveElement>,
    ) -> Result<FhirPathValue> {
        // Handle temporal parsing for date/datetime/time types
        // Convert directly to appropriate FhirPathValue type instead of going through json_to_fhirpath_value
        let base_value = if self.is_temporal_type(&type_info.type_name) {
            self.convert_temporal_value(value, type_info)?
        } else {
            crate::core::value::utils::node_to_fhirpath_value(value)
        };

        // Preserve primitive typing when we fall back to unknown metadata. For
        // real FHIR primitives (e.g., contained.id) prefer the declared FHIR
        // primitive type. For synthetic structures like TypeInfo, fall back to
        // the runtime System type so reflection APIs surface strings.
        let effective_type_info: std::sync::Arc<crate::core::model_provider::TypeInfo> =
            if type_info.type_name == "Unknown" && type_info.namespace.as_deref() == Some("FHIR") {
                if let Some(ref name) = type_info.name {
                    if crate::typing::is_primitive_type(name) {
                        let mut ti = (**type_info).clone();
                        ti.type_name = name.clone();
                        std::sync::Arc::new(ti)
                    } else {
                        base_value.type_info().clone()
                    }
                } else {
                    base_value.type_info().clone()
                }
            } else {
                type_info.clone()
            };

        Ok(FhirPathValue::wrap_value(
            base_value,
            effective_type_info,
            wrapped_primitive,
        ))
    }

    /// Check if a type is temporal (date/datetime/time)
    fn is_temporal_type(&self, type_name: &str) -> bool {
        const TEMPORAL_TYPES: &[&str] = &["date", "datetime", "time", "instant"];
        if type_name.is_ascii() {
            TEMPORAL_TYPES
                .iter()
                .any(|name| type_name.eq_ignore_ascii_case(name))
        } else {
            TEMPORAL_TYPES.contains(&type_name.to_lowercase().as_str())
        }
    }

    /// Convert a JSON value to the appropriate FhirPathValue for temporal types
    fn convert_temporal_value(
        &self,
        value: &crate::core::node::FhirNode,
        type_info: &crate::core::model_provider::TypeInfo,
    ) -> Result<FhirPathValue> {
        let type_name_lower = type_info.type_name.to_lowercase();

        let arc_type_info = std::sync::Arc::new(type_info.clone());
        match value.as_str() {
            Some(s) => match type_name_lower.as_str() {
                "datetime" | "instant" => {
                    // Parse as DateTime; FHIR allows a dateTime of only a date
                    // (`2016-03-28`), which is still a dateTime.
                    if let Some(parsed) = crate::core::temporal::PrecisionDateTime::parse(s) {
                        Ok(FhirPathValue::DateTime(parsed, arc_type_info, None))
                    } else if let Some(date) = crate::core::temporal::PrecisionDate::parse(s) {
                        Ok(FhirPathValue::DateTime(
                            crate::core::temporal::PrecisionDateTime::from_date(&date),
                            arc_type_info,
                            None,
                        ))
                    } else {
                        // Fallback to string if parsing fails
                        Ok(FhirPathValue::String(s.to_string(), arc_type_info, None))
                    }
                }
                "date" => {
                    // Parse as Date
                    if let Some(parsed) = crate::core::temporal::PrecisionDate::parse(s) {
                        Ok(FhirPathValue::Date(parsed, arc_type_info, None))
                    } else {
                        // Fallback to string if parsing fails
                        Ok(FhirPathValue::String(s.to_string(), arc_type_info, None))
                    }
                }
                "time" => {
                    // Parse as Time
                    if let Some(parsed) = crate::core::temporal::PrecisionTime::parse(s) {
                        Ok(FhirPathValue::Time(parsed, arc_type_info, None))
                    } else {
                        // Fallback to string if parsing fails
                        Ok(FhirPathValue::String(s.to_string(), arc_type_info, None))
                    }
                }
                _ => {
                    // Unknown temporal type, return as string
                    Ok(FhirPathValue::String(s.to_string(), arc_type_info, None))
                }
            },
            None => {
                // Non-string value, use default conversion
                Ok(crate::core::value::utils::json_to_fhirpath_value(
                    value.to_json(),
                ))
            }
        }
    }

    /// The `_name` element of a primitive that has no value: an element node (it exists, has no
    /// value, and its extensions can be navigated), one per item when it repeats.
    fn extension_only_primitives(
        primitive: &crate::core::node::FhirNode,
        type_info: &crate::core::model_provider::TypeInfo,
    ) -> Vec<FhirPathValue> {
        let element_type_info = std::sync::Arc::new(crate::core::model_provider::TypeInfo {
            type_name: type_info
                .name
                .as_deref()
                .unwrap_or(&type_info.type_name)
                .to_string(),
            singleton: Some(true),
            namespace: type_info.namespace.clone(),
            name: type_info.name.clone(),
            is_empty: Some(false),
        });
        let items: Vec<&crate::core::node::FhirNode> = match primitive.as_array() {
            Some(items) => items.iter().collect(),
            None => vec![primitive],
        };
        items
            .into_iter()
            .filter(|item| item.is_object())
            .map(|item| FhirPathValue::Resource(item.clone(), element_type_info.clone(), None))
            .collect()
    }

    /// Navigate contained resources with proper type information
    async fn navigate_contained_resources(
        &self,
        json: &crate::core::node::FhirNode,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results = Vec::new();

        if let Some(contained) = json.get("contained").and_then(|c| c.as_array()) {
            for contained_resource in contained.iter() {
                if contained_resource.is_object()
                    && let Some(resource_type) = contained_resource
                        .get("resourceType")
                        .and_then(|rt| rt.as_str())
                {
                    // Get precise type information from ModelProvider
                    let resource_type_info = self
                        .model_provider
                        .get_type(resource_type)
                        .await
                        .map_err(|e| {
                            FhirPathError::evaluation_error(
                                crate::core::error_code::FP0054,
                                format!("ModelProvider error getting type '{resource_type}': {e}"),
                            )
                        })?
                        .map(std::sync::Arc::new)
                        .unwrap_or_else(|| {
                            std::sync::Arc::new(crate::core::model_provider::TypeInfo {
                                type_name: resource_type.to_string(),
                                singleton: Some(true),
                                namespace: Some("FHIR".to_string()),
                                name: Some(resource_type.to_string()),
                                is_empty: Some(false),
                            })
                        });

                    let resource_value = FhirPathValue::Resource(
                        contained_resource.clone(),
                        resource_type_info,
                        None,
                    );
                    results.push(resource_value);
                }
            }
        }

        Ok(results)
    }

    /// Navigate Bundle entry resources with proper type information
    async fn navigate_bundle_resources(
        &self,
        json: &crate::core::node::FhirNode,
    ) -> Result<Vec<FhirPathValue>> {
        let mut results = Vec::new();

        if let Some(entry) = json.get("entry").and_then(|e| e.as_array()) {
            for entry_item in entry.iter() {
                if let Some(resource) = entry_item.get("resource")
                    && resource.is_object()
                    && let Some(resource_type) =
                        resource.get("resourceType").and_then(|rt| rt.as_str())
                {
                    // Get precise type information from ModelProvider
                    let resource_type_info = self
                        .model_provider
                        .get_type(resource_type)
                        .await
                        .map_err(|e| {
                            FhirPathError::evaluation_error(
                                crate::core::error_code::FP0054,
                                format!("ModelProvider error getting type '{resource_type}': {e}"),
                            )
                        })?
                        .map(std::sync::Arc::new)
                        .unwrap_or_else(|| {
                            std::sync::Arc::new(crate::core::model_provider::TypeInfo {
                                type_name: resource_type.to_string(),
                                singleton: Some(true),
                                namespace: Some("FHIR".to_string()),
                                name: Some(resource_type.to_string()),
                                is_empty: Some(false),
                            })
                        });

                    let resource_value =
                        FhirPathValue::Resource(resource.clone(), resource_type_info, None);
                    results.push(resource_value);
                }
            }
        }

        Ok(results)
    }

    /// Filter resources by type with ModelProvider validation
    #[allow(dead_code)]
    async fn filter_resources_by_type(
        &self,
        input: Vec<FhirPathValue>,
        resource_type: &str,
    ) -> Result<Vec<FhirPathValue>> {
        let mut filtered = Vec::new();

        for value in input {
            if let FhirPathValue::Resource(json_obj, current_type_info, primitive_element) = &value
                && let Some(rt) = json_obj.get("resourceType").and_then(|rt| rt.as_str())
                && rt == resource_type
            {
                // Re-type the resource with precise type information from ModelProvider
                let precise_type_info = self
                    .model_provider
                    .get_type(resource_type)
                    .await
                    .map_err(|e| {
                        FhirPathError::evaluation_error(
                            crate::core::error_code::FP0054,
                            format!("ModelProvider error getting type '{resource_type}': {e}"),
                        )
                    })?
                    .map(std::sync::Arc::new)
                    .unwrap_or_else(|| current_type_info.clone());

                let retyped_value = FhirPathValue::Resource(
                    json_obj.clone(),
                    precise_type_info,
                    primitive_element.clone(),
                );
                filtered.push(retyped_value);
            }
        }

        Ok(filtered)
    }

    /// Resolve reference with circular reference detection
    #[allow(dead_code)]
    async fn resolve_reference(
        &self,
        reference_value: &FhirPathValue,
        context: &EvaluationContext,
        visited: &mut std::collections::HashSet<String>,
    ) -> Result<Vec<FhirPathValue>> {
        if let FhirPathValue::Resource(json_obj, _, _) = reference_value
            && let Some(reference_url) = json_obj.get("reference").and_then(|r| r.as_str())
        {
            // Check for circular references
            if visited.contains(reference_url) {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0054,
                    format!("Circular reference detected: {reference_url}"),
                ));
            }

            visited.insert(reference_url.to_string());

            // Basic reference resolution - look for contained resources first
            let mut results = Vec::new();

            // Check if reference is a local fragment reference (starts with #)
            if let Some(local_id) = reference_url.strip_prefix('#') {
                for root_value in context.input_collection().iter() {
                    if let FhirPathValue::Resource(root_json, _, _) = root_value
                        && let Some(contained) =
                            root_json.get("contained").and_then(|c| c.as_array())
                    {
                        for contained_resource in contained.iter() {
                            if let Some(resource_id) =
                                contained_resource.get("id").and_then(|id| id.as_str())
                                && resource_id == local_id
                            {
                                // Found the referenced resource
                                if let Some(resource_type) = contained_resource
                                    .get("resourceType")
                                    .and_then(|rt| rt.as_str())
                                {
                                    let resource_type_info = self
                                        .model_provider
                                        .get_type(resource_type)
                                        .await
                                        .unwrap_or(None)
                                        .map(std::sync::Arc::new)
                                        .unwrap_or_else(|| {
                                            std::sync::Arc::new(
                                                crate::core::model_provider::TypeInfo {
                                                    type_name: resource_type.to_string(),
                                                    singleton: Some(true),
                                                    namespace: Some("FHIR".to_string()),
                                                    name: Some(resource_type.to_string()),
                                                    is_empty: Some(false),
                                                },
                                            )
                                        });

                                    let resolved_resource = FhirPathValue::Resource(
                                        contained_resource.clone(),
                                        resource_type_info,
                                        None,
                                    );
                                    results.push(resolved_resource);
                                    break;
                                }
                            }
                        }
                    }
                }
                // For external references (like Patient/123), we would need a reference resolver
                // For now, just return empty for external references

                visited.remove(reference_url);
                return Ok(results);
            }
        }

        Ok(vec![])
    }

    /// Evaluate a binary operation using the operator registry
    /// Result of a logical operator that is already decided by its left operand.
    ///
    /// The FHIRPath truth tables make `false and X`, `true or X` and
    /// `false implies X` independent of `X`, so the right operand is not
    /// evaluated. This is what lets an invariant such as
    /// `$this is DateTime implies $this.toString().length() >= 10` hold for a
    /// non-DateTime focus: the right side never runs, so it cannot raise.
    ///
    /// Every other case (including an empty left operand, which stays
    /// three-valued) returns `None` and is dispatched to the operator registry
    /// with both operands evaluated.
    pub(super) fn short_circuit(
        operator: &crate::ast::BinaryOperator,
        left: &Collection,
    ) -> Option<FhirPathValue> {
        use crate::ast::BinaryOperator;

        // Booleans are singletons in FHIRPath; anything else is not decisive.
        if left.len() != 1 {
            return None;
        }

        match (operator, left.first()?.as_boolean()?) {
            (BinaryOperator::And, false) => Some(FhirPathValue::boolean(false)),
            (BinaryOperator::Or, true) => Some(FhirPathValue::boolean(true)),
            (BinaryOperator::Implies, false) => Some(FhirPathValue::boolean(true)),
            _ => None,
        }
    }

    async fn evaluate_binary_operation(
        &self,
        operator: &crate::ast::BinaryOperator,
        left: Collection,
        right: Collection,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        use crate::ast::BinaryOperator;

        match operator {
            // Special case: Union operator (|)
            // Both sides should be evaluated with fresh context from original input
            BinaryOperator::Union => self.evaluate_union_operator(left, right, context).await,

            // Special case: Type operators (is/as)
            // Right side is treated as type identifier, not expression
            BinaryOperator::Is => self.evaluate_is_operator(left, right, context).await,
            BinaryOperator::As => self.evaluate_as_operator(left, right, context).await,

            // Standard registry-based operators
            _ => {
                if let Some(evaluator) = self.operator_registry.get_binary_operator(operator) {
                    let input = Collection::empty(); // Binary operations don't use input collection
                    if evaluator.supports_sync() {
                        return evaluator.evaluate_sync(input, context, left, right);
                    }
                    evaluator.evaluate(input, context, left, right).await
                } else {
                    Err(FhirPathError::evaluation_error(
                        crate::core::error_code::FP0054,
                        format!("Unsupported binary operator: {operator:?}"),
                    ))
                }
            }
        }
    }

    /// Evaluate a unary operation using the operator registry
    async fn evaluate_unary_operation(
        &self,
        operator: &crate::ast::UnaryOperator,
        operand: Collection,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        // Get the operation evaluator from the registry
        if let Some(evaluator) = self.operator_registry.get_unary_operator(operator) {
            evaluator
                .evaluate(Collection::empty(), context, operand, Collection::empty())
                .await
        } else {
            Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                format!("Unsupported unary operator: {operator:?}"),
            ))
        }
    }

    /// Reference/metadata dispatch. Normal compiled evaluation supplies a VM callback.
    async fn evaluate_function_call(
        &self,
        function_name: &str,
        arguments: &[ExpressionNode],
        context: &EvaluationContext,
        input_override: Option<Collection>,
    ) -> Result<EvaluationResult> {
        let wrapper = self
            .function_registry
            .get_function_wrapper(function_name)
            .ok_or_else(|| {
                FhirPathError::evaluation_error(
                    crate::core::FP0054,
                    format!("Unknown function: {function_name}"),
                )
            })?;
        self.evaluate_function_wrapper(
            wrapper,
            arguments,
            context,
            input_override.unwrap_or_else(|| context.input_collection().clone()),
            AsyncNodeEvaluator::new(self),
        )
        .await
    }

    pub(super) async fn evaluate_function_wrapper(
        &self,
        wrapper: &super::function_registry::FunctionEvaluatorWrapper,
        arguments: &[ExpressionNode],
        context: &EvaluationContext,
        input_values: Collection,
        async_evaluator: AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        use super::function_registry::{
            ArgumentEvaluationStrategy, FunctionEvaluatorWrapper as Wrapper,
        };
        let metadata = wrapper.metadata();
        if super::function_registry::focus_is_null(metadata, &input_values) {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }
        match wrapper {
            Wrapper::Pure(function) => {
                self.evaluate_pure_function(
                    function,
                    arguments,
                    context,
                    input_values,
                    &async_evaluator,
                )
                .await
            }
            Wrapper::ProviderPure(function) => {
                self.evaluate_provider_pure_function(
                    function,
                    arguments,
                    context,
                    input_values,
                    &async_evaluator,
                )
                .await
            }
            Wrapper::Lazy(function) => {
                function
                    .evaluate_borrowed(input_values, context, arguments, async_evaluator)
                    .await
            }
            Wrapper::Standard(function) => {
                // Preserve the existing Root strategy's focus and let the
                // implementation choose argument scopes, without cloning ASTs.
                let input = if matches!(
                    metadata.argument_evaluation,
                    ArgumentEvaluationStrategy::Root
                ) {
                    context.input_collection().clone()
                } else {
                    input_values
                };
                function
                    .evaluate_borrowed(input, context, arguments, async_evaluator)
                    .await
            }
        }
    }

    /// Evaluate pure function with pre-evaluated arguments
    async fn evaluate_pure_function(
        &self,
        evaluator: &std::sync::Arc<dyn crate::evaluator::function_registry::PureFunctionEvaluator>,
        arguments: &[ExpressionNode],
        context: &EvaluationContext,
        input_values: Collection,
        async_evaluator: &AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        let metadata = evaluator.metadata();

        // Lazily created receiver-focused context for method-call style argument evaluation.
        // Only built when actually needed (input non-empty AND argument has no identifiers).
        let has_input = !input_values.is_empty();
        let mut receiver_context: Option<EvaluationContext> = None;

        // Pre-evaluate all arguments with appropriate context selection
        let mut evaluated_args = Vec::with_capacity(arguments.len());

        for (i, arg) in arguments.iter().enumerate() {
            if matches!(arg, ExpressionNode::Collection(collection) if collection.elements.is_empty())
            {
                evaluated_args.push(Collection::empty());
                continue;
            }
            // Literals cannot read or mutate a scope. Do not build a complete
            // receiver context (providers, caches, factory) just to read one.
            if let ExpressionNode::Literal(literal) = arg {
                evaluated_args.push(Collection::single(self.evaluate_literal(&literal.value)?));
                continue;
            }
            // Get parameter metadata to check if this should be evaluated as an expression
            let _should_evaluate_as_expression = metadata
                .signature
                .parameters
                .get(i)
                .map(|param| param.is_expression)
                .unwrap_or(true); // Default to true for backward compatibility

            // Determine which context to use for this argument
            let use_receiver_ctx = has_input
                && !Self::expr_has_identifier_or_property(arg)
                && !matches!(
                    metadata.argument_evaluation,
                    crate::evaluator::function_registry::ArgumentEvaluationStrategy::Root
                );

            let eval_ctx: &EvaluationContext = if use_receiver_ctx {
                receiver_context
                    .get_or_insert_with(|| context.receiver_context(input_values.clone()))
            } else {
                context
            };

            // Evaluate each argument in an isolated nested scope so variables defined
            // within one argument do not collide with or leak into other arguments.
            let nested_ctx = eval_ctx.nest();
            let arg_result = async_evaluator.evaluate(arg, &nested_ctx).await?;
            evaluated_args.push(arg_result.value);
        }

        // Call the pure function with pre-evaluated arguments
        if evaluator.supports_sync() {
            let limits = context.value_limits();
            if limits.is_enabled() {
                return super::function_registry::evaluate_prepared(
                    evaluator.as_ref(),
                    input_values,
                    &evaluated_args,
                    limits,
                );
            }
            return evaluator.evaluate_sync(input_values, evaluated_args);
        }
        evaluator.evaluate(input_values, evaluated_args).await
    }

    /// Evaluate a provider-dependent pure function (terminology, model, or trace provider needed)
    async fn evaluate_provider_pure_function(
        &self,
        evaluator: &std::sync::Arc<
            dyn crate::evaluator::function_registry::ProviderPureFunctionEvaluator,
        >,
        arguments: &[ExpressionNode],
        context: &EvaluationContext,
        input_values: Collection,
        async_evaluator: &AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        let metadata = evaluator.metadata();

        // Pre-evaluate all arguments based on the function's evaluation strategy and parameter metadata
        let mut evaluated_args = Vec::with_capacity(arguments.len());

        for (i, arg) in arguments.iter().enumerate() {
            if matches!(arg, ExpressionNode::Collection(collection) if collection.elements.is_empty())
            {
                evaluated_args.push(Collection::empty());
                continue;
            }
            if let ExpressionNode::Literal(literal) = arg {
                evaluated_args.push(Collection::single(self.evaluate_literal(&literal.value)?));
                continue;
            }
            // Get parameter metadata to check if this should be evaluated as an expression
            let _should_evaluate_as_expression = metadata
                .signature
                .parameters
                .get(i)
                .map(|param| param.is_expression)
                .unwrap_or(true); // Default to true for backward compatibility

            // Evaluate each argument in an isolated nested scope so variables defined
            // within one argument do not collide with or leak into other arguments.
            let nested_ctx = match metadata.argument_evaluation {
                crate::evaluator::function_registry::ArgumentEvaluationStrategy::Root => {
                    context.nest()
                }
                _ => context.nest(),
            };
            let arg_result = async_evaluator.evaluate(arg, &nested_ctx).await?;
            evaluated_args.push(arg_result.value);
        }

        let limits = context.value_limits();
        if limits.is_enabled() {
            for arg in &evaluated_args {
                limits.check_values(arg)?;
            }
        }

        // Call the provider pure function with pre-evaluated arguments and context for providers
        evaluator
            .evaluate(input_values, evaluated_args, context)
            .await
    }

    // Heuristic to detect if an argument expression references identifiers or properties
    // If it does not, we allow evaluating it against the method receiver context
    fn expr_has_identifier_or_property(expr: &crate::ast::ExpressionNode) -> bool {
        use crate::ast::ExpressionNode as EN;
        match expr {
            EN::Identifier(_) => true,
            EN::PropertyAccess(_) => true,
            EN::Variable(_) => true,
            EN::MethodCall(m) => {
                Self::expr_has_identifier_or_property(&m.object)
                    || m.arguments
                        .iter()
                        .any(Self::expr_has_identifier_or_property)
            }
            EN::FunctionCall(f) => f
                .arguments
                .iter()
                .any(Self::expr_has_identifier_or_property),
            EN::BinaryOperation(b) => {
                Self::expr_has_identifier_or_property(&b.left)
                    || Self::expr_has_identifier_or_property(&b.right)
            }
            EN::UnaryOperation(u) => Self::expr_has_identifier_or_property(&u.operand),
            EN::IndexAccess(i) => {
                Self::expr_has_identifier_or_property(&i.object)
                    || Self::expr_has_identifier_or_property(&i.index)
            }
            EN::Collection(c) => c.elements.iter().any(Self::expr_has_identifier_or_property),
            EN::Parenthesized(e) => Self::expr_has_identifier_or_property(e),
            EN::TypeCheck(t) => Self::expr_has_identifier_or_property(&t.expression),
            EN::TypeCast(t) => Self::expr_has_identifier_or_property(&t.expression),
            EN::Union(u) => {
                Self::expr_has_identifier_or_property(&u.left)
                    || Self::expr_has_identifier_or_property(&u.right)
            }
            EN::Literal(_) => false,
            _ => false,
        }
    }

    /// Evaluate function with root context argument evaluation
    #[allow(dead_code)]
    async fn evaluate_function_with_root_context(
        &self,
        evaluator: std::sync::Arc<dyn crate::evaluator::function_registry::FunctionEvaluator>,
        arguments: &[ExpressionNode],
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        // For now, delegate to the function's internal logic but with a flag that this should use root context
        // In the future, we'll pre-evaluate arguments here with root context
        // This is a transitional approach - the function still handles its own context management
        // but the evaluator has identified it as needing root context evaluation
        let async_evaluator = AsyncNodeEvaluator::new(self);

        evaluator
            .evaluate(
                context.input_collection().clone(),
                context,
                arguments.to_vec(),
                async_evaluator,
            )
            .await
    }

    #[allow(dead_code)]
    async fn evaluate_function_with_pre_evaluated_args(
        &self,
        function_name: &str,
        arguments: &[ExpressionNode],
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        // TARGETED FIX: For combine function, we need to evaluate arguments against the original
        // Patient resource, not the narrowed context. Since our context system doesn't preserve
        // the original resource properly, we'll implement a workaround specific to the combine
        // function by manually reconstructing what the original context should be.

        // For now, let's just implement the combine function directly without pre-evaluation
        // This bypasses the context issue entirely
        match function_name {
            "combine" => {
                return self
                    .evaluate_combine_function_directly(arguments, context)
                    .await;
            }
            _ => {
                // For other functions, fall back to normal evaluation
                let evaluator = self
                    .function_registry
                    .get_function(function_name)
                    .ok_or_else(|| {
                        FhirPathError::evaluation_error(
                            crate::core::error_code::FP0054,
                            format!("Unknown function: {function_name}"),
                        )
                    })?;

                let async_evaluator = AsyncNodeEvaluator::new(self);
                return evaluator
                    .evaluate(
                        context.input_collection().clone(),
                        context,
                        arguments.to_vec(),
                        async_evaluator,
                    )
                    .await;
            }
        }
    }

    /// Direct implementation of combine function to work around context issues
    #[allow(dead_code)]
    async fn evaluate_combine_function_directly(
        &self,
        arguments: &[ExpressionNode],
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        if arguments.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::FP0053,
                "combine function requires exactly one argument".to_string(),
            ));
        }

        // Get the input collection (left side of combine)
        let left_collection = context.input_collection().clone();

        // SPECIAL HANDLING: We need to evaluate the argument in the context of the original
        // Patient resource. Since our context system doesn't preserve this properly, we'll
        // use a different approach.

        // First, try to find a Resource value in the current context that looks like the Patient
        // by traversing up the context chain or looking for a Resource type
        let right_collection = match self
            .evaluate_expression_in_patient_context(&arguments[0], context)
            .await
        {
            Ok(result) => result.value,
            Err(_) => {
                // If that fails, fall back to evaluating in current context
                let result = self.evaluate_node_inner(&arguments[0], context).await?;
                result.value
            }
        };

        // Combine the collections
        let mut combined = left_collection.into_vec();
        combined.extend(right_collection);

        Ok(EvaluationResult {
            value: crate::core::Collection::from(combined),
        })
    }

    /// Evaluate argument in resource context following FHIR specification
    #[allow(dead_code)]
    async fn evaluate_expression_in_patient_context(
        &self,
        expression: &ExpressionNode,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        let root_input = if let Some(resource_var) = context.get_variable("%resource") {
            // Use the %resource variable (FHIR-defined)
            Collection::single(resource_var.clone())
        } else if let Some(context_var) = context.get_variable("%context") {
            Collection::single(context_var.clone())
        } else {
            context.input_collection().clone()
        };

        // Create a new evaluation context with the resource input
        let resource_context = EvaluationContext::new(
            root_input,
            context.model_provider().clone(),
            context.terminology_provider().cloned(),
            context.validation_provider().cloned(),
            context.trace_provider().cloned(),
        );

        // Evaluate the expression in the resource context
        self.evaluate_node_inner(expression, &resource_context)
            .await
    }

    /// Evaluate an index operation (e.g., collection[0])
    pub(super) async fn evaluate_index_operation(
        &self,
        collection: Collection,
        index: Collection,
    ) -> Result<EvaluationResult> {
        self.evaluate_index_sync(collection, index)
    }

    pub(super) fn evaluate_index_sync(
        &self,
        collection: Collection,
        index: Collection,
    ) -> Result<EvaluationResult> {
        // Index should be a single integer
        if let Some(index_value) = index.first() {
            if let FhirPathValue::Integer(idx, _, _) = index_value {
                if *idx < 0 {
                    // Negative indices not supported
                    return Ok(EvaluationResult {
                        value: Collection::empty(),
                    });
                }

                Ok(EvaluationResult {
                    value: collection.select_at(*idx as usize),
                })
            } else {
                Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0051,
                    "Index must be an integer".to_string(),
                ))
            }
        } else {
            // Empty index returns empty result
            Ok(EvaluationResult {
                value: Collection::empty(),
            })
        }
    }

    /// Special handler for union operator (|)
    /// Both sides should be evaluated with fresh context and merged
    async fn evaluate_union_operator(
        &self,
        left: Collection,
        right: Collection,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        // Use our UnionOperatorEvaluator directly for proper deduplication
        let union_evaluator = UnionOperatorEvaluator::new();
        union_evaluator
            .evaluate(Collection::empty(), context, left, right)
            .await
    }

    /// Special handler for 'is' type operator
    /// Right side is type identifier, not evaluated expression
    async fn evaluate_is_operator(
        &self,
        left: Collection,
        right: Collection,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        // Delegate to the type operator from registry
        if let Some(evaluator) = self
            .operator_registry
            .get_binary_operator(&crate::ast::BinaryOperator::Is)
        {
            evaluator
                .evaluate(Collection::empty(), context, left, right)
                .await
        } else {
            Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "Is operator not registered".to_string(),
            ))
        }
    }

    /// Special handler for 'as' type operator
    /// Right side is type identifier, not evaluated expression
    async fn evaluate_as_operator(
        &self,
        left: Collection,
        right: Collection,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        // Delegate to the type operator from registry
        if let Some(evaluator) = self
            .operator_registry
            .get_binary_operator(&crate::ast::BinaryOperator::As)
        {
            evaluator
                .evaluate(Collection::empty(), context, left, right)
                .await
        } else {
            Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "As operator not registered".to_string(),
            ))
        }
    }
}

/// Async node evaluator wrapper for function evaluation
pub struct AsyncNodeEvaluator<'a> {
    evaluator: &'a Evaluator,
    vm: Option<super::vm::Callback<'a>>,
}

impl<'a> AsyncNodeEvaluator<'a> {
    fn new(evaluator: &'a Evaluator) -> Self {
        Self {
            evaluator,
            vm: None,
        }
    }

    pub(super) fn for_vm(
        evaluator: &'a Evaluator,
        bridge: &'a super::vm::Bridge,
        program: Arc<super::vm::Program>,
    ) -> Self {
        Self {
            evaluator,
            vm: Some(super::vm::Callback::new(bridge, program)),
        }
    }

    /// Evaluate a node asynchronously within a given context
    pub async fn evaluate(
        &self,
        node: &ExpressionNode,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        match &self.vm {
            Some(callback) => callback.evaluate(self.evaluator, node, context).await,
            None => self.evaluator.evaluate_node_inner(node, context).await,
        }
    }
}

#[cfg(test)]
mod deep_nesting_tests {
    use crate::core::Collection;
    use crate::create_function_registry;
    use crate::evaluator::EvaluationContext;
    use octofhir_fhir_model::EmptyModelProvider;
    use std::sync::Arc;

    #[tokio::test]
    async fn test_deeply_nested_binary_operations() {
        // Test that deeply nested expressions don't cause stack overflow
        // Create a deeply nested addition: 1 + 1 + 1 + ... + 1 (20 levels - conservative for async_recursion)
        let mut expr = "1".to_string();
        for _ in 0..20 {
            expr = format!("({} + 1)", expr);
        }

        let model_provider = Arc::new(EmptyModelProvider);
        let engine = crate::FhirPathEngine::new(
            Arc::new(create_function_registry()),
            model_provider.clone(),
        )
        .await
        .expect("engine creation");

        let context = EvaluationContext::new(Collection::empty(), model_provider, None, None, None);

        // This should not stack overflow thanks to async_recursion
        let result = engine.evaluate(&expr, &context).await;
        assert!(result.is_ok(), "Deeply nested expression should evaluate");

        let eval_result = result.unwrap();
        assert_eq!(eval_result.value.len(), 1);
        // Result should be 21 (1 + 20 additions of 1)
        match eval_result.value.first() {
            Some(crate::core::FhirPathValue::Integer(21, _, _)) => {
                // Success - got expected value
            }
            _ => panic!("Expected integer 21"),
        }
    }

    #[tokio::test]
    async fn test_deeply_nested_property_access() {
        // Test deeply nested property navigation
        // Create: Patient.name.given.first().value (repeated pattern)
        let expr = "Patient.name.given.first().value.first().value.first().value.first().value.first().value";

        let model_provider = Arc::new(EmptyModelProvider);
        let engine = crate::FhirPathEngine::new(
            Arc::new(create_function_registry()),
            model_provider.clone(),
        )
        .await
        .expect("engine creation");

        let context = EvaluationContext::new(Collection::empty(), model_provider, None, None, None);

        // This should not stack overflow thanks to async_recursion
        let result = engine.evaluate(expr, &context).await;
        assert!(result.is_ok(), "Deeply nested navigation should evaluate");
    }
}
