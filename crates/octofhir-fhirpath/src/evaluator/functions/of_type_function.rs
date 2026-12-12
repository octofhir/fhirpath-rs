//! ofType function implementation
//!
//! The ofType function returns a collection that contains all items in the input
//! collection that are of the given type or a subclass thereof.
//! Per FHIRPath spec: "ofType(type : type specifier) : collection"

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

/// ofType function evaluator for filtering collections by type
pub struct OfTypeFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl Default for OfTypeFunctionEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl OfTypeFunctionEvaluator {
    /// Create a new ofType function evaluator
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
impl LazyFunctionEvaluator for OfTypeFunctionEvaluator {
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
        // Spec: ofType(type) filters the input collection to only items of the specified type

        // Check argument count
        if args.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0062,
                "ofType function requires exactly one argument",
            ));
        }

        let type_name = type_argument(&args[0], crate::core::error_code::FP0062)?;
        let model = context.model_provider().as_ref();
        let target =
            TypeTarget::require(&type_name, model, crate::core::error_code::FP0062).await?;

        Ok(EvaluationResult {
            value: target.filter(input, model),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}

/// Create metadata for the ofType function
fn create_metadata() -> FunctionMetadata {
    FunctionMetadata {
        name: "ofType".to_string(),
        description: "Filter collection to items of specified type or subclass thereof".to_string(),
        signature: FunctionSignature {
            input_type: "Collection".to_string(),
            parameters: vec![FunctionParameter {
                name: "type".to_string(),
                parameter_type: vec!["String".to_string()],
                optional: false,
                is_expression: false,
                description: "Type identifier or string literal to filter by".to_string(),
                default_value: None,
            }],
            return_type: "Collection".to_string(),
            polymorphic: true,
            min_params: 1,
            max_params: Some(1),
        },
        argument_evaluation: ArgumentEvaluationStrategy::Current,
        null_propagation: NullPropagationStrategy::Focus,
        empty_propagation: EmptyPropagation::Propagate,
        deterministic: true,
        category: FunctionCategory::FilteringProjection,
        requires_terminology: false,
        requires_model: true, // Requires ModelProvider for strict schema-based type checking
    }
}
