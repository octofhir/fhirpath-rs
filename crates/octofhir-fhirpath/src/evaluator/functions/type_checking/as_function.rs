//! As function implementation
//!
//! The as function attempts to cast a value to a specific type.
//! Syntax: value.as(TypeName)

use async_trait::async_trait;
use std::sync::Arc;

use crate::ast::ExpressionNode;
use crate::core::{Collection, FhirPathError, Result};
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, LazyFunctionEvaluator, NullPropagationStrategy,
};
use crate::evaluator::functions::type_checking::type_match::{TypeTarget, type_argument};
use crate::evaluator::{AsyncNodeEvaluator, EvaluationContext, EvaluationResult};

/// As function evaluator for type casting
pub struct AsFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl Default for AsFunctionEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl AsFunctionEvaluator {
    /// Create a new as function evaluator
    pub fn new() -> Self {
        Self {
            metadata: create_metadata(),
        }
    }

    /// Create an Arc-wrapped instance for registry registration
    pub fn create() -> Arc<dyn LazyFunctionEvaluator> {
        Arc::new(Self::new())
    }
}

#[async_trait]
impl LazyFunctionEvaluator for AsFunctionEvaluator {
    async fn evaluate(
        &self,
        input: Collection,
        context: &EvaluationContext,
        args: Vec<ExpressionNode>,
        _evaluator: AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        self.evaluate_borrowed(input, context, &args, _evaluator)
            .await
    }

    async fn evaluate_borrowed(
        &self,
        input: Collection,
        context: &EvaluationContext,
        args: &[ExpressionNode],
        _evaluator: AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        // Check argument count
        if args.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "as function requires exactly one argument",
            ));
        }

        let type_name = type_argument(&args[0], crate::core::error_code::FP0055)?;
        let model = context.model_provider().as_ref();
        let target =
            TypeTarget::require(&type_name, model, crate::core::error_code::FP0055).await?;
        // FHIR's own invariants (notably `dom-3`, `dom-4`) apply `as()` to
        // multi-item collections like `descendants().as(canonical)`. Apply
        // the cast per-item, equivalent to `ofType()` on a collection: items
        // that cast successfully are kept, others are dropped.
        if context.strict_type_casts() && input.len() > 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "as() requires a singleton input; use ofType() to filter collections",
            ));
        }

        Ok(EvaluationResult {
            value: target.filter(input, model),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}

/// Create metadata for the as function
fn create_metadata() -> FunctionMetadata {
    FunctionMetadata {
        name: "as".to_string(),
        description: "Cast value to specified type".to_string(),
        signature: FunctionSignature {
            input_type: "Any".to_string(),
            parameters: vec![FunctionParameter {
                name: "type".to_string(),
                parameter_type: vec!["String".to_string()],
                optional: false,
                is_expression: false,
                description: "Type identifier or string literal to cast to".to_string(),
                default_value: None,
            }],
            return_type: "Any".to_string(),
            polymorphic: true,
            min_params: 1,
            max_params: Some(1),
        },
        argument_evaluation: ArgumentEvaluationStrategy::Current,
        null_propagation: NullPropagationStrategy::Focus,
        empty_propagation: EmptyPropagation::Propagate,
        deterministic: true,
        category: FunctionCategory::Utility,
        requires_terminology: false,
        requires_model: true, // Requires ModelProvider for strict schema-based type casting
    }
}
