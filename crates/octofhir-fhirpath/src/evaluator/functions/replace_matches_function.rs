//! replaceMatches function implementation
//!
//! The replaceMatches function returns the input string with all matches of a
//! regular expression pattern replaced by the provided substitution.

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// replaceMatches function evaluator
#[derive(Clone)]
pub struct ReplaceMatchesFunctionEvaluator {
    compiled: Option<Arc<super::regex_cache::PreparedRegex>>,
    metadata: FunctionMetadata,
}

impl ReplaceMatchesFunctionEvaluator {
    /// Create a new replaceMatches function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            compiled: None,
            metadata: FunctionMetadata {
                name: "replaceMatches".to_string(),
                description: "Replaces all matches of a regular expression pattern in a string with the substitution".to_string(),
                signature: FunctionSignature {
                    input_type: "String".to_string(),
                    parameters: vec![
                        FunctionParameter {
                            name: "pattern".to_string(),
                            parameter_type: vec!["String".to_string()],
                            optional: false,
                            is_expression: false,
                            description: "Regular expression pattern to match".to_string(),
                            default_value: None,
                        },
                        FunctionParameter {
                            name: "substitution".to_string(),
                            parameter_type: vec!["String".to_string()],
                            optional: false,
                            is_expression: false,
                            description: "Replacement text for each match".to_string(),
                            default_value: None,
                        },
                        FunctionParameter {
                            name: "flags".to_string(),
                            parameter_type: vec!["String".to_string()],
                            optional: true,
                            is_expression: false,
                            description: "Regex flags: 'i' case-insensitive, 'm' multi-line".to_string(),
                            default_value: None,
                        },
                    ],
                    return_type: "String".to_string(),
                    polymorphic: false,
                    min_params: 2,
                    max_params: Some(3),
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
impl PureFunctionEvaluator for ReplaceMatchesFunctionEvaluator {
    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn prepare(&self, args: &[Collection]) -> Option<Arc<dyn PureFunctionEvaluator>> {
        let pattern = args.first()?.first()?.as_string()?;
        let flags = super::regex_cache::flags_arg(args, 2, "replaceMatches").ok()?;
        let effective = super::regex_cache::effective_pattern(pattern, &flags).ok()?;
        // Keep compiled-plan retention bounded even for adversarial regexes.
        // Oversized/expensive patterns keep the normal runtime compilation path.
        let mut evaluator = self.clone();
        evaluator.compiled = Some(super::regex_cache::PreparedRegex::new(
            pattern, &flags, &effective,
        )?);
        Some(Arc::new(evaluator))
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
        if !(2..=3).contains(&args.len()) {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                format!(
                    "replaceMatches function expects 2 or 3 arguments, got {}",
                    args.len()
                ),
            ));
        }
        let flags = super::regex_cache::flags_arg(args, 2, "replaceMatches")?;

        // Get the pattern argument (pre-evaluated)
        let pattern_arg = &args[0];
        if pattern_arg.is_empty() {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }

        if pattern_arg.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "replaceMatches function pattern parameter must evaluate to a single value"
                    .to_string(),
            ));
        }

        let pattern = pattern_arg
            .first()
            .and_then(|v| v.as_string())
            .ok_or_else(|| {
                FhirPathError::evaluation_error(
                    crate::core::error_code::FP0055,
                    "replaceMatches function pattern parameter must be a string".to_string(),
                )
            })?;

        // Get the substitution argument (pre-evaluated)
        let substitution_arg = &args[1];
        if substitution_arg.is_empty() {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }

        if substitution_arg.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "replaceMatches function substitution parameter must evaluate to a single value"
                    .to_string(),
            ));
        }

        let substitution = substitution_arg
            .first()
            .and_then(|v| v.as_string())
            .ok_or_else(|| {
                FhirPathError::evaluation_error(
                    crate::core::error_code::FP0055,
                    "replaceMatches function substitution parameter must be a string".to_string(),
                )
            })?;

        if input.is_empty() {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }

        let regex = if pattern.is_empty() {
            None
        } else {
            Some(super::regex_cache::regex_for(
                self.compiled.as_ref(),
                pattern,
                &flags,
                || super::regex_cache::effective_pattern(pattern, &flags),
            )?)
        };

        let mut results = Vec::with_capacity(input.len());
        for value in input {
            if let FhirPathValue::String(content, _, primitive) = &value {
                let replaced = if let Some(regex) = &regex {
                    if max_string_bytes == usize::MAX {
                        regex.replace_all(content, substitution).into_owned()
                    } else {
                        replace_bounded(regex, content, substitution, max_string_bytes)?
                    }
                } else {
                    content.clone()
                };

                results.push(FhirPathValue::String(
                    replaced,
                    octofhir_fhir_model::type_constants::STRING_TYPE.clone(),
                    crate::core::types::computed_element(primitive),
                ));
            } else {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0055,
                    format!(
                        "replaceMatches function can only be applied to strings, got {}",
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

/// Build replacements incrementally. A single expansion can repeat a large
/// capture many times, so check each reference separately.
fn replace_bounded(
    regex: &regex::Regex,
    input: &str,
    replacement: &str,
    max: usize,
) -> Result<String> {
    use crate::evaluator::context::check_string_size;
    use std::sync::LazyLock;
    // Let the regex crate resolve references and escaped dollars. Boundaries
    // follow its unbraced ASCII names and braced arbitrary capture names.
    static REFERENCE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\$(?:\$|\{[^}]*\}|[a-zA-Z0-9_]+)").expect("valid capture syntax")
    });
    let mut output = String::new();
    let mut cursor = 0;
    if !replacement.contains('$') {
        for found in regex.find_iter(input) {
            checked_push(&mut output, &input[cursor..found.start()], max)?;
            checked_push(&mut output, replacement, max)?;
            cursor = found.end();
        }
    } else {
        for captures in regex.captures_iter(input) {
            let found = captures.get(0).expect("a match always has capture zero");
            checked_push(&mut output, &input[cursor..found.start()], max)?;
            let mut offset = 0;
            for reference in REFERENCE.find_iter(replacement) {
                checked_push(&mut output, &replacement[offset..reference.start()], max)?;
                captures.expand(reference.as_str(), &mut output);
                check_string_size(output.len(), max)?;
                offset = reference.end();
            }
            checked_push(&mut output, &replacement[offset..], max)?;
            cursor = found.end();
        }
    }
    checked_push(&mut output, &input[cursor..], max)?;
    Ok(output)
}

fn checked_push(output: &mut String, text: &str, max: usize) -> Result<()> {
    crate::evaluator::context::check_string_size(output.len().saturating_add(text.len()), max)?;
    output.push_str(text);
    Ok(())
}
