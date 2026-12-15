//! Shared singleton evaluation for contains(), startsWith() and endsWith().
use crate::core::{Collection, FhirPathError, FhirPathValue, Result, error_code};
use crate::evaluator::EvaluationResult;

pub(super) fn evaluate(
    name: &str,
    input: &Collection,
    args: &[Collection],
    predicate: impl FnOnce(&str, &str) -> bool,
) -> Result<EvaluationResult> {
    let [argument] = args else {
        return Err(FhirPathError::evaluation_error(
            error_code::FP0053,
            format!("{name} function expects 1 argument, got {}", args.len()),
        ));
    };
    if input.is_empty() || argument.is_empty() {
        return Ok(EvaluationResult {
            value: Collection::empty(),
        });
    }
    if input.len() != 1 || argument.len() != 1 {
        return Err(FhirPathError::evaluation_error(
            error_code::FP0054,
            format!("{name} requires a single string for each operand"),
        ));
    }
    let (Some(text), Some(pattern)) = (input[0].as_string(), argument[0].as_string()) else {
        return Err(FhirPathError::evaluation_error(
            error_code::FP0055,
            format!("{name} requires string operands"),
        ));
    };
    Ok(EvaluationResult {
        value: Collection::single(FhirPathValue::boolean(predicate(text, pattern))),
    })
}
