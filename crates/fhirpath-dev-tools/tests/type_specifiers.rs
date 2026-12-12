//! Qualified and unqualified FHIRPath type specifiers use the same resolution
//! rules for the operator and function forms.
use std::{path::PathBuf, sync::Arc};

use fhirpath_dev_tools::TestSuite;
use octofhir_fhirpath::{
    Collection, EvaluationContext, FhirPathEngine, FhirPathValue, create_function_registry,
};
use octofhir_fhirschema::{EmbeddedSchemaProvider, ModelFhirVersion};
use serde_json::{Value, json};

#[tokio::test]
async fn operators_and_functions_follow_the_model_namespace() {
    for (version, dir) in [(ModelFhirVersion::R5, "r5"), (ModelFhirVersion::R6, "r6")] {
        let model = Arc::new(EmbeddedSchemaProvider::new(version));
        let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model.clone())
            .await
            .unwrap();
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../test-cases/official")
            .join(dir);
        let suite: TestSuite =
            serde_json::from_slice(&std::fs::read(base.join("testTypeNames.json")).unwrap())
                .unwrap();
        let mut failures = Vec::new();
        for case in suite.tests {
            let resource: Value = serde_json::from_slice(
                &std::fs::read(base.join("input").join(case.inputfile.unwrap())).unwrap(),
            )
            .unwrap();
            let context = EvaluationContext::new(
                Collection::single(FhirPathValue::resource(resource)),
                model.clone(),
                None,
                None,
                None,
            );
            context.enable_strict_type_casts();
            let result = engine
                .evaluate(&case.expression, &context)
                .await
                .map(|result| {
                    Value::Array(
                        result
                            .value
                            .iter()
                            .map(FhirPathValue::to_json_value)
                            .collect(),
                    )
                });
            match (&result, case.expect_error.unwrap_or(false)) {
                (Err(_), true) => (),
                (Ok(actual), false) if *actual == case.expected => (),
                _ => failures.push(format!(
                    "{}: {} expected {}, got {result:?}",
                    case.name, case.expression, case.expected
                )),
            }
        }
        assert!(failures.is_empty(), "{dir}: {}", failures.join("\n"));
    }
}

#[tokio::test]
async fn casting_preserves_the_input_and_never_converts_between_primitives() {
    let model = Arc::new(EmbeddedSchemaProvider::new(ModelFhirVersion::R5));
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model.clone())
        .await
        .unwrap();
    let context = EvaluationContext::new(
        Collection::single(FhirPathValue::resource(json!({
            "resourceType": "Bundle", "entry": [{"resource": {
                "resourceType":"Patient", "gender": "female", "name":[{"given":["1"]}]
            }}]
        }))),
        model,
        None,
        None,
        None,
    );
    for expression in [
        "('1' as Integer).empty()",
        "'true'.as(Boolean).empty()",
        "1.as(String).empty()",
        "1.as(Decimal).empty()",
        "1.as(Long).empty()",
        "1L.ofType(Integer).empty()",
        "1.toDecimal() is Decimal",
        "'1'.toInteger() is Integer",
        "Bundle.entry.resource.type().name = 'Patient'",
        "Bundle.entry.resource.as(Resource).type().name = 'Patient'",
        "Bundle.entry.resource.as(Patient).name.given.as(Integer).empty()",
        "Bundle.entry.resource.ofType(DomainResource).gender.is(string)",
        "Bundle.entry.resource.gender.as(string).empty()",
        "Bundle.entry.resource.gender.as(FHIR.code).value is System.String",
    ] {
        let result = engine
            .evaluate(expression, &context)
            .await
            .unwrap_or_else(|e| panic!("{expression}: {e}"));
        assert_eq!(result.value.to_json_value(), json!(true), "{expression}");
    }
    for expression in [
        "1.as(FHIR.Integer)",
        "1.ofType(Other.Integer)",
        "1.as(System.Patient)",
    ] {
        assert!(
            engine.evaluate(expression, &context).await.is_err(),
            "{expression}"
        );
    }
}
