//! Ceiling function implementation
//!
//! The ceiling function returns the smallest integer greater than or equal to the input.
//! Syntax: number.ceiling()

use rust_decimal::Decimal;
use std::sync::Arc;

use crate::core::{Collection, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Ceiling function evaluator
pub struct CeilingFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl CeilingFunctionEvaluator {
    /// Create a new ceiling function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "ceiling".to_string(),
                description: "Returns the smallest integer greater than or equal to the input"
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
impl PureFunctionEvaluator for CeilingFunctionEvaluator {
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
        super::round_function::to_integer_or_quantity("ceiling", input, &args, Decimal::ceil)
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
