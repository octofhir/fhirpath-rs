// Copyright 2024 OctoFHIR Team
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Test coverage generation binary for FHIRPath implementation
//!
//! This binary runs all official FHIRPath test suites and generates a comprehensive
//! coverage report saved to TEST_COVERAGE.md

use anyhow::Result;
use chrono::{DateTime, Utc};
use clap::{Arg, Command};
use std::fs;
use std::path::{Path, PathBuf};

// The separate stress driver starts one short-lived worker per case. The
// allocator guard is local to this private binary, never to library consumers.
#[cfg(feature = "stress-worker")]
#[global_allocator]
static HEAP: cap::Cap<std::alloc::System> = cap::Cap::new(std::alloc::System, 128 * 1024 * 1024);

// Integration test runner functionality
mod integration_test_runner {
    use fhirpath_dev_tools::conformance::{
        FailureClassification, classify_failure, classify_input_error,
    };
    use fhirpath_dev_tools::test_support::{
        InputCache, TestCase, TestSuite, TypeMismatch, compare_results, compare_results_unordered,
        verify_output_types, verify_output_types_unordered,
    };
    use octofhir_fhir_model::FhirVersion;
    use octofhir_fhirpath::FhirPathValue;
    use octofhir_fhirpath::ModelProvider;
    use octofhir_fhirpath::core::node::FhirNode;
    use octofhir_fhirpath::core::trace::create_cli_provider;
    use octofhir_fhirpath::{Collection, FhirPathEngine};
    use octofhir_fhirschema::create_validation_provider_from_embedded;
    use serde_json::{Value, json};
    use std::collections::HashMap;
    use std::fs;
    use std::io::Write as _;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    /// Result of running a single test
    #[derive(Debug, Clone, PartialEq)]
    pub enum TestResult {
        /// Test passed
        Passed,
        /// Test failed with actual vs expected values
        Failed { expected: Value, actual: Value },
        /// Test errored during execution
        Error { error: String },
        /// Test was skipped
        Skipped { reason: String },
    }

    /// Store the cause with this observation so a new error on a known
    /// mismatch cannot inherit that mismatch's classification.
    #[derive(Debug, Clone)]
    pub struct Difference {
        pub suite: String,
        pub name: String,
        pub cause: Option<&'static FailureClassification>,
    }

    impl Difference {
        pub fn new(suite: &str, name: &str, result: &TestResult) -> Option<Self> {
            let cause = match result {
                TestResult::Failed { .. } => classify_failure(suite, name),
                TestResult::Error { error } => classify_input_error(error),
                TestResult::Passed | TestResult::Skipped { .. } => return None,
            };
            Some(Self {
                suite: suite.into(),
                name: name.into(),
                cause,
            })
        }
    }

    /// Statistics for test run results
    #[derive(Debug, Clone, Default)]
    pub struct TestStats {
        pub total: usize,
        pub passed: usize,
        pub failed: usize,
        pub errored: usize,
        pub skipped: usize,
        pub failure_cases: Vec<Difference>,
        pub error_details: Vec<String>, // Store first few error messages for debugging
    }

    impl TestStats {
        /// Calculate pass rate as percentage
        pub fn pass_rate(&self) -> f64 {
            if self.total == 0 {
                0.0
            } else {
                (self.passed as f64 / self.total as f64) * 100.0
            }
        }
    }

    /// Integration test runner that uses the complete FHIRPath stack
    pub struct IntegrationTestRunner {
        engine: FhirPathEngine,
        #[allow(dead_code)]
        registry: Arc<octofhir_fhirpath::FunctionRegistry>,
        model_provider: Arc<dyn ModelProvider + Send + Sync>,
        input_cache: InputCache,
        base_path: PathBuf,
        verbose: bool,
        strict_casts: bool,
        pub max_collection_items: Option<usize>,
        pub max_string_bytes: Option<usize>,
    }

    impl IntegrationTestRunner {
        /// Create a new integration test runner on the embedded model for `fhir_version`
        pub async fn new(fhir_version: FhirVersion) -> Self {
            println!("🔄 Loading FHIR {fhir_version:?} ModelProvider (using schema packages)...");
            let model_provider: std::sync::Arc<dyn octofhir_fhirpath::ModelProvider> = {
                let label = format!("{fhir_version:?}");
                let provider = octofhir_fhirschema::EmbeddedSchemaProvider::new(fhir_version);
                println!("✅ EmbeddedModelProvider ({label}) loaded successfully");
                std::sync::Arc::new(provider)
            };

            let registry = Arc::new(fhirpath_dev_tools::test_function_registry());
            let mut engine = FhirPathEngine::new(registry.clone(), model_provider.clone())
                .await
                .expect("cannot create engine");

            // Add CLI trace provider for trace function support
            let trace_provider = create_cli_provider();
            engine = engine.with_trace_provider(trace_provider);

            if let Ok(validation_provider) =
                create_validation_provider_from_embedded(model_provider.clone()
                    as std::sync::Arc<dyn octofhir_fhir_model::provider::ModelProvider>)
                .await
            {
                engine = engine.with_validation_provider(validation_provider);
            }

            // Use the fixture map and match the HTTP provider to the model version.
            let provider_version = model_provider
                .get_fhir_version()
                .await
                .unwrap_or(octofhir_fhirschema::ModelFhirVersion::R4);
            let tx_path = match provider_version {
                octofhir_fhirschema::ModelFhirVersion::R4 => "r4",
                octofhir_fhirschema::ModelFhirVersion::R4B => "r4b",
                octofhir_fhirschema::ModelFhirVersion::R5 => "r5",
                octofhir_fhirschema::ModelFhirVersion::R6 => "r6",
                _ => "r4",
            };
            let tx_base = format!("https://tx.fhir.org/{tx_path}");
            if let Ok(tx) = fhirpath_dev_tools::test_terminology::TestTerminology::new(tx_base) {
                let tx_arc: std::sync::Arc<
                    dyn octofhir_fhir_model::terminology::TerminologyProvider,
                > = std::sync::Arc::new(tx);
                engine = engine.with_terminology_provider(tx_arc.clone());
            }

            Self {
                engine,
                registry,
                model_provider,
                input_cache: InputCache::default(),
                base_path: PathBuf::from("."),
                verbose: false,
                strict_casts: false,
                max_collection_items: None,
                max_string_bytes: None,
            }
        }

        pub fn with_strict_casts(mut self, strict: bool) -> Self {
            self.strict_casts = strict;
            self
        }

        /// Set the base path for resolving test and input files
        pub fn with_base_path<P: AsRef<Path>>(mut self, path: P) -> Self {
            self.base_path = path.as_ref().to_path_buf();
            self
        }

        /// Enable verbose output
        pub fn with_verbose(mut self, verbose: bool) -> Self {
            self.verbose = verbose;
            self
        }

        /// Load a test suite from a JSON file
        pub fn load_test_suite<P: AsRef<Path>>(
            &self,
            path: P,
        ) -> Result<TestSuite, Box<dyn std::error::Error>> {
            let full_path = path.as_ref().to_path_buf();

            let content = fs::read_to_string(&full_path).map_err(|e| {
                format!(
                    "Failed to read test suite file {}: {}",
                    full_path.display(),
                    e
                )
            })?;

            let suite: TestSuite = serde_json::from_str(&content)
                .map_err(|e| format!("Failed to parse test suite JSON: {e}"))?;

            Ok(suite)
        }

        /// Compare actual result with expected result
        /// Simplified comparison with proper handling of FHIRPath collection semantics
        #[allow(dead_code)]
        fn compare_results(&self, actual: &FhirPathValue, expected: &Value) -> bool {
            // Convert actual to JSON for uniform comparison
            let actual_normalized = match serde_json::to_value(actual) {
                Ok(json) => json,
                Err(_) => return false,
            };

            // Direct comparison first - handles most cases
            if expected == &actual_normalized {
                return true;
            }

            // FHIRPath collection handling: expected single value should match [single_value]
            match (expected, &actual_normalized) {
                // Test expects single value, actual is collection with one item
                (expected_single, actual_json) if actual_json.is_array() => {
                    if let Some(actual_arr) = actual_json.as_array() {
                        if actual_arr.len() == 1 {
                            expected_single == &actual_arr[0]
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                }
                // Test expects array, actual is single value (shouldn't happen with new spec compliance but handle it)
                (expected, actual_single) if expected.is_array() => {
                    if let Some(expected_arr) = expected.as_array() {
                        if expected_arr.len() == 1 {
                            &expected_arr[0] == actual_single
                        } else {
                            expected == actual_single
                        }
                    } else {
                        false
                    }
                }
                // Both empty
                (expected, actual_json) if expected.is_array() && actual_json.is_null() => {
                    if let Some(expected_arr) = expected.as_array() {
                        expected_arr.is_empty()
                    } else {
                        false
                    }
                }
                (expected, actual_json) if expected.is_null() && actual_json.is_array() => {
                    if let Some(actual_arr) = actual_json.as_array() {
                        actual_arr.is_empty()
                    } else {
                        false
                    }
                }
                // Default: no match
                _ => false,
            }
        }

        /// Static type for semantic checks: the test's declared `contextType` (first of a
        /// `|` union), else the input resource's type.
        async fn static_context_type(
            &self,
            test: &TestCase,
            input_data: &FhirNode,
        ) -> Option<octofhir_fhir_model::TypeInfo> {
            let type_name = match test.context_type.as_deref() {
                Some(declared) => declared.split('|').next()?.trim().to_string(),
                None => input_data.get("resourceType")?.as_str()?.to_string(),
            };
            self.model_provider
                .get_type(&type_name)
                .await
                .ok()
                .flatten()
        }

        /// Run a single test case using the integrated stack
        pub async fn run_test(&mut self, test: &TestCase) -> TestResult {
            // Skip disabled tests
            if test.disabled.unwrap_or(false) {
                return TestResult::Skipped {
                    reason: "disabled".into(),
                };
            }
            // Run supported document functions and report any other custom groups as skipped.
            if test.mode.as_deref() == Some("custom")
                && !test.testing.as_deref().is_some_and(|name| {
                    octofhir_fhirpath::evaluator::functions::document::DOCUMENT_FUNCTIONS
                        .contains(&name)
                })
            {
                return TestResult::Skipped {
                    reason: "mode=custom (non-standard extension functions)".into(),
                };
            }
            if self.verbose {
                println!("Running test: {}", test.name);
                println!("Expression: {}", test.expression);
            }

            // Load input data - use same logic as test-runner.rs
            let input_data = if let Some(ref filename) = test.inputfile {
                match self
                    .input_cache
                    .load(&self.base_path, filename, self.verbose)
                {
                    Ok(json_data) => json_data,
                    Err(e) => {
                        return TestResult::Error {
                            error: format!("Failed to load input from {filename}: {e}"),
                        };
                    }
                }
            } else if let Some(ref input_val) = test.input {
                FhirNode::from_json(input_val)
            } else {
                FhirNode::Null
            };

            // Check if this is an analyzer category test - run analyzer-only execution
            if test.category.as_ref().is_some_and(|c| c == "analyzer") {
                // For analyzer tests, only run semantic analysis
                let context_type = self.static_context_type(test, &input_data).await;

                let semantic_result = octofhir_fhirpath::parser::parse_with_semantic_analysis(
                    &test.expression,
                    self.model_provider.clone(),
                    context_type,
                )
                .await;

                if test.expect_error.unwrap_or(false) {
                    if let Some(ref invalid_kind) = test.invalid_kind
                        && (invalid_kind == "semantic" || invalid_kind == "syntax")
                    {
                        // Expect semantic/syntax error
                        if !semantic_result.analysis.success {
                            // Found error as expected
                            for diagnostic in &semantic_result.analysis.diagnostics {
                                if matches!(
                                    diagnostic.severity,
                                    octofhir_fhirpath::diagnostics::DiagnosticSeverity::Error
                                ) {
                                    return TestResult::Passed;
                                }
                            }
                        }
                        // No error found when expected
                        return TestResult::Failed {
                            expected: serde_json::Value::String(format!(
                                "{invalid_kind} error expected"
                            )),
                            actual: serde_json::Value::String("No error detected".to_string()),
                        };
                    }
                } else {
                    // Expect successful analysis - but continue with full evaluation if semantic analysis passes
                    if !semantic_result.analysis.success {
                        // Check if this is a type resolution issue that might work with full evaluation
                        let has_type_resolution_error = semantic_result
                            .analysis
                            .diagnostics
                            .iter()
                            .any(|d| d.message.contains("not found on Any"));

                        // If test has expected results and the error is just type resolution, fall through to evaluation
                        if has_type_resolution_error
                            && (test.expected != serde_json::Value::Null
                                || !test.output_types.is_empty())
                        {
                            // Fall through to evaluation
                        } else {
                            let errors: Vec<String> = semantic_result
                                .analysis
                                .diagnostics
                                .iter()
                                .filter(|d| {
                                    matches!(
                                        d.severity,
                                        octofhir_fhirpath::diagnostics::DiagnosticSeverity::Error
                                    )
                                })
                                .map(|d| d.message.clone())
                                .collect();
                            return TestResult::Failed {
                                expected: serde_json::Value::String("No errors".to_string()),
                                actual: serde_json::Value::String(format!(
                                    "Errors: {}",
                                    errors.join("; ")
                                )),
                            };
                        }
                    }
                    // Semantic analysis passed OR we're falling through due to type resolution issues - continue to evaluation
                }
            }

            // For non-analyzer tests, check for semantic errors first if test expects an error
            if test.expect_error.unwrap_or(false)
                && let Some(ref invalid_kind) = test.invalid_kind
                && invalid_kind == "semantic"
            {
                // A declared `contextType` union also drives the type-guard checks.
                let semantic_result = match test.context_type.as_deref() {
                    Some(declared) => {
                        let types: Vec<String> =
                            declared.split('|').map(|t| t.trim().to_string()).collect();
                        octofhir_fhirpath::parser::parse_with_type_guard_analysis(
                            &test.expression,
                            self.model_provider.clone(),
                            &types,
                        )
                        .await
                    }
                    None => {
                        let context_type = self.static_context_type(test, &input_data).await;
                        octofhir_fhirpath::parser::parse_with_semantic_analysis(
                            &test.expression,
                            self.model_provider.clone(),
                            context_type,
                        )
                        .await
                    }
                };

                if !semantic_result.analysis.success {
                    // Found semantic error as expected
                    for diagnostic in &semantic_result.analysis.diagnostics {
                        if matches!(
                            diagnostic.severity,
                            octofhir_fhirpath::diagnostics::DiagnosticSeverity::Error
                        ) {
                            return TestResult::Passed;
                        }
                    }
                }
                // If we get here, no semantic error was found
                return TestResult::Failed {
                    expected: serde_json::Value::String("Semantic error expected".to_string()),
                    actual: serde_json::Value::String("No semantic error detected".to_string()),
                };
            }

            let input_value = FhirPathValue::resource_from_node(input_data);
            let input_collection = octofhir_fhirpath::Collection::single(input_value);
            let context = octofhir_fhirpath::EvaluationContext::new(
                input_collection,
                self.model_provider.clone(),
                self.engine.get_terminology_provider(),
                self.engine.get_validation_provider(),
                self.engine.get_trace_provider(),
            );

            context.set_max_collection_items(self.max_collection_items);
            context.set_max_string_bytes(self.max_string_bytes);
            if self.strict_casts {
                context.enable_strict_type_casts();
            }

            // Use single root evaluation method (parse + evaluate in one call) - same as test-runner
            let timeout_ms: u64 = std::env::var("FHIRPATH_TEST_TIMEOUT_MS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(10_000);

            // A test `context` selects the focus; %resource stays the input resource.
            let context = match &test.context {
                Some(context_expr) => match self.engine.evaluate(context_expr, &context).await {
                    Ok(focus) => {
                        let single = (focus.value.len() == 1).then(|| focus.value[0].clone());
                        let child = context.create_child_context(focus.value);
                        if let Some(item) = single {
                            child.set_this(item);
                        }
                        child
                    }
                    Err(e) => {
                        return TestResult::Error {
                            error: format!("Evaluating context '{context_expr}' failed: {e}"),
                        };
                    }
                },
                None => context,
            };

            let eval_fut = self.engine.evaluate(&test.expression, &context);
            let result =
                match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), eval_fut)
                    .await
                {
                    Err(_) => {
                        return TestResult::Error {
                            error: format!("Evaluation timed out after {timeout_ms}ms"),
                        };
                    }
                    Ok(inner) => match inner {
                        Ok(eval_result) => eval_result.value, // Extract FhirPathValue from EvaluationResult
                        Err(e) => {
                            // Diagnostic limits cannot satisfy an expected execution error.
                            use octofhir_fhirpath::core::error_code::{FP0064, FP0065};
                            if matches!(*e.error_code(), FP0064 | FP0065) {
                                return TestResult::Error {
                                    error: format!("{}: {e}", e.error_code().code_str()),
                                };
                            }
                            return if test.expect_error.unwrap_or(false) {
                                TestResult::Passed
                            } else {
                                TestResult::Error {
                                    error: format!("Evaluation error: {e}"),
                                }
                            };
                        }
                    },
                };

            // Handle predicate tests - convert result to boolean using FHIRPath exists() logic
            let result = if test.predicate.unwrap_or(false) {
                let exists = !result.is_empty();
                Collection::single(FhirPathValue::Boolean(
                    exists,
                    octofhir_fhir_model::type_constants::BOOLEAN_TYPE.clone(),
                    None,
                ))
            } else {
                result
            };

            // Check if test expects an error but we got a result
            if test.expect_error.unwrap_or(false) {
                return TestResult::Failed {
                    expected: serde_json::Value::String("Error expected".to_string()),
                    actual: serde_json::to_value(&result).unwrap_or_default(),
                };
            }

            let unordered = test.ordered == Some(false);
            let types_check = if unordered {
                verify_output_types_unordered(&test.output_types, &result)
            } else {
                verify_output_types(&test.output_types, &result)
            };
            if !test.output_types.is_empty()
                && let Err(TypeMismatch { expected, actual }) = types_check
            {
                return TestResult::Failed {
                    expected: json!({"values": test.expected.clone(), "types": expected}),
                    actual: json!({
                        "values": serde_json::to_value(&result).unwrap_or_default(),
                        "types": actual,
                    }),
                };
            }

            if self.verbose {
                println!("Result: {result:?}");
                println!(
                    "Expected: {}",
                    serde_json::to_string(&test.expected).unwrap_or_default()
                );
            }

            // Compare results using the entire collection (matches test-runner behavior)
            let matches = if unordered {
                compare_results_unordered(&test.expected, &result)
            } else {
                compare_results(&test.expected, &result)
            };
            if matches {
                TestResult::Passed
            } else {
                // Convert actual result to JSON for display
                let actual_json = serde_json::to_value(&result).unwrap_or_default();

                TestResult::Failed {
                    expected: test.expected.clone(),
                    actual: actual_json,
                }
            }
        }

        /// Run all tests in a test suite
        pub async fn run_test_suite(&mut self, suite: &TestSuite) -> HashMap<String, TestResult> {
            let mut results = HashMap::new();

            // Optional hard timeout per test case to catch hangs outside evaluation
            let case_timeout_ms: u64 = std::env::var("FHIRPATH_TEST_CASE_TIMEOUT_MS")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(15_000);

            if self.verbose {
                println!("Running test suite: {}", suite.name);
                if let Some(desc) = &suite.description {
                    println!("Description: {desc}");
                }
                println!("Total tests: {}", suite.tests.len());
                println!();
            }

            // A Tokio timeout cannot preempt synchronous work. Keep the resource
            // stress suite in its own process with external time and heap limits.
            let skip = if suite.name == "hacker" {
                Some("isolated stress suite (just test-official-stress)")
            } else if suite.mode.as_deref() == Some("custom") && suite.name != "documentFunctions" {
                Some("group mode=custom (non-standard extension functions)")
            } else {
                None
            };
            if let Some(reason) = skip {
                for test in &suite.tests {
                    results.insert(
                        test.name.clone(),
                        TestResult::Skipped {
                            reason: reason.into(),
                        },
                    );
                }
                return results;
            }

            for test in &suite.tests {
                // Wrap the entire test in an outer timeout so file I/O or other steps cannot hang
                let result = match tokio::time::timeout(
                    std::time::Duration::from_millis(case_timeout_ms),
                    self.run_test(test),
                )
                .await
                {
                    Ok(r) => r,
                    Err(_) => TestResult::Error {
                        error: format!(
                            "Test '{}' timed out after {}ms (outer)",
                            test.name, case_timeout_ms
                        ),
                    },
                };
                results.insert(test.name.clone(), result);
            }

            results
        }

        /// Calculate statistics from test results
        #[allow(dead_code)]
        pub fn calculate_stats(&self, results: &HashMap<String, TestResult>) -> TestStats {
            let mut stats = TestStats {
                total: results.len(),
                ..Default::default()
            };

            for result in results.values() {
                match result {
                    TestResult::Passed => stats.passed += 1,
                    TestResult::Failed { .. } => stats.failed += 1,
                    TestResult::Error { .. } => stats.errored += 1,
                    TestResult::Skipped { .. } => stats.skipped += 1,
                }
            }

            stats
        }

        /// Run tests silently and only report failures/errors for coverage analysis
        pub async fn run_and_report_quiet<P: AsRef<Path>>(
            &mut self,
            path: P,
        ) -> Result<(TestStats, Option<String>, Option<String>), Box<dyn std::error::Error>>
        {
            let suite = self.load_test_suite(&path)?;
            let results = self.run_test_suite(&suite).await;

            // Compile statistics
            let mut stats = TestStats {
                total: suite.tests.len(),
                ..Default::default()
            };
            // FHIRPATH_FAILURES=<file> appends one JSON line per failing or erroring test.
            let mut failures_out = std::env::var_os("FHIRPATH_FAILURES").and_then(|p| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(p)
                    .ok()
            });
            for test in &suite.tests {
                let result = &results[&test.name];
                let difference = Difference::new(&suite.name, &test.name, result);
                if let Some(out) = failures_out.as_mut() {
                    let detail = match result {
                        TestResult::Failed { expected, actual } => {
                            Some(json!({"expected": expected, "actual": actual}))
                        }
                        TestResult::Error { error } => Some(json!({"error": error})),
                        _ => None,
                    };
                    if let Some(detail) = detail {
                        let line = json!({
                            "suite": suite.name,
                            "name": test.name,
                            "expression": test.expression,
                            "detail": detail,
                            "classification": difference.as_ref().and_then(|d|d.cause),
                        });
                        let _ = writeln!(out, "{line}");
                    }
                }
                if let Some(difference) = difference {
                    stats.failure_cases.push(difference);
                }
                match result {
                    TestResult::Passed => stats.passed += 1,
                    TestResult::Failed { .. } => stats.failed += 1,
                    TestResult::Error { error } => {
                        stats.errored += 1;
                        // Capture first 3 error details for debugging
                        if stats.error_details.len() < 3 {
                            stats
                                .error_details
                                .push(format!("{}: {}", test.name, error));
                        }
                    }
                    TestResult::Skipped { .. } => stats.skipped += 1,
                }
            }

            // Extract category from test suite for grouping; official suites group by version
            let category = suite
                .category
                .clone()
                .or_else(|| suite.fhir_version.as_ref().map(|v| format!("official-{v}")));

            Ok((stats, category, suite.source))
        }
    }
}

use integration_test_runner::{IntegrationTestRunner, TestStats};

#[tokio::main]
async fn main() -> Result<()> {
    let matches = Command::new("test-coverage")
        .version("0.1.0")
        .about("Generate test coverage reports for FHIRPath implementation")
        .arg(
            Arg::new("specs-dir")
                .long("specs-dir")
                .value_name("DIR")
                .help("Path to FHIRPath test specifications [default: test-cases, or test-cases/official/<VERSION> with --official]"),
        )
        .arg(
            Arg::new("output")
                .short('o')
                .long("output")
                .value_name("FILE")
                .help("Output file for coverage report [default: TEST_COVERAGE.md, or TEST_COVERAGE_OFFICIAL_<VERSION>.md with --official]"),
        )
        .arg(
            Arg::new("official")
                .long("official")
                .value_name("VERSION")
                .value_parser(["r5", "r6"])
                .help("Run the official fhir-test-cases suite for this FHIR version (report only, no compliance gate)"),
        )
        .arg(
            Arg::new("stress-case")
                .long("stress-case")
                .requires("official")
                .value_name("NAME")
                .hide(true),
        )
        .arg(
            Arg::new("max-items")
                .long("max-items")
                .requires("stress-case")
                .value_parser(clap::value_parser!(usize))
                .hide(true),
        )
        .arg(
            Arg::new("max-string-bytes")
                .long("max-string-bytes")
                .requires("stress-case")
                .value_parser(clap::value_parser!(usize))
                .hide(true),
        )
        .arg(
            Arg::new("require-classifications")
                .long("require-classifications")
                .action(clap::ArgAction::SetTrue)
                .help("Fail if an observed difference has no checked-in cause"),
        )
        .arg(
            Arg::new("min-tests")
                .long("min-tests")
                .value_parser(clap::value_parser!(usize))
                .default_value("1")
                .help("Minimum number of tests required; every test must pass"),
        )
        .get_matches();

    let official = matches.get_one::<String>("official").cloned();
    let specs_dir = PathBuf::from(match (matches.get_one::<String>("specs-dir"), &official) {
        (Some(dir), _) => dir.clone(),
        (None, Some(version)) => format!("test-cases/official/{version}"),
        (None, None) => "test-cases".to_string(),
    });
    let output_file = PathBuf::from(match (matches.get_one::<String>("output"), &official) {
        (Some(file), _) => file.clone(),
        (None, Some(version)) => format!("TEST_COVERAGE_OFFICIAL_{}.md", version.to_uppercase()),
        (None, None) => "TEST_COVERAGE.md".to_string(),
    });
    let minimum_tests = *matches.get_one::<usize>("min-tests").unwrap();
    let fhir_version = match official.as_deref() {
        Some("r6") => octofhir_fhir_model::FhirVersion::R6,
        _ => octofhir_fhir_model::FhirVersion::R5,
    };

    println!("🧪 Generating FHIRPath Test Coverage Report");
    println!("============================================");

    if !specs_dir.exists() {
        anyhow::bail!("Specs directory not found: {}", specs_dir.display());
    }

    // The official suites only run when asked for, so the default gate stays the curated set.
    let test_files = get_all_test_files(&specs_dir, official.is_none());
    if test_files.is_empty() {
        anyhow::bail!("No test files found in specs directory");
    }

    println!("📁 Found {} test files", test_files.len());
    println!("🏃 Running tests...\n");

    let mut runner = IntegrationTestRunner::new(fhir_version)
        .await
        .with_base_path(&specs_dir)
        .with_strict_casts(official.is_some())
        .with_verbose(false);

    if let Some(name) = matches.get_one::<String>("stress-case") {
        #[cfg(not(feature = "stress-worker"))]
        anyhow::bail!("Isolated case {name} requires the stress-worker feature");
        #[cfg(feature = "stress-worker")]
        {
            use integration_test_runner::TestResult;
            runner.max_collection_items = matches.get_one::<usize>("max-items").copied();
            runner.max_string_bytes = matches.get_one::<usize>("max-string-bytes").copied();
            let suite = runner
                .load_test_suite(specs_dir.join("hacker.json"))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let case = suite
                .tests
                .iter()
                .find(|t| &t.name == name)
                .ok_or_else(|| anyhow::anyhow!("Unknown stress case {name}"))?;
            std::process::exit(match runner.run_test(case).await {
                TestResult::Passed => 0,
                TestResult::Failed { .. } => 10,
                TestResult::Error { error } => {
                    eprintln!("{error}");
                    11
                }
                TestResult::Skipped { .. } => 12,
            });
        }
    }

    let mut test_results = Vec::new();
    let mut sources = std::collections::BTreeSet::new();
    let mut processed = 0;
    // Optional per-suite timeout (milliseconds) to avoid hangs
    let suite_timeout_ms: u64 = std::env::var("FHIRPATH_TEST_SUITE_TIMEOUT_MS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(120_000);

    for test_file in &test_files {
        if let Some(filename) = test_file.file_stem().and_then(|s| s.to_str()) {
            processed += 1;
            // Print suite filename before execution to help identify hangs
            println!(
                "▶ ({:2}/{:2}) Starting suite: {}",
                processed,
                test_files.len(),
                test_file.display()
            );
            // Ensure the line is flushed even if subsequent work blocks
            let _ = std::io::Write::flush(&mut std::io::stdout());

            match tokio::time::timeout(
                std::time::Duration::from_millis(suite_timeout_ms),
                runner.run_and_report_quiet(test_file),
            )
            .await
            {
                Ok(Ok((stats, category, source))) => {
                    if official.is_some() {
                        sources.extend(source);
                    }
                    // Show ERROR status if there are evaluation errors, otherwise show pass/fail info
                    if stats.errored > 0 {
                        println!(
                            " ⚠️ ERROR {}/{} ({} evaluation errors, {} failed)",
                            stats.passed, stats.total, stats.errored, stats.failed
                        );
                        // Show detailed error messages for debugging
                        if !stats.error_details.is_empty() {
                            for (i, error_detail) in stats.error_details.iter().enumerate() {
                                println!("     {}. {}", i + 1, error_detail);
                            }
                            if stats.error_details.len() < stats.errored {
                                println!(
                                    "     ... and {} more evaluation errors",
                                    stats.errored - stats.error_details.len()
                                );
                            }
                        }
                    } else {
                        let emoji = if stats.pass_rate() == 100.0 {
                            "✅"
                        } else if stats.pass_rate() >= 70.0 {
                            "🟡"
                        } else if stats.pass_rate() >= 30.0 {
                            "🟠"
                        } else {
                            "🔴"
                        };

                        println!(
                            " {} {}/{} ({:.1}%)",
                            emoji,
                            stats.passed,
                            stats.total,
                            stats.pass_rate()
                        );
                    }

                    test_results.push((filename.to_string(), stats, category));
                }
                Ok(Err(e)) => {
                    println!(" ❌ Error: {e}");
                    test_results.push((
                        filename.to_string(),
                        TestStats {
                            total: 1,
                            passed: 0,
                            failed: 0,
                            errored: 1,
                            skipped: 0,
                            error_details: vec![format!("File load error: {}", e)],
                            failure_cases: Vec::new(),
                        },
                        None,
                    ));
                }
                Err(_) => {
                    // Suite-level timeout
                    println!(" ⏳ TIMEOUT after {suite_timeout_ms}ms");
                    // Try to load to count total tests for reporting
                    let total = runner
                        .load_test_suite(test_file)
                        .map(|s| s.tests.len())
                        .unwrap_or(1)
                        .max(1);
                    test_results.push((
                        filename.to_string(),
                        TestStats {
                            total,
                            passed: 0,
                            failed: 0,
                            errored: total,
                            skipped: 0,
                            error_details: vec![format!(
                                "Suite '{}' timed out after {}ms",
                                filename, suite_timeout_ms
                            )],
                            failure_cases: Vec::new(),
                        },
                        None,
                    ));
                }
            }
        }
    }

    println!("\n📊 Generating coverage report...");

    // Generate comprehensive report
    let command = match &official {
        Some(version) => format!(
            "just test-official-{version}` or `cargo run --package fhirpath-dev-tools --bin test-coverage -- --official {version}"
        ),
        None => "just test-coverage` or `cargo run --package fhirpath-dev-tools --bin test-coverage -- --min-tests 1291".to_string(),
    };
    let report = generate_coverage_report(&test_results, &command, &sources);
    fs::write(&output_file, report)?;

    let total_tests: usize = test_results.iter().map(|(_, r, _)| r.total).sum();
    let total_passed: usize = test_results.iter().map(|(_, r, _)| r.passed).sum();
    let overall_pass_rate = if total_tests > 0 {
        (total_passed as f64 / total_tests as f64) * 100.0
    } else {
        0.0
    };

    println!("✅ Coverage report saved to: {}", output_file.display());
    println!("\n📈 Summary:");
    println!("   Test Suites: {}", test_results.len());
    println!("   Total Tests: {total_tests}");
    println!("   Pass Rate: {overall_pass_rate:.1}%");

    if matches.get_flag("require-classifications") {
        ensure_classifications(&test_results)?;
    }
    if official.is_some() {
        let skipped: usize = test_results.iter().map(|(_, r, _)| r.skipped).sum();
        let executed = total_tests - skipped;
        println!("   Skipped: {skipped}");
        if executed > 0 {
            println!(
                "   Pass Rate (executed only): {:.1}% ({total_passed}/{executed})",
                total_passed as f64 / executed as f64 * 100.0
            );
        }
        println!("   (official suites are report-only: no compliance gate)");
        return Ok(());
    }
    ensure_compliance(&test_results, minimum_tests)
}

/// Classifications explain failures without turning them into passing cases.
fn ensure_classifications(results: &[(String, TestStats, Option<String>)]) -> Result<()> {
    for (file, stats, _) in results {
        anyhow::ensure!(
            stats.failure_cases.len() == stats.failed + stats.errored,
            "Unclassified suite failure: {file}"
        );
        for difference in &stats.failure_cases {
            anyhow::ensure!(
                difference.cause.is_some(),
                "Unclassified difference: {}/{}",
                difference.suite,
                difference.name
            );
        }
    }
    Ok(())
}

/// Use exact counts, not rounded percentages, and reject missing/failed suites.
fn ensure_compliance(
    results: &[(String, TestStats, Option<String>)],
    minimum_tests: usize,
) -> Result<()> {
    let total: usize = results.iter().map(|(_, stats, _)| stats.total).sum();
    anyhow::ensure!(
        total > 0 && total >= minimum_tests,
        "Compliance gate failed: ran {total} tests, need at least {}",
        minimum_tests.max(1)
    );
    for (suite, stats, _) in results {
        anyhow::ensure!(
            stats.total > 0
                && stats.passed == stats.total
                && stats.failed == 0
                && stats.errored == 0
                && stats.skipped == 0
                && stats.error_details.is_empty(),
            "Compliance gate failed: suite '{suite}' passed {}/{}, failed {}, errors {}, skipped {}",
            stats.passed,
            stats.total,
            stats.failed,
            stats.errored,
            stats.skipped
        );
    }
    Ok(())
}

fn get_all_test_files(specs_path: &Path, skip_official: bool) -> Vec<PathBuf> {
    fn collect(dir: &std::path::Path, out: &mut Vec<PathBuf>, skip_official: bool) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    // Skip input data directories — they contain JSON resources, not test suites
                    if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                        n.eq_ignore_ascii_case("input")
                            || n.eq_ignore_ascii_case("inputs")
                            || (skip_official && n == "official")
                    }) {
                        continue;
                    }
                    collect(&path, out, skip_official);
                } else if path.extension().is_some_and(|ext| ext == "json") {
                    // Skip metadata.json - it's not a test suite
                    if path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| matches!(n, "metadata.json" | "failure-causes.json"))
                    {
                        continue;
                    }
                    out.push(path);
                }
            }
        }
    }

    let mut test_files = Vec::new();
    collect(specs_path, &mut test_files, skip_official);
    test_files.sort();
    test_files
}

fn generate_coverage_report(
    test_results: &[(String, TestStats, Option<String>)],
    command: &str,
    sources: &std::collections::BTreeSet<String>,
) -> String {
    let now: DateTime<Utc> = Utc::now();
    let timestamp = now.format("%Y-%m-%d").to_string();

    let total_suites = test_results.len();
    let total_tests: usize = test_results.iter().map(|(_, r, _)| r.total).sum();
    let total_passed: usize = test_results.iter().map(|(_, r, _)| r.passed).sum();
    let total_failed: usize = test_results.iter().map(|(_, r, _)| r.failed).sum();
    let total_errors: usize = test_results.iter().map(|(_, r, _)| r.errored).sum();
    let total_skipped: usize = test_results.iter().map(|(_, r, _)| r.skipped).sum();

    let overall_pass_rate = if total_tests > 0 {
        (total_passed as f64 / total_tests as f64) * 100.0
    } else {
        0.0
    };

    let mut report = format!(
        r#"# FHIRPath Test Coverage Report

Generated on: {}
Implementation: fhirpath-rs (octofhir-fhirpath)

## Executive Summary

{}

Translation against the [HL7 R5 AddressUse ConceptMap](https://hl7.org/fhir/R5/cm-address-use-v2.json.html) uses its published local fixture. Unfiltered AdministrativeGender expansion and code membership use the published R5 ValueSet and CodeSystem. Other terminology calls use the configured HTTP provider.

### Overall Statistics

| Metric | Count | Percentage |
|--------|-------|------------|
| **Total Test Suites** | {} | 100% |
| **Total Individual Tests** | {} | 100% |
| **Passing Tests** | {} | {:.1}% |
| **Failing Tests** | {} | {:.1}% |
| **Error Tests** | {} | {:.1}% |
| **Skipped Tests** | {} | {:.1}% |

## Test Results by Suite

"#,
        timestamp,
        if sources.is_empty() {
            "This report covers the curated CI suite.".to_owned()
        } else {
            sources
                .iter()
                .map(|s| format!("Source `{s}`"))
                .collect::<Vec<_>>()
                .join("\n\n")
        },
        total_suites,
        total_tests,
        total_passed,
        overall_pass_rate,
        total_failed,
        if total_tests > 0 {
            (total_failed as f64 / total_tests as f64) * 100.0
        } else {
            0.0
        },
        total_errors,
        if total_tests > 0 {
            (total_errors as f64 / total_tests as f64) * 100.0
        } else {
            0.0
        },
        total_skipped,
        if total_tests > 0 {
            (total_skipped as f64 / total_tests as f64) * 100.0
        } else {
            0.0
        }
    );

    if total_skipped > 0 && total_tests > total_skipped {
        let executed = total_tests - total_skipped;
        report.push_str(&format!(
            "Of {executed} executed tests, {total_passed} passed ({:.1}%). The full-suite rate above includes skipped tests in the denominator. See the [isolated stress results](test-cases/official/STRESS.md) for the separately run `hacker` group.\n\n",
            100.0 * total_passed as f64 / executed as f64
        ));
    }

    // Group by categories
    let mut category_groups = std::collections::BTreeMap::new();
    for (name, stats, category) in test_results {
        let cat = category.as_deref().unwrap_or("uncategorized");
        category_groups
            .entry(cat)
            .or_insert_with(Vec::new)
            .push((name, stats));
    }

    // Sort by pass rate within each category
    for group in category_groups.values_mut() {
        group.sort_by(|a, b| b.1.pass_rate().partial_cmp(&a.1.pass_rate()).unwrap());
    }

    // Generate category-based report
    for (category, results) in &category_groups {
        let cat_total: usize = results.iter().map(|(_, s)| s.total).sum();
        let cat_passed: usize = results.iter().map(|(_, s)| s.passed).sum();
        let cat_pass_rate = if cat_total > 0 {
            (cat_passed as f64 / cat_total as f64) * 100.0
        } else {
            0.0
        };

        let emoji = if cat_pass_rate == 100.0 {
            "✅"
        } else if cat_pass_rate >= 70.0 {
            "🟡"
        } else if cat_pass_rate >= 30.0 {
            "🟠"
        } else {
            "🔴"
        };

        report.push_str(&format!(
            "### {} {} ({:.1}% - {}/{} tests)\n\n",
            emoji,
            category.to_uppercase(),
            cat_pass_rate,
            cat_passed,
            cat_total
        ));

        if results.is_empty() {
            report.push_str("No test suites in this category.\n\n");
        } else {
            for (name, stats) in results {
                let status = if stats.skipped > 0 {
                    format!("({} skipped, {} errors)", stats.skipped, stats.errored)
                } else if stats.errored > 0 {
                    format!("(⚠️ {} errors)", stats.errored)
                } else if stats.passed == 0 {
                    "(Not implemented)".to_string()
                } else if stats.pass_rate() == 100.0 {
                    "(Complete)".to_string()
                } else {
                    "(Partial)".to_string()
                };

                report.push_str(&format!(
                    "- **{}.json** - {:.1}% ({}/{} tests) {}\n",
                    name,
                    stats.pass_rate(),
                    stats.passed,
                    stats.total,
                    status
                ));
            }
            report.push('\n');
        }
    }

    // Legacy grouping by pass rate (for compatibility)
    report.push_str("## Results by Pass Rate\n\n");

    // Sort by pass rate
    let mut sorted_results = test_results.to_vec();
    sorted_results.sort_by(|a, b| b.1.pass_rate().partial_cmp(&a.1.pass_rate()).unwrap());

    // Fully passing tests
    report.push_str("### ✅ Fully Passing (100%)\n\n");
    let fully_passing: Vec<_> = sorted_results
        .iter()
        .filter(|(_, s, _)| s.pass_rate() == 100.0)
        .collect();
    if fully_passing.is_empty() {
        report.push_str("None currently.\n\n");
    } else {
        for (name, stats, category) in &fully_passing {
            let cat_str = category.as_deref().unwrap_or("uncategorized");
            report.push_str(&format!(
                "- **{}.json** - {}/{} tests ({})\n",
                name, stats.passed, stats.total, cat_str
            ));
        }
        report.push('\n');
    }

    // Well implemented
    report.push_str("### 🟡 Well Implemented (70%+)\n\n");
    let well_implemented: Vec<_> = sorted_results
        .iter()
        .filter(|(_, s, _)| s.pass_rate() >= 70.0 && s.pass_rate() < 100.0)
        .collect();
    if well_implemented.is_empty() {
        report.push_str("None currently.\n\n");
    } else {
        for (name, stats, category) in &well_implemented {
            let cat_str = category.as_deref().unwrap_or("uncategorized");
            report.push_str(&format!(
                "- **{}.json** - {:.1}% ({}/{} tests) ({})\n",
                name,
                stats.pass_rate(),
                stats.passed,
                stats.total,
                cat_str
            ));
        }
        report.push('\n');
    }

    // Partially implemented
    report.push_str("### 🟠 Partially Implemented (30-70%)\n\n");
    let partially_implemented: Vec<_> = sorted_results
        .iter()
        .filter(|(_, s, _)| s.pass_rate() >= 30.0 && s.pass_rate() < 70.0)
        .collect();
    if partially_implemented.is_empty() {
        report.push_str("None currently.\n\n");
    } else {
        for (name, stats, category) in &partially_implemented {
            let cat_str = category.as_deref().unwrap_or("uncategorized");
            report.push_str(&format!(
                "- **{}.json** - {:.1}% ({}/{} tests) ({})\n",
                name,
                stats.pass_rate(),
                stats.passed,
                stats.total,
                cat_str
            ));
        }
        report.push('\n');
    }

    // Major issues
    report.push_str("### 🔴 Major Issues (0-30%)\n\n");
    let major_issues: Vec<_> = sorted_results
        .iter()
        .filter(|(_, s, _)| s.pass_rate() < 30.0)
        .collect();
    if major_issues.is_empty() {
        report.push_str("None currently.\n\n");
    } else {
        for (name, stats, category) in &major_issues {
            let cat_str = category.as_deref().unwrap_or("uncategorized");
            let status = if stats.skipped == stats.total && stats.total > 0 {
                "Skipped"
            } else if stats.passed == 0 {
                "Missing"
            } else {
                "Issues"
            };
            report.push_str(&format!(
                "- **{}.json** - {:.1}% ({}/{} tests) - {} ({})\n",
                name,
                stats.pass_rate(),
                stats.passed,
                stats.total,
                status,
                cat_str
            ));
        }
        report.push('\n');
    }

    let failures: Vec<_> = test_results
        .iter()
        .flat_map(|(_, stats, _)| &stats.failure_cases)
        .collect();
    if !failures.is_empty() {
        report.push_str(
            "## Remaining differences\n\nThe totals above include all mismatches and errors.\n\n",
        );
        let mut causes = std::collections::BTreeMap::new();
        for difference in &failures {
            let key = difference
                .cause
                .map_or("unclassified", |c| c.cause.as_str());
            *causes.entry(key).or_insert(0usize) += 1;
        }
        for (cause, count) in causes {
            report.push_str(&format!("- {cause} — {count}\n"));
        }
        report.push_str("\n| Case | Cause | Explanation | Reference |\n|---|---|---|---|\n");
        for difference in failures {
            let (suite, name) = (&difference.suite, &difference.name);
            match difference.cause {
                Some(cause) => report.push_str(&format!(
                    "| {suite}/{name} | {} | {} | [source]({}) |\n",
                    cause.cause,
                    cause.note.replace('|', "\\|"),
                    cause.reference
                )),
                None => report.push_str(&format!(
                    "| {suite}/{name} | unclassified | Needs investigation | — |\n"
                )),
            }
        }
        report.push('\n');
    }

    report.push_str(&format!(
        r#"## Summary

The engine passed **{:.1}% of the cases in this report**, including any skipped cases in the denominator.

### Key Statistics
- **Test Suites**: {}
- **Total Tests**: {}
- **Pass Rate**: {:.1}%

---

*Report generated on: {}*
*Command: `{}`*
"#,
        overall_pass_rate,
        total_suites,
        total_tests,
        overall_pass_rate,
        now.format("%Y-%m-%d %H:%M:%S"),
        command
    ));

    report
}

#[cfg(test)]
mod compliance_gate_tests {
    use super::*;

    fn suite(stats: TestStats) -> Vec<(String, TestStats, Option<String>)> {
        vec![("fixture".to_string(), stats, None)]
    }

    fn passing(total: usize) -> TestStats {
        TestStats {
            total,
            passed: total,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn diagnostic_limits_and_unexpected_errors_are_never_successes() {
        use super::integration_test_runner::{IntegrationTestRunner, TestResult};
        let mut runner = IntegrationTestRunner::new(octofhir_fhir_model::FhirVersion::R5).await;
        runner.max_collection_items = Some(3);
        let case = serde_json::from_value(serde_json::json!({
            "name": "oversized-projection",
            "expression": "(1|2).select(3|4).count()",
            "expectError": true,
            "expected": []
        }))
        .unwrap();
        assert!(
            matches!(runner.run_test(&case).await, TestResult::Error { error } if error.starts_with("FP0064:"))
        );

        runner.max_string_bytes = Some(4);
        let case = serde_json::from_value(serde_json::json!({
            "name": "oversized-string",
            "expression": "'aa'.replace('a', 'bbb').length()",
            "expectError": true,
            "expected": []
        }))
        .unwrap();
        assert!(
            matches!(runner.run_test(&case).await, TestResult::Error { error } if error.starts_with("FP0065:"))
        );

        let case = serde_json::from_value(serde_json::json!({
            "name": "unexpected-evaluation-error",
            "expression": "1.round(-1)",
            "expected": []
        }))
        .unwrap();
        assert!(matches!(
            runner.run_test(&case).await,
            TestResult::Error { .. }
        ));
    }

    #[test]
    fn classifications_explain_failures_without_hiding_new_ones() {
        use super::integration_test_runner::{Difference, TestResult};
        let mismatch = TestResult::Failed {
            expected: serde_json::Value::Null,
            actual: serde_json::Value::Bool(false),
        };
        let known = |result: &TestResult| {
            Difference::new("testDistinct", "testDistinct29", result).unwrap()
        };
        let mut stats = TestStats {
            total: 1,
            failed: 1,
            failure_cases: vec![known(&mismatch)],
            ..Default::default()
        };
        assert!(ensure_classifications(&suite(stats.clone())).is_ok());
        assert!(ensure_compliance(&suite(stats.clone()), 1).is_err());
        stats.failure_cases[0] =
            Difference::new("testDistinct", "newRegression", &mismatch).unwrap();
        assert!(ensure_classifications(&suite(stats.clone())).is_err());
        stats.failed = 0;
        stats.errored = 1;
        stats.failure_cases[0] = known(&TestResult::Error {
            error: "HTTP 400".into(),
        });
        assert!(ensure_classifications(&suite(stats.clone())).is_err());
        let error = "Failed to load input from a.json: Failed to parse JSON in path/a.json: \
            JSON decimal exceeds supported precision";
        stats.failure_cases[0] = known(&TestResult::Error {
            error: error.into(),
        });
        assert!(ensure_classifications(&suite(stats.clone())).is_ok());
        assert!(ensure_compliance(&suite(stats.clone()), 1).is_err());
        stats.failure_cases.clear();
        assert!(ensure_classifications(&suite(stats)).is_err());
    }

    #[test]
    fn accepts_complete_baseline_and_additional_passing_tests() {
        assert!(ensure_compliance(&suite(passing(1176)), 1176).is_ok());
        assert!(ensure_compliance(&suite(passing(1177)), 1176).is_ok());
    }

    #[test]
    fn rejects_regressions_even_when_percentage_rounds_to_100() {
        let stats = TestStats {
            total: 10000,
            passed: 9999,
            failed: 1,
            ..Default::default()
        };
        assert_eq!(format!("{:.1}", stats.pass_rate()), "100.0");
        assert!(ensure_compliance(&suite(stats), 1176).is_err());
    }

    #[test]
    fn rejects_missing_tests_and_empty_runs() {
        assert!(ensure_compliance(&suite(passing(1175)), 1176).is_err());
        assert!(ensure_compliance(&[], 0).is_err());
        assert!(ensure_compliance(&suite(passing(0)), 0).is_err());
    }

    #[test]
    fn rejects_errors_skips_and_zero_count_suite_errors() {
        for stats in [
            TestStats::default(),
            TestStats {
                errored: 1,
                ..passing(1176)
            },
            TestStats {
                skipped: 1,
                ..passing(1176)
            },
            TestStats {
                failed: 1,
                ..passing(1176)
            },
            TestStats {
                error_details: vec!["Suite timed out".to_string()],
                ..Default::default()
            },
        ] {
            let mut results = suite(passing(1176));
            results.push(("broken".to_string(), stats, None));
            assert!(ensure_compliance(&results, 1176).is_err());
        }
    }
}
