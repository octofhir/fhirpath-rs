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

#[tokio::test]
async fn decimal_overflow_returns_empty_for_addition_subtraction_and_division() {
    use octofhir_fhirpath::FhirPathValue;
    use rust_decimal::Decimal;
    let engine = test_engine().await;
    let context = test_context();
    context.set_variable("large".into(), FhirPathValue::decimal(Decimal::MAX));
    context.set_variable("small".into(), FhirPathValue::decimal(Decimal::MIN));
    context.set_variable("tiny".into(), FhirPathValue::decimal(Decimal::new(1, 28)));
    context.set_variable(
        "weight".into(),
        FhirPathValue::quoted_quantity(Decimal::MAX, Some("g".into())),
    );
    for expression in [
        "%large + 1",
        "1 + %large",
        "%large + 1.0",
        "%small - 1",
        "1 - %small",
        "%small - 1.0",
        "%large / 0.1",
        "8 / %tiny",
        "%weight / 0.1",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert!(result.value.is_empty(), "{expression}: {:?}", result.value);
    }
}

#[tokio::test]
async fn exact_integer_powers_and_decimal_exponents() {
    use octofhir_fhirpath::FhirPathValue;
    use rust_decimal::Decimal;
    let engine = test_engine().await;
    let context = test_context();
    context.set_variable("exponent".into(), FhirPathValue::decimal(Decimal::MAX));
    for expression in [
        "9007199254740993L.power(1) = 9007199254740993L",
        "2.5.power(2.0) = 6.25",
        "4.power(0.5) = 2.0",
        "0.power(0) = 1.0",
        "0.power(1.1) = 0.0",
        "(-1).power(%exponent) = -1.0",
        "(-2).power(-3) = -0.125",
        "0.5.power(-4) = 16.0",
        "2.power(3) is System.Decimal",
        "1.5.round(28) = 1.5",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}: {:?}",
            result.value
        );
    }
}

#[tokio::test]
async fn unrepresentable_power_and_round_scale_return_empty() {
    let engine = test_engine().await;
    let context = test_context();
    for expression in [
        "0.power(-1)",
        "(-2).power(0.5)",
        "10.power(29)",
        "1.1.power(2147483647)",
        "0.1.power(29)",
        "2.power(-100)",
        "2.power(99999999.5)",
        "1.5.round(29)",
        "1.5.round(2147483647)",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert!(result.value.is_empty(), "{expression}: {:?}", result.value);
    }
    for expression in ["1.5.round(-1)", "2.power('3')", "(1 | 2).power(2)"] {
        assert!(
            engine.evaluate(expression, &context).await.is_err(),
            "{expression}"
        );
    }
}

#[tokio::test]
async fn signed_operations_preserve_long_and_do_not_negate_minima_for_unary_plus() {
    use octofhir_fhirpath::FhirPathValue;

    let engine = test_engine().await;
    let context = test_context();
    context.set_variable("smallLong".into(), FhirPathValue::long(i64::MIN));
    context.set_variable(
        "smallInteger".into(),
        FhirPathValue::integer(i32::MIN.into()),
    );
    for expression in [
        "-%smallLong",
        "%smallLong.abs()",
        "-%smallInteger",
        "%smallInteger.abs()",
        "2147483647.1.ceiling()",
        "(-2147483648.1).floor()",
        "2147483648L.truncate()",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert!(result.value.is_empty(), "{expression}: {:?}", result.value);
    }
    for expression in [
        "(+%smallLong) = %smallLong",
        "(+%smallInteger) = %smallInteger",
        "(-3L).abs() is System.Long",
        "(-3L) is System.Long",
        "2147483647.1.floor() = 2147483647",
        "(-2147483648.1).ceiling() = %smallInteger",
        "(-2147483648.1).truncate() = %smallInteger",
        "(1.2 days).floor().unit = 'day'",
        "(1.5 days).round().unit = 'days'",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}: {:?}",
            result.value
        );
    }
}

#[tokio::test]
async fn truncated_division_is_checked_before_converting_to_integer() {
    use octofhir_fhirpath::FhirPathValue;
    use rust_decimal::Decimal;

    let engine = test_engine().await;
    let context = test_context();
    context.set_variable("maxDecimal".into(), FhirPathValue::decimal(Decimal::MAX));
    context.set_variable(
        "minUnit".into(),
        FhirPathValue::decimal(Decimal::new(1, 28)),
    );
    for expression in [
        "%maxDecimal div %minUnit",
        "99 div %minUnit",
        "2147483648.0 div 1",
        "(-2147483649.0) div 1",
        "1.0 div 0.0",
        "0 div 0.0",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert!(result.value.is_empty(), "{expression}: {:?}", result.value);
    }
    for expression in [
        "(5.9 div 2) = 2",
        "(5.5 div 0.7) = 7",
        "(5.5 div (-0.07)) = -78",
        "((-5.5) div (-0.007)) = 785",
        "((-2147483648.5) div 1) = -2147483648",
        "((-5.9) div 2.0) = -2",
        "(5 div (-2.0)) = -2",
        "((%maxDecimal - 1) div %maxDecimal) = 0",
        "(5L div 2) is System.Long",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}: {:?}",
            result.value
        );
    }
}
