//! Equivalence traverses complex elements and pairs duplicate values once.
use std::sync::Arc;

use octofhir_fhirpath::{
    Collection, EvaluationContext, FhirPathEngine, FhirPathValue, create_function_registry,
};
use octofhir_fhirschema::{EmbeddedSchemaProvider, ModelFhirVersion};
use serde_json::json;

#[tokio::test]
async fn complex_children_use_the_same_rules_as_standalone_values() {
    for version in [ModelFhirVersion::R5, ModelFhirVersion::R6] {
        let model = Arc::new(EmbeddedSchemaProvider::new(version));
        let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model.clone())
            .await
            .unwrap();
        let context = EvaluationContext::new(
            Collection::single(FhirPathValue::resource(json!({
                "resourceType": "Patient",
                "name":[
                    {"family":"Van\tBerg", "given":["Émile","Marie","Marie"]},
                    {"given":["MARIE","émile","marie"], "family":"van Berg"},
                    {"family":"VAN BERG", "given":["Émile","Marie","Émile"]},
                    {"family":"van  Berg", "given":["Émile","Marie","Marie"]},
                    {"given":["Émile","Marie","Marie"], "family":"Van\tBerg"},
                    {"given":["Émile","Marie","Marie"], "family":"Van\tBerg","use":"usual"}
                ]
            }))),
            model,
            None,
            None,
            None,
        );
        for (expression, expected) in [
            ("Patient = %resource", true),
            ("Patient ~ %resource", true),
            ("Patient.name[0] = Patient.name[4]", true),
            ("Patient.name[0] = Patient.name[1]", false),
            ("Patient.name[0] ~ Patient.name[1]", true),
            ("Patient.name[0] ~ Patient.name[2]", false),
            ("Patient.name[0] ~ Patient.name[3]", false),
            ("Patient.name[0] !~ Patient.name[5]", true),
            ("Patient.name[0].given ~ Patient.name[1].given", true),
            ("Patient.name[0].given ~ Patient.name[2].given", false),
            ("1.combine(1.2) ~ 1.2.combine(1.3)", true),
            ("1.2.combine(1.3) ~ 1.combine(1.2)", true),
            ("1.2.combine(1.3) ~ 1.2.combine(1.2)", false),
            ("{} ~ {}", true),
            ("{} ~ 1", false),
        ] {
            let result = engine
                .evaluate(expression, &context)
                .await
                .unwrap_or_else(|e| panic!("{expression}: {e}"));
            assert_eq!(
                result.value.to_json_value(),
                json!(expected),
                "{expression}"
            );
        }
    }
}
