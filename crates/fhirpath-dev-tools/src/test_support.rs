use octofhir_fhirpath::Collection;
use octofhir_fhirpath::core::node::FhirNode;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Prepared fixture trees are cheap to clone. A rejected file is cached too:
/// each referencing case still reports the parse error with its own test name.
#[derive(Default)]
pub struct InputCache {
    files: HashMap<PathBuf, Result<FhirNode, String>>,
}

impl InputCache {
    pub fn load(
        &mut self,
        suite_dir: &Path,
        filename: &str,
        verbose: bool,
    ) -> Result<FhirNode, String> {
        let primary = suite_dir.join("input").join(filename);
        if let Some(cached) = self.files.get(&primary) {
            return cached.clone();
        }
        let result = Self::read(&primary, filename, verbose);
        self.files.insert(primary, result.clone());
        result
    }

    fn read(primary: &Path, filename: &str, verbose: bool) -> Result<FhirNode, String> {
        let curated = Path::new("test-cases/input").join(filename);
        let local = Path::new("input").join(filename);
        for path in [primary, curated.as_path(), local.as_path()] {
            let content = match std::fs::read_to_string(path) {
                Ok(content) => content,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("Failed to read {}: {e}", path.display())),
            };
            let node = FhirNode::parse_json(&content)
                .map_err(|e| format!("Failed to parse JSON in {}: {e}", path.display()))?;
            if verbose {
                println!("Loaded input file {filename} from {}", path.display());
            }
            return Ok(node);
        }
        Err(format!(
            "Failed to find input file {filename} in {}, {} or {}",
            primary.display(),
            curated.display(),
            local.display()
        ))
    }
}

pub fn deserialize_nullable_input<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: Deserializer<'de>,
{
    let option = Option::<Value>::deserialize(deserializer)?;
    Ok(option.map(|v| if v.is_null() { Value::Null } else { v }))
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TestCase {
    pub name: String,
    pub expression: String,
    #[serde(default, deserialize_with = "deserialize_nullable_input")]
    pub input: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputfile: Option<String>,
    pub expected: Value,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "expectError", alias = "expecterror")]
    pub expect_error: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(default)]
    pub predicate: Option<bool>,
    #[serde(rename = "skipStaticCheck", skip_serializing_if = "Option::is_none")]
    pub skip_static_check: Option<bool>,
    #[serde(rename = "invalidKind", skip_serializing_if = "Option::is_none")]
    pub invalid_kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(rename = "outputTypes", default)]
    pub output_types: Vec<String>,
    // New fields for organized test structure
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subcategory: Option<String>,
    // Fields carried over from the official XML suites
    /// `false` when the outputs may come back in any order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordered: Option<bool>,
    /// Expression selecting the focus the test expression is evaluated on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// Static type(s) of the context, `|`-separated, for semantic checks.
    #[serde(
        rename = "contextType",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub context_type: Option<String>,
    /// The operator or function the test exercises.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub testing: Option<String>,
    /// FHIRPath version that introduced the tested behaviour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TestSuite {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    pub tests: Vec<TestCase>,
    // New fields for organized test structure
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// FHIR version an official suite targets (`r5`, `r6`).
    #[serde(
        rename = "fhirVersion",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub fhir_version: Option<String>,
    /// Group-level mode of an official suite (`strict`, `tx`, `custom`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

pub fn normalize_type_name(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

pub fn collect_type_names(collection: &Collection) -> Vec<String> {
    collection
        .iter()
        .map(|value| value.display_type_name())
        .collect()
}

pub struct TypeMismatch {
    pub expected: Vec<String>,
    pub actual: Vec<String>,
}

pub fn verify_output_types(expected: &[String], actual: &Collection) -> Result<(), TypeMismatch> {
    if expected.is_empty() {
        return Ok(());
    }

    let actual_raw = collect_type_names(actual);
    let actual_norm: Vec<String> = actual_raw.iter().map(|t| normalize_type_name(t)).collect();
    let expected_norm: Vec<String> = expected.iter().map(|t| normalize_type_name(t)).collect();

    if actual_norm == expected_norm {
        Ok(())
    } else {
        Err(TypeMismatch {
            expected: expected.to_vec(),
            actual: actual_raw,
        })
    }
}

/// Like [`compare_results`], but the items may come back in any order.
pub fn compare_results_unordered(expected: &Value, actual: &Collection) -> bool {
    let Ok(Value::Array(mut remaining)) = serde_json::to_value(actual) else {
        return compare_results(expected, actual);
    };
    let Value::Array(wanted) = expected else {
        return compare_results(expected, actual);
    };
    if wanted.len() != remaining.len() {
        return false;
    }
    wanted.iter().all(
        |w| match remaining.iter().position(|a| json_values_equal(a, w)) {
            Some(i) => {
                remaining.swap_remove(i);
                true
            }
            None => false,
        },
    )
}

/// Item types of a result, order-insensitive check against the expected types.
pub fn verify_output_types_unordered(
    expected: &[String],
    actual: &Collection,
) -> Result<(), TypeMismatch> {
    let actual_raw = collect_type_names(actual);
    let mut expected_norm: Vec<String> = expected.iter().map(|t| normalize_type_name(t)).collect();
    let mut actual_norm: Vec<String> = actual_raw.iter().map(|t| normalize_type_name(t)).collect();
    expected_norm.sort();
    actual_norm.sort();
    if expected.is_empty() || expected_norm == actual_norm {
        Ok(())
    } else {
        Err(TypeMismatch {
            expected: expected.to_vec(),
            actual: actual_raw,
        })
    }
}

/// Compare JSON values numerically, independently of integer/float encoding.
/// FHIRPath output types are checked separately by `verify_output_types`.
pub fn json_values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            let decimal = octofhir_fhirpath::core::value::utils::decimal_from_json_number;
            match (decimal(a), decimal(b)) {
                (Some(a), Some(b)) => a == b,
                _ => a == b,
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| json_values_equal(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, a)| b.get(k).is_some_and(|b| json_values_equal(a, b)))
        }
        _ => a == b,
    }
}

pub fn compare_results(expected: &Value, actual: &Collection) -> bool {
    let actual_json = match serde_json::to_value(actual) {
        Ok(json) => json,
        Err(_) => return false,
    };

    if json_values_equal(expected, &actual_json) {
        return true;
    }

    match (expected, &actual_json) {
        (expected_single, actual_json) if actual_json.is_array() => {
            if let Some(actual_arr) = actual_json.as_array() {
                if actual_arr.len() == 1 {
                    json_values_equal(expected_single, &actual_arr[0])
                } else {
                    false
                }
            } else {
                false
            }
        }
        (expected, actual_single) if expected.is_array() => {
            if let Some(expected_arr) = expected.as_array() {
                if expected_arr.len() == 1 {
                    json_values_equal(&expected_arr[0], actual_single)
                } else {
                    json_values_equal(expected, actual_single)
                }
            } else {
                false
            }
        }
        (expected, actual_json) if expected.is_array() && actual_json.is_null() => expected
            .as_array()
            .map(|arr| arr.is_empty())
            .unwrap_or(false),
        (expected, actual_json) if expected.is_null() && actual_json.is_array() => actual_json
            .as_array()
            .map(|arr| arr.is_empty())
            .unwrap_or(false),
        (expected, actual_single) if expected.is_array() => {
            if let Some(expected_arr) = expected.as_array() {
                if expected_arr.len() == 1 {
                    json_values_equal(&expected_arr[0], actual_single)
                } else {
                    false
                }
            } else {
                false
            }
        }
        _ => false,
    }
}

/// The function registry the test runners use: every FHIRPath function, with `hasTemplateIdOf`
/// knowing the C-CDA profiles the official CDA tests name. The reference runner loads the C-CDA
/// IG for them; the tests only need the template of the CCD document profile
/// (hl7.cda.us.ccda 5.0.0, `ContinuityofCareDocumentCCD`).
pub fn test_function_registry() -> octofhir_fhirpath::FunctionRegistry {
    use octofhir_fhirpath::evaluator::functions::{HasTemplateIdOfFunctionEvaluator, TemplateId};
    let mut registry = octofhir_fhirpath::create_function_registry();
    let mut profiles: std::collections::HashMap<String, Vec<TemplateId>> =
        std::collections::HashMap::new();
    profiles.insert(
        "http://hl7.org/cda/us/ccda/StructureDefinition/ContinuityofCareDocumentCCD".to_owned(),
        vec![(
            "2.16.840.1.113883.10.20.22.1.2".to_owned(),
            Some("2024-05-01".to_owned()),
        )],
    );
    registry.register_pure_function(HasTemplateIdOfFunctionEvaluator::with_resolver(
        std::sync::Arc::new(profiles),
    ));
    registry
}

#[cfg(test)]
mod input_cache_tests {
    use super::*;

    #[test]
    fn cache_reuses_shared_nodes_and_separates_suite_directories() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-cases/official");
        let mut cache = InputCache::default();
        let first = cache
            .load(&base.join("r5"), "patient-example.json", false)
            .unwrap();
        let second = cache
            .load(&base.join("r5"), "patient-example.json", false)
            .unwrap();
        let other = cache
            .load(&base.join("r6"), "patient-example.json", false)
            .unwrap();
        assert!(first.identity().is_some());
        assert_eq!(first.identity(), second.identity());
        assert_ne!(first.identity(), other.identity());
        assert_eq!(cache.files.len(), 2);
    }

    #[test]
    fn repeated_errors_do_not_disappear_or_trigger_another_parse() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test-cases/official/r5");
        let mut cache = InputCache::default();
        let name = "parameters-example-large-exponents.json";
        let error = cache.load(&base, name, false).unwrap_err();
        assert!(error.contains("supported precision"));
        assert_eq!(cache.load(&base, name, false).unwrap_err(), error);
        assert_eq!(cache.files.len(), 1);
    }
}
