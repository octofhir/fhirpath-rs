//! Singleton operands for string predicates and substring positions.
use crate::core::{Collection, FhirPathError, FhirPathValue, Result, error_code};
use crate::evaluator::EvaluationResult;

fn evaluate(
    name: &str,
    input: &Collection,
    args: &[Collection],
    search: impl FnOnce(&str, &str) -> FhirPathValue,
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
        value: Collection::single(search(text, pattern)),
    })
}

pub(super) fn predicate(
    name: &str,
    input: &Collection,
    args: &[Collection],
    predicate: impl FnOnce(&str, &str) -> bool,
) -> Result<EvaluationResult> {
    evaluate(name, input, args, |text, pattern| {
        FhirPathValue::boolean(predicate(text, pattern))
    })
}

pub(super) fn position(
    name: &str,
    input: &Collection,
    args: &[Collection],
    find: impl FnOnce(&str, &str) -> Option<usize>,
) -> Result<EvaluationResult> {
    evaluate(name, input, args, |text, pattern| {
        // find/rfind return byte offsets. Count only the prefix in Unicode scalars.
        let offset = find(text, pattern).map_or(-1, |byte| text[..byte].chars().count() as i64);
        FhirPathValue::integer(offset)
    })
}
