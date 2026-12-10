//! ConvertsToInteger function implementation
//!
//! The convertsToInteger function tests whether a value can be converted to an integer.
//! Syntax: value.convertsToInteger()

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

use super::to_integer_function::to_integer;

/// ConvertsToInteger function evaluator
pub struct ConvertsToIntegerFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl ConvertsToIntegerFunctionEvaluator {
    /// Create a new convertsToInteger function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "convertsToInteger".to_string(),
                description: "Tests whether a value can be converted to an integer".to_string(),
                signature: FunctionSignature {
                    input_type: "Any".to_string(),
                    parameters: vec![],
                    return_type: "Boolean".to_string(),
                    polymorphic: false,
                    min_params: 0,
                    max_params: Some(0),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: true,
                category: FunctionCategory::Conversion,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for ConvertsToIntegerFunctionEvaluator {
    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        super::require_single("convertsToInteger", &input)?;
        if !args.is_empty() {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "convertsToInteger function takes no arguments".to_string(),
            ));
        }

        let value = input
            .first()
            .map(|value| Collection::single(FhirPathValue::boolean(to_integer(value).is_some())))
            .unwrap_or_else(Collection::empty);
        Ok(EvaluationResult { value })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
