//! Length function implementation
//!
//! Count Unicode scalar values in a single string.
//! Syntax: string.length()

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Length function evaluator
pub struct LengthFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl LengthFunctionEvaluator {
    /// Create a new length function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "length".to_string(),
                description: "Returns the number of Unicode scalar values in a string".to_string(),
                signature: FunctionSignature {
                    input_type: "String".to_string(),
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
                category: FunctionCategory::StringManipulation,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for LengthFunctionEvaluator {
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

    fn evaluate_sync(&self, input: Collection, _args: Vec<Collection>) -> Result<EvaluationResult> {
        if !_args.is_empty() {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "length function takes no arguments".to_string(),
            ));
        }

        let value = match input.values() {
            [] => Collection::empty(),
            [FhirPathValue::String(s, ..)] => {
                Collection::single(FhirPathValue::integer(s.chars().count() as i64))
            }
            [_] => {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0055,
                    "length requires a string",
                ));
            }
            _ => {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0054,
                    "length requires a single string. Use count() to count items",
                ));
            }
        };
        Ok(EvaluationResult::new(value))
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
