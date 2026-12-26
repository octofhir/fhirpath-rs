use std::sync::Arc;

use octofhir_fhir_model::EmptyModelProvider;
use octofhir_fhirpath::{
    Collection, EvaluationContext, FhirPathEngine, FhirPathValue, create_function_registry,
};
use serde_json::json;

#[tokio::test]
async fn projected_properties_track_paths_only_when_requested() {
    let model = Arc::new(EmptyModelProvider);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model.clone())
        .await
        .unwrap();
    for (expression, expected, tracked) in [
        (
            "Patient.name.given.pathname()",
            json!(["Patient.name[0].given[0]", "Patient.name[0].given[1]"]),
            true,
        ),
        (
            "Patient.birthDate.pathname(true)",
            json!("Patient.birthDate"),
            true,
        ),
        ("Patient.name.given", json!(["A", "B"]), false),
    ] {
        let patient = FhirPathValue::resource(json!({
            "resourceType":"Patient", "name":[{"given":["A","B"]}], "birthDate":"2000-01-01"
        }));
        for metadata in [false, true] {
            let context = EvaluationContext::new(
                Collection::single(patient.clone()),
                model.clone(),
                None,
                None,
                None,
            );
            let result = if metadata {
                engine
                    .evaluate_with_metadata(expression, &context)
                    .await
                    .unwrap()
                    .result
            } else {
                engine.evaluate(expression, &context).await.unwrap()
            };
            assert_eq!(
                result.value.to_json_value(),
                expected,
                "{expression}, metadata={metadata}"
            );
            assert_eq!(
                context.tracks_paths(),
                tracked,
                "{expression}, metadata={metadata}"
            );
        }
    }
}
