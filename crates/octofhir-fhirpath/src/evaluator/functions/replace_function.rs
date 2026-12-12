//! Replace function implementation
//!
//! The replace function returns a new string with occurrences of a pattern
//! replaced by a substitution value. It handles empty pattern and substitution
//! arguments according to the FHIRPath specification.

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Replace function evaluator
pub struct ReplaceFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl ReplaceFunctionEvaluator {
    /// Create a new replace function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "replace".to_string(),
                description:
                    "Replaces all instances of a pattern in a string with the substitution"
                        .to_string(),
                signature: FunctionSignature {
                    input_type: "String".to_string(),
                    parameters: vec![
                        FunctionParameter {
                            name: "pattern".to_string(),
                            parameter_type: vec!["String".to_string()],
                            optional: false,
                            is_expression: false,
                            description: "The substring to replace".to_string(),
                            default_value: None,
                        },
                        FunctionParameter {
                            name: "substitution".to_string(),
                            parameter_type: vec!["String".to_string()],
                            optional: false,
                            is_expression: false,
                            description: "The replacement value for each occurrence".to_string(),
                            default_value: None,
                        },
                    ],
                    return_type: "String".to_string(),
                    polymorphic: false,
                    min_params: 2,
                    max_params: Some(2),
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
impl PureFunctionEvaluator for ReplaceFunctionEvaluator {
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
        if args.len() != 2 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                format!("replace function expects 2 arguments, got {}", args.len()),
            ));
        }

        if args[0].is_empty() {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }

        if args[0].len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "replace function pattern parameter must be a single value".to_string(),
            ));
        }

        let pattern = args[0][0].as_string().ok_or_else(|| {
            FhirPathError::evaluation_error(
                crate::core::error_code::FP0055,
                "replace function pattern parameter must be a string".to_string(),
            )
        })?;

        if args[1].is_empty() {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }

        if args[1].len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "replace function substitution parameter must be a single value".to_string(),
            ));
        }

        let substitution = args[1][0].as_string().ok_or_else(|| {
            FhirPathError::evaluation_error(
                crate::core::error_code::FP0055,
                "replace function substitution parameter must be a string".to_string(),
            )
        })?;

        if input.is_empty() {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }

        let mut results = Vec::new();
        for value in input {
            if let FhirPathValue::String(s, _, primitive) = &value {
                if max_string_bytes != usize::MAX && substitution.len() > pattern.len() {
                    // Rust treats the empty pattern as a match at every UTF-8
                    // character boundary, including the start and end.
                    let growth = (substitution.len() - pattern.len())
                        .saturating_mul(s.matches(pattern).count());
                    crate::evaluator::context::check_string_size(
                        s.len().saturating_add(growth),
                        max_string_bytes,
                    )?;
                }
                let replaced = s.replace(pattern, substitution);
                results.push(FhirPathValue::String(
                    replaced,
                    octofhir_fhir_model::type_constants::STRING_TYPE.clone(),
                    crate::core::types::computed_element(primitive),
                ));
            } else {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0055,
                    format!(
                        "replace function can only be applied to strings, got {}",
                        value.type_name()
                    ),
                ));
            }
        }

        Ok(EvaluationResult {
            value: Collection::from(results),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
