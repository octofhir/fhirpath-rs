//! Split function implementation
//!
//! The split function splits a string into a collection of strings based on a separator.
//! Syntax: string.split(separator)

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Split function evaluator
pub struct SplitFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl SplitFunctionEvaluator {
    /// Create a new split function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "split".to_string(),
                description: "Splits a string into a collection of strings based on a separator"
                    .to_string(),
                signature: FunctionSignature {
                    input_type: "String".to_string(),
                    parameters: vec![FunctionParameter {
                        name: "separator".to_string(),
                        parameter_type: vec!["String".to_string()],
                        optional: false,
                        is_expression: false,
                        description: "String separator to split on".to_string(),
                        default_value: None,
                    }],
                    return_type: "Collection".to_string(),
                    polymorphic: false,
                    min_params: 1,
                    max_params: Some(1),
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
impl PureFunctionEvaluator for SplitFunctionEvaluator {
    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync_borrowed(input, &args)
    }

    fn evaluate_sync_borrowed(
        &self,
        input: Collection,
        args: &[Collection],
    ) -> Result<EvaluationResult> {
        self.evaluate_sync_with_limits(input, args, usize::MAX, usize::MAX)
    }

    fn evaluate_sync_with_limits(
        &self,
        input: Collection,
        args: &[Collection],
        max_items: usize,
        max_string_bytes: usize,
    ) -> Result<EvaluationResult> {
        if args.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "split function requires exactly one argument (separator)".to_string(),
            ));
        }

        if input.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "split function can only be called on a single string value".to_string(),
            ));
        }

        // Get the input string
        let input_str = match &input[0] {
            FhirPathValue::String(s, _, _) => s.as_str(),
            _ => {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0055,
                    "split function can only be called on string values".to_string(),
                ));
            }
        };

        // Get the pre-evaluated separator argument
        if args[0].len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0056,
                "split function separator argument must be a single value".to_string(),
            ));
        }

        let separator_str = match &args[0][0] {
            FhirPathValue::String(s, _, _) => s.as_str(),
            _ => {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0057,
                    "split function separator argument must be a string".to_string(),
                ));
            }
        };

        if max_items != usize::MAX {
            let count = if separator_str.is_empty() {
                input_str.chars().take(max_items + 1).count()
            } else {
                input_str.split(separator_str).take(max_items + 1).count()
            };
            crate::evaluator::context::ValueLimits {
                items: max_items,
                string_bytes: max_string_bytes,
            }
            .check(count)?;
        }
        // Split the string
        let parts: Vec<FhirPathValue> = if separator_str.is_empty() {
            // If separator is empty, split into individual characters
            input_str
                .chars()
                .map(|c| FhirPathValue::string(c.to_string()))
                .collect()
        } else {
            // Split by separator
            input_str
                .split(separator_str)
                .map(|s| FhirPathValue::string(s.to_string()))
                .collect()
        };

        Ok(EvaluationResult {
            value: crate::core::Collection::from(parts),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
