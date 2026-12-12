//! Join function implementation
//!
//! The join function joins a collection of strings into a single string with a separator.
//! Syntax: `collection.join([separator])`

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Join function evaluator
pub struct JoinFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl JoinFunctionEvaluator {
    /// Create a new join function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "join".to_string(),
                description: "Joins a collection of strings into a single string with a separator"
                    .to_string(),
                signature: FunctionSignature {
                    input_type: "Collection".to_string(),
                    parameters: vec![FunctionParameter {
                        name: "separator".to_string(),
                        parameter_type: vec!["String".to_string()],
                        optional: true,
                        is_expression: false,
                        description: "String separator to join with (default: none)".to_string(),
                        default_value: None,
                    }],
                    return_type: "String".to_string(),
                    polymorphic: false,
                    min_params: 0,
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
impl PureFunctionEvaluator for JoinFunctionEvaluator {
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
        _max_items: usize,
        max_string_bytes: usize,
    ) -> Result<EvaluationResult> {
        if args.len() > 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "join function takes at most one argument (separator)".to_string(),
            ));
        }

        // The separator is optional: without it the strings are concatenated.
        let separator_str = match args.first() {
            None => "",
            Some(arg) if arg.len() != 1 => {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0056,
                    "join function separator argument must be a single value".to_string(),
                ));
            }
            Some(arg) => match &arg[0] {
                FhirPathValue::String(s, _, _) => s.as_str(),
                _ => {
                    return Err(FhirPathError::evaluation_error(
                        crate::core::error_code::FP0057,
                        "join function separator argument must be a string".to_string(),
                    ));
                }
            },
        };

        use std::borrow::Cow;
        let mut joined = String::new();
        for (index, value) in input.iter().enumerate() {
            let text = match value {
                FhirPathValue::String(s, _, _) => Cow::Borrowed(s.as_str()),
                FhirPathValue::Integer(i, _, _) => Cow::Owned(i.to_string()),
                FhirPathValue::Decimal(d, _, _) => Cow::Owned(d.to_string()),
                FhirPathValue::Boolean(b, _, _) => Cow::Owned(b.to_string()),
                FhirPathValue::Date(d, _, _) => Cow::Owned(d.to_string()),
                FhirPathValue::DateTime(dt, _, _) => Cow::Owned(dt.to_string()),
                FhirPathValue::Time(t, _, _) => Cow::Owned(t.to_string()),
                _ => {
                    return Err(FhirPathError::evaluation_error(
                        crate::core::error_code::FP0055,
                        format!(
                            "Cannot convert {} to string for join operation",
                            value.type_name()
                        ),
                    ));
                }
            };
            let separator = if index == 0 { "" } else { separator_str };
            crate::evaluator::context::check_string_size(
                joined
                    .len()
                    .saturating_add(separator.len())
                    .saturating_add(text.len()),
                max_string_bytes,
            )?;
            joined.push_str(separator);
            joined.push_str(&text);
        }

        Ok(EvaluationResult {
            value: crate::core::Collection::from(vec![FhirPathValue::string(joined)]),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
