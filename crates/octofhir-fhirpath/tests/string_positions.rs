//! Both FHIRPath position functions operate on singleton strings.
use octofhir_fhirpath::{
    core::error_code::{FP0054, FP0055},
    testing::{test_context_with_json, test_engine},
};
use serde_json::json;

#[tokio::test]
async fn positions_use_unicode_scalars_and_reverse_search_handles_overlaps() {
    let engine = test_engine().await;
    let ctx =
        test_context_with_json(r#"{"resourceType":"Patient","name":[{"given":["a🔥b","ba"]}]}"#);
    for (search, position, empty, overlap) in [("indexOf", 0, 0, 0), ("lastIndexOf", 3, 4, 1)] {
        for (expr, expected) in [
            (format!("'a🔥ba'.{search}('a')"), json!(position)),
            (format!("'a🔥ba'.{search}('')"), json!(empty)),
            (format!("'aaa'.{search}('aa')"), json!(overlap)),
            (format!("'a🔥ba'.{search}('q')"), json!(-1)),
            (format!("'a🔥ba'.{search}({{}}).empty()"), json!(true)),
            (format!("{{}}.{search}('a').empty()"), json!(true)),
            (
                format!("name.given.select($this.{search}('b'))"),
                json!([2, 0]),
            ),
        ] {
            let result = engine.evaluate(&expr, &ctx).await.expect(&expr);
            assert_eq!(result.value.to_json_value(), expected, "{expr}");
        }
    }
}

#[tokio::test]
async fn positions_reject_multiple_items_and_wrong_types() {
    let engine = test_engine().await;
    let ctx = test_context_with_json(r#"{"resourceType":"Patient","name":[{"given":["A","B"]}]}"#);
    for method in ["indexOf", "lastIndexOf"] {
        for (expr, code) in [
            (format!("name.given.{method}('A')"), FP0054),
            (format!("'abc'.{method}(name.given)"), FP0054),
            (format!("true.{method}('A')"), FP0055),
            (format!("'abc'.{method}(2)"), FP0055),
        ] {
            let err = engine.evaluate(&expr, &ctx).await.expect_err(&expr);
            assert_eq!(*err.error_code(), code, "{expr}");
        }
    }
}
