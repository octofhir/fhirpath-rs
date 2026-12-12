//! FHIRPath 3.x contracts that differ from older official snapshot expectations.
use octofhir_fhirpath::testing::{test_context, test_engine};

#[tokio::test]
async fn boundaries_preserve_date_type_and_distinct_uses_true_equality_only() {
    let engine = test_engine().await;
    let context = test_context();
    for expression in [
        "@2014.lowBoundary(6) is System.Date",
        "@2014.highBoundary(6) is System.Date",
        "@2020.combine(@2020-01-01).isDistinct()",
        "@2020.combine(@2020-01-01).distinct().count() = 2",
        "1 year > 2 months",
        "(1 year <= 2 days) = false",
        "(1 year < 2 months) = false",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}"
        );
    }
}

#[tokio::test]
async fn singleton_evaluation_unary_operators_and_time_precision() {
    let engine = test_engine().await;
    let context = test_context();
    for expression in [
        "iif(1, 'true', 'false') = 'true'",
        "iif(0, 'true', 'false') = 'true'",
        "iif('hi', 'true', 'false') = 'true'",
        "iif({}, 'true', 'false') = 'false'",
        "+(1 + 1) = 2",
        "(@T10 = @T11:00) = false",
        "(@T10:30 = @T10:31:00) = false",
        "(@T10 = @T10:00).empty()",
        "(@T10:00 = @T10:00:00).empty()",
        "@T10:00:00 = @T10:00:00.000",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}"
        );
    }
}

#[tokio::test]
async fn several_items_are_an_error_for_single_item_operations() {
    let engine = test_engine().await;
    let context = test_context();
    for expression in [
        "iif(1 | 2, 'a', 'b')",
        "-(7.combine(3))",
        "+(7.combine(3))",
        "(1 | 2).toBoolean()",
        "(1 | 2).toInteger()",
        "(1 | 2).toDecimal()",
        "(1 | 2).toString()",
        "('2015' | '2016').toDate()",
        "('2015' | '2016').toDateTime()",
        "('10:00' | '11:00').toTime()",
        "(1 | 2).convertsToBoolean()",
        "(1 | 2).convertsToInteger()",
        "(1 | 2).convertsToDecimal()",
        "(1 | 2).convertsToString()",
        "(1 | 2).convertsToDate()",
        "(1 | 2).convertsToDateTime()",
        "(1 | 2).convertsToTime()",
    ] {
        assert!(
            engine.evaluate(expression, &context).await.is_err(),
            "{expression}"
        );
    }
}

#[tokio::test]
async fn arithmetic_and_ordering_require_singleton_operands() {
    let engine = test_engine().await;
    let context = test_context();
    for operator in ["+", "-", "*", "/", "div", "mod", "<", ">", "<=", ">="] {
        for expression in [
            format!("(1 | 3) {operator} 2"),
            format!("2 {operator} (3 | 1)"),
        ] {
            let ast = engine.compile_ast(&expression).unwrap();
            assert!(
                engine.evaluate(&expression, &context).await.is_err(),
                "{expression}"
            );
            assert!(
                engine.evaluate_ast(&ast, &context).await.is_err(),
                "{expression}"
            );
        }
        let empty = engine
            .evaluate(&format!("1 {operator} {{}}"), &context)
            .await
            .unwrap();
        assert!(empty.value.is_empty(), "{operator}");
    }
    for expression in [
        "(@2015-01-01 | @2016-01-01) + 1 year",
        "(@2016-01-01 | @2015-01-01) < @2015-06-01",
    ] {
        assert!(
            engine.evaluate(expression, &context).await.is_err(),
            "{expression}"
        );
    }
}

#[tokio::test]
async fn integer_conversions_enforce_the_signed_32_bit_range() {
    let engine = test_engine().await;
    let context = test_context();
    for input in [
        "'2147483648'",
        "'-2147483649'",
        "'-9999999999'",
        "2147483648.0",
        "-2147483649.0",
        "2147483648L",
        "' 1 '",
    ] {
        let expression =
            format!("({input}).toInteger().empty() and ({input}).convertsToInteger().not()");
        let result = engine.evaluate(&expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}"
        );
    }
    for (input, expected) in [
        ("'+2147483647'", "2147483647"),
        ("'-2147483648'", "-2147483648"),
        ("2147483647.0", "2147483647"),
        ("-2147483648L", "-2147483648"),
        ("true", "1"),
    ] {
        let expression =
            format!("({input}).toInteger() = {expected} and ({input}).convertsToInteger()");
        let result = engine.evaluate(&expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}"
        );
    }
}

#[tokio::test]
async fn repeat_returns_only_distinct_projected_items() {
    let engine = test_engine().await;
    let context = test_context();
    for (expression, expected) in [
        ("(1 | 2).repeat($this)", vec![1, 2]),
        ("(1 | 2).repeat(iif($this < 3, $this + 1, {}))", vec![2, 3]),
        ("1.repeat(1)", vec![1]),
        ("1.repeat(1.combine(1.0))", vec![1]),
        ("1.repeat({})", vec![]),
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        let actual: Vec<_> = result
            .value
            .iter()
            .map(|value| value.as_integer().unwrap())
            .collect();
        assert_eq!(actual, expected, "{expression}");
    }
}

#[tokio::test]
async fn strict_casts_use_the_callers_context_in_every_evaluation_path() {
    use octofhir_fhirpath::{DebugLimits, core::error_code::FP0053};
    let engine = test_engine().await;
    for expression in ["(1 | 2).as(Integer)", "(1 | 2) as Integer"] {
        let plan = engine.compile_plan(expression).unwrap();
        let default = test_context();
        assert_eq!(
            engine
                .evaluate_plan(&plan, &default)
                .await
                .unwrap()
                .value
                .len(),
            2,
            "{expression}"
        );

        let strict = test_context();
        strict.enable_strict_type_casts();
        let error = engine.evaluate_plan(&plan, &strict).await.unwrap_err();
        assert_eq!(*error.error_code(), FP0053, "{expression}");
        let error = engine.evaluate_ast(plan.ast(), &strict).await.unwrap_err();
        assert_eq!(*error.error_code(), FP0053, "{expression}");
        let error = engine
            .evaluate_with_metadata(expression, &strict)
            .await
            .unwrap_err();
        assert_eq!(*error.error_code(), FP0053, "{expression}");
        let (result, _) = engine
            .evaluate_debug(expression, &strict, DebugLimits::default())
            .await;
        assert_eq!(*result.unwrap_err().error_code(), FP0053, "{expression}");
    }
}
