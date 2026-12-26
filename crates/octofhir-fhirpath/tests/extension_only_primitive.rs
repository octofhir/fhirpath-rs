//! A primitive element with only extensions (`"_issued": {...}` and no `"issued"`) is present:
//! FHIR JSON represents it so, and FHIRPath sees an element that exists, has no value, and
//! carries its extensions (US Core invariants such as us-core-9 rely on it with
//! data-absent-reason).

use std::sync::Arc;

use octofhir_fhir_model::EmptyModelProvider;
use octofhir_fhirpath::{
    Collection, EvaluationContext, FhirPathEngine, FhirPathValue, create_function_registry,
};
use serde_json::json;

const DATA_ABSENT: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

async fn evaluate(expression: &str) -> Vec<FhirPathValue> {
    let report = FhirPathValue::resource(json!({
        "resourceType": "DiagnosticReport",
        "status": "final",
        "_issued": { "extension": [{ "url": DATA_ABSENT, "valueCode": "unknown" }] },
        "_conclusion": null,
        "_effectiveDateTime": { "extension": [{ "url": DATA_ABSENT, "valueCode": "unknown" }] }
    }));
    let model = Arc::new(EmptyModelProvider);
    let context =
        EvaluationContext::new(Collection::single(report), model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .expect("engine creation");
    engine
        .evaluate(expression, &context)
        .await
        .expect("evaluation")
        .value
        .into_vec()
}

fn boolean(values: &[FhirPathValue]) -> Option<bool> {
    match values.first() {
        Some(FhirPathValue::Boolean(b, _, _)) => Some(*b),
        None => None,
        other => panic!("expected a boolean, got {other:?}"),
    }
}

#[tokio::test]
async fn it_exists_without_a_value() {
    assert_eq!(boolean(&evaluate("issued.exists()").await), Some(true));
    assert_eq!(boolean(&evaluate("issued.hasValue()").await), Some(false));
}

#[tokio::test]
async fn its_extensions_are_there() {
    let urls = evaluate("issued.extension.url").await;
    assert_eq!(urls.len(), 1);
    assert_eq!(
        boolean(&evaluate(&format!("issued.extension('{DATA_ABSENT}').exists()")).await),
        Some(true)
    );
}

#[tokio::test]
async fn an_invariant_that_needs_it_holds() {
    // us-core-9: issued SHALL be present if the status is final (and similar).
    let expression = "(status in ('partial' | 'preliminary' | 'final' | 'amended' | 'corrected' | 'appended')) implies issued.exists()";
    assert_eq!(boolean(&evaluate(expression).await), Some(true));
}

#[tokio::test]
async fn a_null_primitive_element_is_not_there() {
    assert_eq!(boolean(&evaluate("conclusion.exists()").await), Some(false));
    assert_eq!(
        boolean(&evaluate("presentedForm.exists()").await),
        Some(false)
    );
}

#[tokio::test]
async fn a_choice_with_only_extensions_is_there() {
    // us-core-8: effective[x] SHALL be present if the status is final (and similar).
    assert_eq!(boolean(&evaluate("effective.exists()").await), Some(true));
    assert_eq!(
        boolean(&evaluate("effective.hasValue()").await),
        Some(false)
    );
    assert_eq!(
        boolean(&evaluate(&format!("effective.extension('{DATA_ABSENT}').exists()")).await),
        Some(true)
    );
}

#[tokio::test]
async fn repeated_primitive_keeps_nested_extensions_and_value_payloads() {
    let patient = FhirPathValue::resource(json!({
        "resourceType": "Patient",
        "name": [
            {"given":["Ada","Augusta"], "_given":[null,{"extension":[
                {"url":"outer","extension":[{"url":"inner","valueCoding":{"code":"abc"}}]}
            ]}]},
            {"given":["Jo"]}
        ]
    }));
    let model = Arc::new(EmptyModelProvider);
    let context =
        EvaluationContext::new(Collection::single(patient), model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    for selector in ["name.given[1]", "name.first().given.last()"] {
        let expr = format!("{selector}.extension('outer').extension('inner').valueCoding.code");
        assert_eq!(
            engine
                .evaluate(&expr, &context)
                .await
                .unwrap()
                .value
                .to_json_value(),
            json!("abc")
        );
    }
    let names = engine.evaluate("name.given", &context).await.unwrap().value;
    assert_eq!(names.len(), 3);
    assert!(!names.get(0).unwrap().has_primitive_extensions());
    let metadata = names.get(1).unwrap().wrapped_primitive_element().unwrap();
    let outer = &metadata.extensions[0];
    assert_eq!(outer.url, "outer");
    assert_eq!(outer.extensions[0].url, "inner");
    assert_eq!(
        outer.extensions[0].value_key.as_deref(),
        Some("valueCoding")
    );
    assert_eq!(outer.extensions[0].value, Some(json!({"code":"abc"})));
    assert!(!names.get(2).unwrap().has_primitive_extensions());

    for expression in [
        "name.given.extension('outer').extension('inner').valueCoding.code",
        "name.given.extension.extension.valueCoding.code",
    ] {
        let codes = engine.evaluate(expression, &context).await.unwrap().value;
        assert_eq!(codes.len(), 1);
        assert!(matches!(codes.first(), Some(FhirPathValue::String(code, ..)) if code == "abc"));
    }
    assert!(
        engine
            .evaluate("name.given.extension('missing')", &context)
            .await
            .unwrap()
            .value
            .is_empty()
    );
}

#[tokio::test]
async fn undeclared_scalar_metadata_preserves_runtime_types_and_per_item_extensions() {
    let patient = FhirPathValue::resource(json!({
        "resourceType": "Patient",
        "item": [
            {"id":"a", "_id":{"extension":[{"url":"x","valueString":"one"}]}, "active":true, "_active":{"extension":[{"url":"x","valueString":"yes"}]}},
            {"id":"b", "active":false},
            {"id":"c", "_id":{"extension":[{"url":"x","valueString":"three"}]}}
        ]
    }));
    let model = Arc::new(EmptyModelProvider);
    let context =
        EvaluationContext::new(Collection::single(patient), model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    let ids = engine.evaluate("item.id", &context).await.unwrap().value;
    assert_eq!(ids.len(), 3);
    for value in ids.iter() {
        assert_eq!(value.type_info().type_name, "id");
        assert_eq!(value.type_info().namespace.as_deref(), Some("FHIR"));
    }
    assert!(!ids.get(1).unwrap().has_primitive_extensions());
    let active = engine
        .evaluate("item.active", &context)
        .await
        .unwrap()
        .value;
    assert_eq!(active.len(), 2);
    assert_eq!(
        active.first().unwrap().type_info(),
        active.get(1).unwrap().type_info()
    );
    assert!(active.first().unwrap().has_primitive_extensions());
    assert!(!active.get(1).unwrap().has_primitive_extensions());
    let values = engine
        .evaluate("item.id.extension('x').valueString", &context)
        .await
        .unwrap()
        .value;
    assert_eq!(values.len(), 2);
    assert!(matches!(values.first(), Some(FhirPathValue::String(v, ..)) if v == "one"));
    assert!(matches!(values.get(1), Some(FhirPathValue::String(v, ..)) if v == "three"));
}

#[tokio::test]
async fn sparse_primitive_extensions_follow_output_positions_across_siblings() {
    let patient = FhirPathValue::resource(json!({
        "resourceType":"Patient",
        "name":[
            {"given":[null,"one",null], "_given":[null,{"extension":[{"url":"x","valueString":"a"}]}, {"extension":[{"url":"x","valueString":"b"}]}]},
            {"given":["two","three"], "_given":[null,{"extension":[{"url":"x","valueString":"c"}]}]}
        ]
    }));
    let model = Arc::new(EmptyModelProvider);
    let context =
        EvaluationContext::new(Collection::single(patient), model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    let given = engine.evaluate("name.given", &context).await.unwrap().value;
    assert_eq!(given.len(), 4);
    assert!(given[0].has_primitive_extensions());
    assert!(!given[2].has_primitive_extensions());
    assert!(given[3].has_primitive_extensions());
    for path in [
        "name.given.extension('x').valueString",
        "name.given.extension.valueString",
    ] {
        let result = engine.evaluate(path, &context).await.unwrap().value;
        assert_eq!(result.to_json_value(), json!(["a", "b", "c"]));
    }
}

#[tokio::test]
async fn materialization_keeps_decimal_source_alongside_extensions() {
    let input = Collection::from_json_str(
        r#"{"resourceType":"Observation","valueDecimal":1.2300,
            "_valueDecimal":{"extension":[{"url":"x","valueString":"exact"}]}}"#,
        None,
    )
    .await
    .unwrap();
    let model = Arc::new(EmptyModelProvider);
    let context = EvaluationContext::new(input, model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    let result = engine
        .evaluate("valueDecimal", &context)
        .await
        .unwrap()
        .value;
    assert_eq!(result.len(), 1);
    let metadata = result[0].wrapped_primitive_element().unwrap();
    assert_eq!(metadata.numeric_source.as_deref(), Some("1.2300"));
    assert_eq!(metadata.extensions[0].value, Some(json!("exact")));
}

#[tokio::test]
async fn shared_string_projection_keeps_utf8_limits_metadata_and_owned_values() {
    let patient = FhirPathValue::resource(json!({
        "resourceType":"Patient",
        "name":[
            {"given":["A","Łukasz"],"_given":[null,{"extension":[{"url":"x","valueString":"second"}]}]},
            {"given":["李","Z"],"_given":[{},null]}
        ]
    }));
    let model = Arc::new(EmptyModelProvider);
    let context =
        EvaluationContext::new(Collection::single(patient), model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    context.set_max_string_bytes(Some(6));
    assert!(
        engine
            .evaluate("name.given.count()", &context)
            .await
            .is_err()
    );
    context.set_max_string_bytes(Some(7));
    let values = engine.evaluate("name.given", &context).await.unwrap().value;
    assert_eq!(values.len(), 4);
    assert_eq!(values.to_json_value(), json!(["A", "Łukasz", "李", "Z"]));
    assert_eq!(
        engine
            .evaluate("name.given[1].extension('x').valueString", &context)
            .await
            .unwrap()
            .value
            .to_json_value(),
        json!("second")
    );
    let mut changed = values.clone();
    changed.push(FhirPathValue::string("added"));
    assert_eq!(changed.len(), 5);
    assert_eq!(values.len(), 4);
    assert_eq!(
        serde_json::to_value(&values).unwrap(),
        values.to_json_value()
    );
    let owned = values.into_vec();
    assert_eq!(owned[1].as_string(), Some("Łukasz"));
    assert!(owned[1].has_primitive_extensions());
    assert!(owned[2].wrapped_primitive_element().is_some());
    assert!(owned[3].wrapped_primitive_element().is_none());
}

#[tokio::test]
async fn mixed_projection_preserves_string_prefix_and_later_extension_positions() {
    let input = FhirPathValue::resource(json!({
        "resourceType":"Patient",
        "item":[
            {"v":"first","_v":{"extension":[{"url":"x","valueString":"a"}]}},
            {"v":42},
            {"v":"third","_v":{"extension":[{"url":"x","valueString":"b"}]}}
        ]
    }));
    let model = Arc::new(EmptyModelProvider);
    let context =
        EvaluationContext::new(Collection::single(input), model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    assert_eq!(
        engine
            .evaluate("item.v", &context)
            .await
            .unwrap()
            .value
            .to_json_value(),
        json!(["first", 42, "third"])
    );
    assert_eq!(
        engine
            .evaluate("item.v.extension('x').valueString", &context)
            .await
            .unwrap()
            .value
            .to_json_value(),
        json!(["a", "b"])
    );
}
