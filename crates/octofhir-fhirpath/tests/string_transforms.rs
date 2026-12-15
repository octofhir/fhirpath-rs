//! FHIRPath string transformations require singleton receivers.
use octofhir_fhirpath::{
    core::error_code::FP0054,
    testing::{test_context_with_json, test_engine},
};
use serde_json::json;

#[tokio::test]
async fn repeating_given_names_require_explicit_projection() {
    let engine = test_engine().await;
    let context =
        test_context_with_json(r#"{"resourceType":"Patient","name":[{"given":["Äa","Ba"]}]}"#);
    for (method, expected) in [
        ("length()", json!([2, 2])),
        ("upper()", json!(["ÄA", "BA"])),
        ("lower()", json!(["äa", "ba"])),
        ("substring(0,1)", json!(["Ä", "B"])),
        ("replace('a','o')", json!(["Äo", "Bo"])),
    ] {
        let direct = format!("name.given.{method}");
        let error = engine.evaluate(&direct, &context).await.expect_err(&direct);
        assert_eq!(*error.error_code(), FP0054, "{direct}");
        let projection = format!("name.given.select($this.{method})");
        let result = engine
            .evaluate(&projection, &context)
            .await
            .expect(&projection);
        assert_eq!(result.value.to_json_value(), expected, "{projection}");
        let empty = format!("{{}}.{method}");
        assert!(
            engine
                .evaluate(&empty, &context)
                .await
                .expect(&empty)
                .value
                .is_empty()
        );
    }
}

#[tokio::test]
async fn substring_distinguishes_empty_string_and_absent_result() {
    let engine = test_engine().await;
    let context = test_context_with_json(r#"{"resourceType":"Patient"}"#);
    for expr in [
        "'ab'.substring(-1,0).empty()",
        "'a🔥'.substring(2).empty()",
        "'a🔥'.substring(1,{}) = '🔥'",
        "'a🔥b'.substring(1,1) = '🔥'",
        "'a🔥'.substring(1,-1) = ''",
        "'ab'.substring(0,0) = ''",
        "''.substring(0).empty()",
    ] {
        let result = engine.evaluate(expr, &context).await.expect(expr);
        assert_eq!(result.value.to_json_value(), json!(true), "{expr}");
    }
}

#[tokio::test]
async fn length_counts_unicode_scalars_and_rejects_non_strings() {
    let engine = test_engine().await;
    let context = test_context_with_json(r#"{"resourceType":"Patient"}"#);
    for (expr, n) in [
        ("''.length()", 0),
        ("'é🔥'.length()", 2),
        ("'e\\u0301'.length()", 2),
        ("list(1,2).count()", 2),
    ] {
        let result = engine.evaluate(expr, &context).await.expect(expr);
        assert_eq!(result.value.to_json_value(), json!(n), "{expr}");
    }
    assert!(engine.evaluate("1.length()", &context).await.is_err());
}
