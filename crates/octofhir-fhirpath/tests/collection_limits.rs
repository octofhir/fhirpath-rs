//! A per-context item limit must survive every evaluation path and preserve
//! order and duplicates on the normal projection path.

use octofhir_fhirpath::{
    Collection, DebugLimits, FhirPathValue,
    core::error_code::FP0064,
    testing::{test_context, test_context_with_json, test_engine},
};
use serde_json::json;

#[tokio::test]
async fn nested_projections_stop_before_a_later_reduction() {
    let engine = test_engine().await;
    let context = test_context();
    context.set_max_collection_items(Some(3));
    for expression in [
        "(1|2).select(3|4).count()",
        "(1|2).select($this.combine($index)).first()",
        "(1|2).select((3|4).select($this)).empty()",
        "(1|2).combine(3|4).first()",
        "1.repeat(iif($this < 10, $this + 1, {})).count()",
        "1.repeatAll(iif($this < 10, $this + 1, {})).count()",
        "1.combine((2|3).select(4|5).first())",
        "'abcd'.split('').count()",
    ] {
        let error = engine.evaluate(expression, &context).await.unwrap_err();
        assert_eq!(*error.error_code(), FP0064, "{expression}: {error}");
    }
    // The exact limit is allowed, even when some projections are empty.
    let result = engine
        .evaluate("(1|2|3).select(iif($this=2, {}, $this))", &context)
        .await
        .unwrap();
    assert_eq!(result.value.to_json_value(), json!([1, 3]));
}

#[tokio::test]
async fn limits_belong_to_the_context_and_are_never_cached_in_the_plan() {
    let engine = test_engine().await;
    let context = test_context();
    let other = test_context();
    let plan = engine.compile_plan("(1|2).combine(1|2)").unwrap();
    let child = context.nest();
    context.set_max_collection_items(Some(3));
    assert_eq!(
        *engine
            .evaluate_plan(&plan, &child)
            .await
            .unwrap_err()
            .error_code(),
        FP0064
    );
    assert_eq!(
        engine
            .evaluate_plan(&plan, &other)
            .await
            .unwrap()
            .value
            .len(),
        4
    );
    context.set_max_collection_items(Some(4));
    assert_eq!(
        engine
            .evaluate_plan(&plan, &child)
            .await
            .unwrap()
            .value
            .to_json_value(),
        json!([1, 2, 1, 2])
    );
    context.set_max_collection_items(None);
    assert_eq!(
        engine
            .evaluate_plan(&plan, &context)
            .await
            .unwrap()
            .value
            .len(),
        4
    );
}

#[tokio::test]
async fn oversized_focus_and_navigation_are_rejected_across_evaluators() {
    let engine = test_engine().await;
    let context = test_context_with_json(
        r#"{"resourceType":"Patient","name":[{"family":"A"},{"family":"B"},{"family":"C"}]}"#,
    );
    context.set_max_collection_items(Some(2));
    let expression = "Patient.name.count()";
    let ast = engine.compile_ast(expression).unwrap();
    assert_eq!(
        *engine
            .evaluate(expression, &context)
            .await
            .unwrap_err()
            .error_code(),
        FP0064
    );
    assert_eq!(
        *engine
            .evaluate_ast(&ast, &context)
            .await
            .unwrap_err()
            .error_code(),
        FP0064
    );
    assert_eq!(
        *engine
            .evaluate_with_metadata(expression, &context)
            .await
            .unwrap_err()
            .error_code(),
        FP0064
    );
    let focus = context.create_child_context(Collection::from(vec![FhirPathValue::integer(1); 3]));
    assert_eq!(
        *engine
            .evaluate("count()", &focus)
            .await
            .unwrap_err()
            .error_code(),
        FP0064
    );
    let (result, _) = engine
        .evaluate_debug(expression, &context, DebugLimits::default())
        .await;
    assert_eq!(*result.unwrap_err().error_code(), FP0064);
}

#[tokio::test]
async fn flattened_collections_preserve_order_duplicates_and_focus() {
    let engine = test_engine().await;
    let context = test_context_with_json(
        r#"{"resourceType":"Patient","name":[{"family":"A"},{"family":"B"}]}"#,
    );
    context.set_max_collection_items(Some(4));
    for (expression, expected) in [
        (
            "(1|2).select(%resource.name.family)",
            json!(["A", "B", "A", "B"]),
        ),
        ("(1|2).select($this.combine($index))", json!([1, 0, 2, 1])),
        (
            "(1|2).select('x'.combine('x'))",
            json!(["x", "x", "x", "x"]),
        ),
        ("(1|2).select(%resource.name.given)", json!(null)),
    ] {
        assert_eq!(
            engine
                .evaluate(expression, &context)
                .await
                .unwrap()
                .value
                .to_json_value(),
            expected,
            "{expression}"
        );
    }
}
