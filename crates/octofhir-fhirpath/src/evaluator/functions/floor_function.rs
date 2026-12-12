//! Floor function implementation
//!
//! The floor function returns the largest integer less than or equal to the input.
//! Syntax: number.floor()

use rust_decimal::Decimal;
use std::sync::Arc;

use crate::core::{Collection, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Floor function evaluator
pub struct FloorFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl FloorFunctionEvaluator {
    /// Create a new floor function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "floor".to_string(),
                description: "Returns the largest integer less than or equal to the input"
                    .to_string(),
                signature: FunctionSignature {
                    input_type: "Number".to_string(),
                    parameters: vec![],
                    return_type: "Integer".to_string(),
                    polymorphic: false,
                    min_params: 0,
                    max_params: Some(0),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: true,
                category: FunctionCategory::Math,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for FloorFunctionEvaluator {
    async fn evaluate(
        &self,
        input: Collection,
        _args: Vec<Collection>,
    ) -> Result<EvaluationResult> {
        self.evaluate_sync(input, _args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        super::round_function::to_integer_or_quantity("floor", input, &args, Decimal::floor)
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
