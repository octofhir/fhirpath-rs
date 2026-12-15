//! Ordered collection construction (FHIRPath 3.1 ballot, FHIR-57835).

use std::sync::Arc;

use crate::ast::ExpressionNode;
use crate::core::{Collection, FhirPathError, Result};
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, LazyFunctionEvaluator, NullPropagationStrategy,
};
use crate::evaluator::{AsyncNodeEvaluator, EvaluationContext, EvaluationResult};

/// List function evaluator
pub struct ListFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl ListFunctionEvaluator {
    /// Create a new list function evaluator
    pub fn create() -> Arc<dyn LazyFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "list".to_string(),
                description: "Append argument collections in order, retaining duplicates."
                    .to_string(),
                signature: FunctionSignature {
                    input_type: "Collection".to_string(),
                    parameters: vec![FunctionParameter {
                        name: "item".to_string(),
                        parameter_type: vec!["Any".to_string()],
                        optional: false,
                        is_expression: true,
                        description: "Value expressions to evaluate in order".to_string(),
                        default_value: None,
                    }],
                    return_type: "Collection".to_string(),
                    polymorphic: true,
                    min_params: 1,
                    max_params: None, // Unlimited parameters
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::None,
                empty_propagation: EmptyPropagation::NoPropagation,
                deterministic: true,
                category: FunctionCategory::Combining,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl LazyFunctionEvaluator for ListFunctionEvaluator {
    async fn evaluate(
        &self,
        _input: Collection,
        context: &EvaluationContext,
        args: Vec<ExpressionNode>,
        evaluator: AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        self.evaluate_borrowed(_input, context, &args, evaluator)
            .await
    }

    async fn evaluate_borrowed(
        &self,
        _input: Collection,
        context: &EvaluationContext,
        args: &[ExpressionNode],
        evaluator: AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        if args.is_empty() {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "list function requires at least one argument".to_string(),
            ));
        }

        // Evaluate in the caller's scope. Check the running total before
        // appending so even a downstream first() cannot bypass the limit.
        let limits = context.value_limits();
        let mut items = Vec::new();
        for expression in args {
            let result = evaluator.evaluate(expression, context).await?;
            limits.check(items.len().saturating_add(result.value.len()))?;
            result.value.append_to(&mut items);
        }
        Ok(EvaluationResult::new(Collection::from(items)))
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
