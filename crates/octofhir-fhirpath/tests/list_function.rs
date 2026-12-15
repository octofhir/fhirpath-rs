//! Ordered collection construction from the FHIRPath 3.1 ballot.
use octofhir_fhirpath::{
    core::error_code::FP0064,
    testing::{test_context, test_context_with_json, test_engine},
};
use serde_json::json;

#[tokio::test]
async fn list_flattens_arguments_in_order_and_ignores_the_receiver() {
    let engine = test_engine().await;
    let context = test_context();
    for (expr, expected) in [
        ("list(3, {}, list(1, 3), 2)", json!([3, 1, 3, 2])),
        ("list({}).empty()", json!(true)),
        ("{}.list(5)", json!(5)),
        ("99.list(1, 'b', true)", json!([1, "b", true])),
        ("list(1,2).select(list($this,$index))", json!([1, 0, 2, 1])),
        ("list(1,2).combine(list(2,1),true)", json!([1, 2, 2, 1])),
    ] {
        let result = engine.evaluate(expr, &context).await.expect(expr);
        assert_eq!(result.value.to_json_value(), expected, "{expr}");
    }
    for expr in ["list()", "list(3, (1|2).single())", "1.combine(2,'no')"] {
        assert!(engine.evaluate(expr, &context).await.is_err(), "{expr}");
    }
}

#[tokio::test]
async fn list_preserves_resource_fields_and_enforces_limits_before_reduction() {
    let engine = test_engine().await;
    let context = test_context_with_json(
        r#"{"resourceType":"Patient","name":[{"family":"A","given":["B","C"]}]}"#,
    );
    context.set_max_collection_items(Some(3));
    let result = engine
        .evaluate("list(name.given, name.family)", &context)
        .await
        .unwrap();
    assert_eq!(result.value.to_json_value(), json!(["B", "C", "A"]));
    let err = engine
        .evaluate("list(name.given, name.given).first()", &context)
        .await
        .unwrap_err();
    assert_eq!(*err.error_code(), FP0064);
}
