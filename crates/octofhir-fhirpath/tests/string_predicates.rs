//! FHIRPath string predicates use singleton evaluation on both operands.
use std::sync::Arc;

use octofhir_fhir_model::EmptyModelProvider;
use octofhir_fhirpath::{
    Collection, EvaluationContext, FhirPathEngine, FhirPathValue, create_function_registry,
};
use serde_json::json;

#[tokio::test]
async fn string_predicates_require_singletons_on_both_sides() {
    let model = Arc::new(EmptyModelProvider);
    let patient = FhirPathValue::resource(json!({
        "resourceType": "Patient",
        "name": [{"given": ["Alice", "Bob"]}]
    }));
    let context =
        EvaluationContext::new(Collection::single(patient), model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .expect("engine creation");

    for predicate in ["startsWith", "endsWith", "contains"] {
        for expression in [
            format!("name.given.{predicate}('A')"),
            format!("'Alice'.{predicate}(name.given)"),
        ] {
            let error = engine
                .evaluate(&expression, &context)
                .await
                .expect_err(&expression);
            assert!(
                error.to_string().contains("single string"),
                "{expression}: {error}"
            );
        }
        for expression in [
            format!("{{}}.{predicate}('A').empty()"),
            format!("'A'.{predicate}({{}}).empty()"),
            format!("'A'.{predicate}('')"),
            format!("name.given.select($this.{predicate}('Alice')).where($this).count() = 1"),
        ] {
            let result = engine
                .evaluate(&expression, &context)
                .await
                .expect(&expression);
            assert!(
                matches!(
                    result.value.first(),
                    Some(FhirPathValue::Boolean(true, _, _))
                ),
                "{expression}"
            );
        }
    }
}
