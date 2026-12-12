//! Overflow in FHIRPath arithmetic produces the empty collection.
use octofhir_fhirpath::testing::{test_context, test_engine};

#[tokio::test]
async fn duration_conversion_overflow_returns_empty() {
    let engine = test_engine().await;
    let context = test_context();
    for expression in [
        "@2015-01-01T00:00:00Z + 999999999999999999 seconds",
        "@T10:00:00 + 999999999999999999 hours",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert!(result.value.is_empty(), "{expression}");
    }
    let result = engine
        .evaluate("@T23:00:00 + 2 hours = @T01:00:00", &context)
        .await
        .unwrap();
    assert_eq!(
        result.value.first().and_then(|v| v.as_boolean()),
        Some(true)
    );
}

#[tokio::test]
async fn decimal_multiplication_overflow_propagates_empty_through_aggregate() {
    let engine = test_engine().await;
    let context = test_context();
    for expression in [
        "(1|2|3|4|5|6|7|8).aggregate($total * $total, 2.0)",
        "999999999999999999.0 * 999999999999999999.0",
        "999999999999999999.0 'mg' * 999999999999999999.0",
        "999999999999999999.0 * 999999999999999999.0 'mg'",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert!(result.value.is_empty(), "{expression}");
    }
    let result = engine.evaluate("1.5 * 2.0 = 3.0", &context).await.unwrap();
    assert_eq!(
        result.value.first().and_then(|v| v.as_boolean()),
        Some(true)
    );
}
