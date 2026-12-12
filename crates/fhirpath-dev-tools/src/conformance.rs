//! Causes of known differences against the unmodified upstream snapshots.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::LazyLock};

/// An explained difference, not a replacement for the test's actual result.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FailureClassification {
    /// Implementation, test, specification, integration or infrastructure.
    pub cause: String,
    /// What differs and why.
    pub note: String,
    /// Supporting specification or upstream issue.
    pub reference: String,
}

static CLASSIFICATIONS: LazyLock<HashMap<String, FailureClassification>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../test-cases/official/failure-causes.json"
    )))
    .expect("valid checked-in conformance classifications")
});

/// Look up a cause by the original suite and case name.
pub fn classify_failure(suite: &str, name: &str) -> Option<&'static FailureClassification> {
    CLASSIFICATIONS.get(&format!("{suite}/{name}"))
}

/// A failure to load an input is independent of the expression. Classify
/// this specific parser limitation only while it is the actual failure.
pub fn classify_input_error(error: &str) -> Option<&'static FailureClassification> {
    const NOTE: &str = "The input contains a number outside the supported Decimal range. \
        Exact JSON parsing rejects the resource before evaluation.";
    const SOURCE: &str = "https://github.com/octofhir/fhirpath-rs/blob/75e008bba767ed736dc6ec858dcb44e137b7f651/docs/src/content/docs/json-precision.mdx";
    static RANGE: LazyLock<FailureClassification> = LazyLock::new(|| FailureClassification {
        cause: "implementation".into(),
        note: NOTE.into(),
        reference: SOURCE.into(),
    });
    (error.starts_with("Failed to load input from ")
        && error.contains(": Failed to parse JSON in ")
        && error.ends_with(": JSON decimal exceeds supported precision"))
    .then(|| &*RANGE)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_classification_has_a_cause_explanation_and_reference() {
        assert!(!CLASSIFICATIONS.is_empty());
        for (name, entry) in CLASSIFICATIONS.iter() {
            assert!(name.contains('/'));
            assert!(
                [
                    "implementation",
                    "test",
                    "specification",
                    "integration",
                    "infrastructure"
                ]
                .contains(&entry.cause.as_str())
            );
            assert!(!entry.note.is_empty());
            assert!(entry.reference.starts_with("https://"));
        }
    }
    #[test]
    fn unknown_failures_are_not_silently_declared_expected() {
        assert!(classify_failure("new-suite", "new-regression").is_none());
    }
}
