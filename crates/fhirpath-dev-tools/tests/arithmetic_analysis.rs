//! Reject impossible static overloads, while leaving cardinality and unknown
//! choices to the evaluator. Validate both sides in the original context.
use std::sync::Arc;

use octofhir_fhirpath::parser::parse_with_semantic_analysis;
use octofhir_fhirschema::{EmbeddedSchemaProvider, ModelFhirVersion, ModelProvider};

#[tokio::test]
async fn arithmetic_checks_operand_types_through_nested_expressions() {
    for version in [ModelFhirVersion::R5, ModelFhirVersion::R6] {
        let model = Arc::new(EmbeddedSchemaProvider::new(version));
        let root = model.get_type("Patient").await.unwrap();
        let mut failures = Vec::new();
        for expression in [
            "(1 + 'a') is Integer",
            "(1 + 2) + true",
            "'a' - 'b'",
            "('a' * 2).toString()",
            "1 'mg' div 2",
            "1 'mg' mod 2",
            "(1 | 2 | 3) & 'b'",
            "(Patient.name.given.first() + 1) is String",
            "active + 1",
            "name + 1",
            "Patient.birthDate - Patient.birthDate",
            "1 + Patient.active",
            "@2015-01-01 + 1",
        ] {
            let result =
                parse_with_semantic_analysis(expression, model.clone(), root.clone()).await;
            if !result
                .analysis
                .diagnostics
                .iter()
                .any(|d| matches!(d.code.code.as_str(), "FP0009" | "FP0082"))
            {
                failures.push(format!("{expression}: {:?}", result.analysis.diagnostics));
            }
        }
        for expression in [
            "(1 | 2) + 1",
            "1.5 * 2 / 4",
            "(1 + 2) + 3",
            "2.5 'kg' + 2",
            "2 'kg' / 4 'kg'",
            "1 + {}",
            "{} & 'x'",
            "Patient.birthDate + 1 day",
            "(Patient.name.given.first() as FHIR.string) + 'x'",
            "Patient.name.given.first() is System.String",
            "(Patient.name.given.first() + 'x') is String",
            "name.family.first() & name.given.first()",
            "Patient.name.count() + 1",
            "Patient.name.given.first().length() + 1",
            "Patient.name.given.first() & active.toString()",
            "Patient.name.first().family + Patient.name.last().family",
        ] {
            let result =
                parse_with_semantic_analysis(expression, model.clone(), root.clone()).await;
            if !result.analysis.success {
                failures.push(format!("{expression}: {:?}", result.analysis.diagnostics));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

#[tokio::test]
async fn computed_strings_and_booleans_have_system_types() {
    use octofhir_fhirpath::{
        Collection, EvaluationContext, FhirPathEngine, FhirPathValue, create_function_registry,
    };
    for version in [ModelFhirVersion::R5, ModelFhirVersion::R6] {
        let model = Arc::new(EmbeddedSchemaProvider::new(version));
        let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model.clone())
            .await
            .unwrap();
        let context = EvaluationContext::new(
            Collection::single(FhirPathValue::resource(serde_json::json!({
                "resourceType": "Patient", "active": true, "name": [{"family": "Smith"}]
            }))),
            model,
            None,
            None,
            None,
        );
        for expression in [
            "Patient.active.not() is System.Boolean",
            "Patient.name.family.upper() is System.String",
            "Patient.name.family.lower() is System.String",
            "Patient.name.family.replace('S', 'P') is System.String",
            "Patient.name.family.replaceMatches('S', 'P') is System.String",
            "Patient.name.family.first() is FHIR.string",
        ] {
            let result = engine.evaluate(expression, &context).await.unwrap();
            assert_eq!(
                result.value.first().and_then(|v| v.as_boolean()),
                Some(true),
                "{expression}"
            );
        }
    }
}

#[tokio::test]
async fn cli_diagnostics_point_to_the_invalid_arithmetic_expression() {
    use octofhir_fhirpath::analyzer::{AnalysisContext, StaticAnalyzer};

    let model = Arc::new(EmbeddedSchemaProvider::new(ModelFhirVersion::R5));
    let root = model.get_type("Patient").await.unwrap().unwrap();
    let mut analyzer = StaticAnalyzer::new(model);
    let expression = "Patient.active + 1";
    let result = analyzer
        .analyze_expression(expression, AnalysisContext::new(root))
        .await;
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|d| d.error_code == octofhir_fhirpath::core::error_code::FP0009)
        .unwrap_or_else(|| panic!("{:?}", result.diagnostics));
    assert_eq!(diagnostic.span, 0..expression.len());
}

#[tokio::test]
async fn arithmetic_suites_reject_only_semantically_invalid_overloads() {
    use std::path::PathBuf;
    for (version, dir) in [(ModelFhirVersion::R5, "r5"), (ModelFhirVersion::R6, "r6")] {
        let model = Arc::new(EmbeddedSchemaProvider::new(version));
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../test-cases/official")
            .join(dir);
        let mut failures = Vec::new();
        for group in [
            "testResultTypes",
            "testQuantityArithmetic",
            "testMinus",
            "testConcatenate",
        ] {
            let suite: fhirpath_dev_tools::TestSuite =
                serde_json::from_slice(&std::fs::read(base.join(format!("{group}.json"))).unwrap())
                    .unwrap();
            for case in suite.tests {
                let resource: serde_json::Value = serde_json::from_slice(
                    &std::fs::read(base.join("input").join(case.inputfile.unwrap())).unwrap(),
                )
                .unwrap();
                let root = model
                    .get_type(resource["resourceType"].as_str().unwrap())
                    .await
                    .unwrap();
                let result =
                    parse_with_semantic_analysis(&case.expression, model.clone(), root).await;
                let rejected = result
                    .analysis
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d.code.code.as_str(), "FP0009" | "FP0082"));
                if rejected != (case.invalid_kind.as_deref() == Some("semantic")) {
                    failures.push(format!(
                        "{}: {} {:?}",
                        case.name, case.expression, result.analysis.diagnostics
                    ));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
