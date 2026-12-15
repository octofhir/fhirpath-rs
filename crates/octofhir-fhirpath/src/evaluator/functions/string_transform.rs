//! Common singleton rules for transformations on a string receiver.
use crate::core::{
    Collection, FhirPathError, FhirPathValue, Result, error_code, types::computed_element,
};
use crate::evaluator::EvaluationResult;

/// An absent output (for example, substring past the end) differs from "".
pub(super) fn evaluate(
    name: &str,
    input: &Collection,
    transform: impl FnOnce(&str) -> Result<Option<String>>,
) -> Result<EvaluationResult> {
    let value = match input.values() {
        [] => Collection::empty(),
        [FhirPathValue::String(text, _, primitive)] => match transform(text)? {
            Some(result) => Collection::single(FhirPathValue::String(
                result,
                octofhir_fhir_model::type_constants::STRING_TYPE.clone(),
                computed_element(primitive),
            )),
            None => Collection::empty(),
        },
        [value] => {
            return Err(FhirPathError::evaluation_error(
                error_code::FP0055,
                format!("{name} requires a string, got {}", value.type_name()),
            ));
        }
        _ => {
            return Err(FhirPathError::evaluation_error(
                error_code::FP0054,
                format!("{name} requires a single string, got {} items", input.len()),
            ));
        }
    };
    Ok(EvaluationResult::new(value))
}
