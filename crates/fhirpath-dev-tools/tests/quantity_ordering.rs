use std::sync::Arc;

use octofhir_fhirpath::{Collection, EvaluationContext, FhirPathEngine, create_function_registry};
use octofhir_fhirschema::{EmbeddedSchemaProvider, ModelFhirVersion};

#[tokio::test]
async fn orders_observation_quantities_by_ucum_code() {
    for version in [ModelFhirVersion::R4, ModelFhirVersion::R5] {
        let model = Arc::new(EmbeddedSchemaProvider::new(version));
        let input = Collection::from_json_str(
            r#"{
                "resourceType": "Observation",
                "status": "final",
                "code": {"text": "systolic"},
                "valueQuantity": {
                    "value": 150,
                    "unit": "mmHg",
                    "system": "http://unitsofmeasure.org",
                    "code": "mm[Hg]"
                }
            }"#,
            Some(model.clone()),
        )
        .await
        .unwrap();
        let context = EvaluationContext::new(input, model.clone(), None, None, None);
        let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
            .await
            .unwrap();
        for (expression, expected) in [
            ("Observation.value > 140 'mm[Hg]'", true),
            ("Observation.value >= 150 'mm[Hg]'", true),
            ("Observation.value < 90 'mm[Hg]'", false),
            ("150 'mm[Hg]' <= Observation.value", true),
            ("Observation.value > 19 'kPa'", true),
            (
                "Observation.value.where($this > 140 'mm[Hg]').exists()",
                true,
            ),
            ("Observation.value = 150 'mm[Hg]'", true),
            ("(Observation.value > 80 'kg').empty()", true),
        ] {
            let result = engine.evaluate(expression, &context).await.unwrap();
            assert_eq!(
                result.value.first().and_then(|v| v.as_boolean()),
                Some(expected),
                "{expression}"
            );
        }
    }
}
