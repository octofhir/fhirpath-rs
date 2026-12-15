//! A dateTime element whose value is only a date (`2016-03-28`), which FHIR
//! allows, is still a dateTime (official isSemanticChecks tests on
//! observation-example).

use std::sync::Arc;

use octofhir_fhir_model::EmptyModelProvider;
use octofhir_fhirpath::{
    Collection, EvaluationContext, FhirPathEngine, FhirPathValue, create_function_registry,
};
use serde_json::{Value, json};

async fn evaluate(expression: &str) -> Vec<Value> {
    let observation = FhirPathValue::resource(json!({
        "resourceType": "Observation",
        "status": "final",
        "effectiveDateTime": "2016-03-28",
        "issued": "2016-03-28T10:10:10Z"
    }));
    let model = Arc::new(EmptyModelProvider);
    let context = EvaluationContext::new(
        Collection::single(observation),
        model.clone(),
        None,
        None,
        None,
    );
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .expect("engine creation");
    let result = engine
        .evaluate(expression, &context)
        .await
        .expect("evaluation");
    result.value.iter().map(|v| v.to_json_value()).collect()
}

#[tokio::test]
async fn a_date_only_datetime_is_a_datetime() {
    assert_eq!(
        evaluate("Observation.effective is dateTime").await,
        vec![json!(true)]
    );
    assert_eq!(
        evaluate("Observation.effective.type().name").await,
        vec![json!("dateTime")]
    );
    assert_eq!(
        evaluate("Observation.effective.ofType(dateTime)").await,
        vec![json!("2016-03-28")]
    );
}

#[tokio::test]
async fn it_orders_against_other_datetimes() {
    assert_eq!(
        evaluate("Observation.effective < @2016-03-29T").await,
        vec![json!(true)]
    );
}

#[tokio::test]
async fn a_date_compares_with_a_datetime_of_the_same_precision() {
    // A Date converts to a DateTime, so a date literal still equals a
    // date-only dateTime (`@2016-03-28T`, as a model reads `2016-03-28` in a
    // dateTime element).
    assert_eq!(evaluate("@2016-03-28 = @2016-03-28T").await, [json!(true)]);
    assert_eq!(evaluate("@2016-03-28T = @2016-03-28").await, [json!(true)]);
    assert_eq!(evaluate("@2016-03-28 = @2016-03-29T").await, [json!(false)]);
    assert_eq!(evaluate("@2016-03-28 ~ @2016-03-28T").await, [json!(true)]);
    assert_eq!(evaluate("@2016-03 = @2016-03T").await, [json!(true)]);
    // At different precisions `=` is empty and `~` is false (testEquality19,
    // testEquivalent16).
    let empty: Vec<Value> = vec![];
    assert_eq!(evaluate("@2012-04-15 = @2012-04-15T10:00:00").await, empty);
    assert_eq!(
        evaluate("@2012-04-15 ~ @2012-04-15T10:00:00").await,
        [json!(false)]
    );
    assert_eq!(evaluate("@2012-04 = @2012-04-15T").await, empty);
}

#[tokio::test]
async fn date_conversion_and_its_predicate_accept_the_same_strings() {
    for (input, expected) in [
        ("2024", "2024"),
        ("2024-02", "2024-02"),
        ("2024-02-29", "2024-02-29"),
        ("2024-02-29T23:30:00-05:00", "2024-02-29"),
        ("2024-03-01T00:15:11.050+02:00", "2024-03-01"),
        ("2024-02-29T12:30:00Z", "2024-02-29"),
    ] {
        assert_eq!(
            evaluate(&format!("'{input}'.toDate()")).await,
            [json!(expected)],
            "{input}"
        );
        assert_eq!(
            evaluate(&format!("'{input}'.convertsToDate()")).await,
            [json!(true)],
            "{input}"
        );
    }
    for input in [
        "2024-02-29T12:30",
        "2024-02-29T12:30Z",
        "2024-02-29T12:30:00",
        "2024-02-29T12:30:00+28:00",
        "2023-02-29T12:30:00Z",
    ] {
        assert!(
            evaluate(&format!("'{input}'.toDate()")).await.is_empty(),
            "{input}"
        );
        assert_eq!(
            evaluate(&format!("'{input}'.convertsToDate()")).await,
            [json!(false)],
            "{input}"
        );
    }
}

#[tokio::test]
async fn explicit_formats_and_typed_date_times_keep_their_semantics() {
    assert!(
        evaluate("'2024-02-29T12:30:00Z'.toDate('yyyy-MM-dd')")
            .await
            .is_empty()
    );
    assert_eq!(
        evaluate("'2024-02-29T12:30:00Z'.convertsToDate('yyyy-MM-dd')").await,
        [json!(false)]
    );
    assert_eq!(
        evaluate("'29/02/2024'.toDate('dd/MM/yyyy')").await,
        [json!("2024-02-29")]
    );
    assert_eq!(
        evaluate("@2024-02-29T12:30.toDate()").await,
        [json!("2024-02-29")]
    );
    assert_eq!(
        evaluate("'2024-02-29T12:30'.toDateTime().toDate()").await,
        [json!("2024-02-29")]
    );
}

#[tokio::test]
async fn ordering_promotes_dates_without_inventing_time_precision() {
    let mut failed = Vec::new();
    for (op, same, earlier, later) in [
        ("<", false, true, false),
        (">", false, false, true),
        ("<=", true, true, false),
        (">=", true, false, true),
    ] {
        for (left, right, expected) in [
            ("@2024-02", "@2024-02T", Some(same)),
            ("@2024-02T", "@2024-02", Some(same)),
            ("@2024-02", "@2024-03-01T12:00", Some(earlier)),
            ("@2024-03-01T12:00", "@2024-02", Some(later)),
            ("@2024-02-29", "@2024-02-29T12:00", None),
            ("@2024-02-29T12:00", "@2024-02-29", None),
            ("@2024", "@2024-02T", None),
        ] {
            let expr = format!("{left} {op} {right}");
            let result = evaluate(&expr).await;
            if result != expected.into_iter().map(Value::Bool).collect::<Vec<_>>() {
                failed.push(format!("{expr} produced {result:?}"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[tokio::test]
async fn mixed_date_equality_stops_at_the_first_known_difference() {
    for (date, datetime) in [("@2024", "@2025-01T"), ("@2024-02-29", "@2024-03-01T00:00")] {
        for (left, right) in [(date, datetime), (datetime, date)] {
            assert_eq!(evaluate(&format!("{left} = {right}")).await, [json!(false)]);
            assert_eq!(evaluate(&format!("{left} != {right}")).await, [json!(true)]);
        }
    }
    assert!(evaluate("@2024-01T != @2024").await.is_empty());
    assert!(evaluate("@2024 = @2024-01T").await.is_empty());
}
