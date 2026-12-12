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

#[tokio::test]
async fn display_text_never_creates_a_ucum_code() {
    for version in [
        ModelFhirVersion::R4,
        ModelFhirVersion::R5,
        ModelFhirVersion::R6,
    ] {
        let model = Arc::new(EmbeddedSchemaProvider::new(version));
        let input=Collection::from_json_str(r#"{
            "resourceType":"Parameters",
            "parameter":[
                {"name":"label","valueQuantity":{"value":2.50,"unit":"mg"}},
                {"name":"other-label","valueQuantity":{"value":3,"unit":"mg"}},
                {"name":"coded","valueQuantity":{"value":2.50,"unit":"milligrams","code":"mg","system":"http://unitsofmeasure.org"}},
                {"name":"custom","valueQuantity":{"value":2.50,"unit":"mg","code":"mg","system":"urn:local"}},
                {"name":"missing-unit","valueQuantity":{"value":5,"code":"mg","system":"http://unitsofmeasure.org"}},
                {"name":"duration-label","valueQuantity":{"value":5,"unit":"d"}}
            ]
        }"#,Some(model.clone())).await.unwrap();
        let context = EvaluationContext::new(input, model.clone(), None, None, None);
        let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
            .await
            .unwrap();
        for expression in [
            "parameter[0].value.unit = 'mg'",
            "parameter[0].value.code.empty()",
            "parameter[0].value.system.empty()",
            "parameter[0].value.value.precision() = 2",
            "parameter[0].value < parameter[1].value",
            "(parameter[0].value = 2.5 'mg').empty()",
            "(parameter[0].value ~ 2.5 'mg').not()",
            "(parameter[0].value > parameter[2].value).empty()",
            "(parameter[2].value <= parameter[0].value).empty()",
            "(parameter[0].value + 1 'mg').empty()",
            "(parameter[0].value * 2).empty()",
            "parameter[0].value.toQuantity('g').empty()",
            "parameter[0].value.comparable(2 'mg').not()",
            "parameter[0].value.round().code.empty()",
            "(parameter[0].value.floor() = 2 'mg').empty()",
            "(parameter[0].value.abs() = 2.5 'mg').empty()",
            "(parameter[3].value.ceiling() = 3 'mg').empty()",
            "parameter[2].value.round().value = 3",
            "parameter[2].value.round().value.precision() = 0",
            "parameter[2].value.round() is System.Quantity",
            "parameter[2].value.round().unit = 'mg'",
            "parameter[2].value.truncate().unit = 'mg'",
            "parameter[2].value.floor() = 2 'mg'",
            "parameter[2].value.ceiling() = 3 'mg'",
            "(-parameter[2].value).abs() = 2.5 'mg'",
            "parameter[2].value.unit = 'milligrams'",
            "parameter[2].value.code = 'mg'",
            "parameter[2].value = 0.0025 'g'",
            "(parameter[2].value + 1 'g').unit = 'mg'",
            "(parameter[2].value / 2).unit = 'mg'",
            "(2 * parameter[2].value).unit = 'mg'",
            "(parameter[2].value * 2) is System.Quantity",
            "(parameter[3].value = 2.5 'mg').empty()",
            "(parameter[3].value ~ 2.5 'mg').not()",
            "(parameter[3].value + 1 'mg').empty()",
            "parameter[4].value.unit.empty()",
            "parameter[4].value = 0.005 'g'",
            "(@2024-01-01 + parameter[5].value).empty()",
            "(1 year + 1 year).unit = 'years'",
            "(2 months - 1 month).unit = 'month'",
            "(1 day * 2).unit = 'days'",
            "(2 '{tablets}' + 1).unit = '{tablets}'",
            "(1 + 2 '{tablets}').unit = '{tablets}'",
        ] {
            let result = engine
                .evaluate(expression, &context)
                .await
                .unwrap_or_else(|e| panic!("{expression}: {e}"));
            assert_eq!(
                result.value.first().and_then(|v| v.as_boolean()),
                Some(true),
                "{expression}: {:?}",
                result.value
            );
        }
    }
}
