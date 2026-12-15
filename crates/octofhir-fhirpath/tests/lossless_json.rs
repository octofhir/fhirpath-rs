//! Decimal input/output precision must not depend on serde_json/arbitrary_precision.
use octofhir_fhir_model::EmptyModelProvider;
use octofhir_fhirpath::core::node::FhirNode;
use octofhir_fhirpath::{Collection, EvaluationContext, FhirPathEngine, create_function_registry};
use std::sync::Arc;

async fn evaluate(expression: &str) -> Collection {
    let model = Arc::new(EmptyModelProvider);
    let input = Collection::from_json_str(r#"{"resourceType":"Observation","component":[{"valueDecimal":1.50},{"valueDecimal":0.10000000000000000001},{"valueDecimal":1.50e-3}],"valueQuantity":{"value":1.50,"system":"http://unitsofmeasure.org","code":"mg"}}"#, Some(model.clone())).await.unwrap();
    let context = EvaluationContext::new(input, model.clone(), None, None, None);
    FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap()
        .evaluate(expression, &context)
        .await
        .unwrap()
        .value
}

#[tokio::test]
async fn decimals_keep_scale_through_navigation_and_serialization() {
    let values = evaluate("component.value").await;
    assert_eq!(
        serde_json::to_string(&values).unwrap(),
        "[1.50,0.10000000000000000001,1.50e-3]"
    );
    assert_eq!(
        serde_json::to_string(&evaluate("component.value.select(precision())").await).unwrap(),
        "[2,20,5]"
    );
}

#[tokio::test]
async fn boundaries_and_quantity_values_use_the_source_precision() {
    assert_eq!(
        evaluate("component.first().value.lowBoundary() = 1.495")
            .await
            .first()
            .unwrap()
            .as_boolean(),
        Some(true)
    );
    assert_eq!(
        evaluate("valueQuantity.value.precision()")
            .await
            .first()
            .unwrap()
            .as_integer(),
        Some(2)
    );
    assert_eq!(
        serde_json::to_string(&evaluate("component.first().children()").await).unwrap(),
        "[1.50]"
    );
}

#[test]
fn input_nodes_roundtrip_and_reject_unrepresentable_decimals() {
    let node = FhirNode::parse_json(r#"{"n":1.50,"big":1234567890123456789012345678}"#).unwrap();
    assert_eq!(
        serde_json::to_string(&node).unwrap(),
        r#"{"n":1.50,"big":1234567890123456789012345678}"#
    );
    assert!(FhirNode::parse_json("0.1234567890123456789012345678901").is_err());
    assert!(FhirNode::parse_json("1e100").is_err());
    assert!(FhirNode::parse_json("1e-29").is_err());
    assert!(FhirNode::parse_json("0.1234567890123456789012345678901e-1").is_err());
    assert!(FhirNode::parse_json("[1,]").is_err());
}

#[test]
fn untagged_and_flattened_json_consumers_remain_compatible() {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Payload {
        Number(f64),
        Object {
            #[serde(flatten)]
            fields: std::collections::HashMap<String, serde_json::Value>,
        },
    }
    assert!(
        matches!(serde_json::from_str::<Payload>("1.50").unwrap(), Payload::Number(n) if n == 1.5)
    );
    assert!(
        matches!(serde_json::from_str::<Payload>(r#"{"n":1.50}"#).unwrap(), Payload::Object { fields } if fields["n"] == serde_json::json!(1.5))
    );
}

#[tokio::test]
async fn scientific_notation_keeps_negative_scale_and_resolves_without_rounding() {
    let model = Arc::new(EmptyModelProvider);
    let input = Collection::from_json_str(r#"{"resourceType":"Bundle","entry":[{"resource":{"resourceType":"Observation","id":"o","valueDecimal":9.5e2}},{"resource":{"resourceType":"DiagnosticReport","result":[{"reference":"Observation/o"}]}}]}"#, Some(model.clone())).await.unwrap();
    let context = EvaluationContext::new(input, model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    let expression = "entry.resource.result.resolve().value";
    for (suffix, expected) in [
        (".precision()", "[-1]"),
        (".lowBoundary() = 945", "[true]"),
        (".highBoundary() = 955", "[true]"),
    ] {
        let result = engine
            .evaluate(&format!("{expression}{suffix}"), &context)
            .await
            .unwrap();
        assert_eq!(serde_json::to_string(&result.value).unwrap(), expected);
    }
}

#[tokio::test]
async fn object_property_order_does_not_change_equality_or_distinctness() {
    let model = Arc::new(EmptyModelProvider);
    let input = Collection::from_json_str(r#"[{"a":1,"b":1.50},{"b":1.50,"a":1}]"#, None)
        .await
        .unwrap();
    assert_eq!(input[0], input[1]);
    let context = EvaluationContext::new(input, model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    assert_eq!(
        engine
            .evaluate("distinct().count()", &context)
            .await
            .unwrap()
            .value
            .first()
            .unwrap()
            .as_integer(),
        Some(1)
    );
}

#[test]
fn source_strings_containers_and_keys_follow_serde_json() {
    for source in [
        r#"  {"a": 1, "b" : [true, null, false, {}, []], "a": 2}  "#,
        r#"{"name":"Dvořák","quoted\"key":"text: [1, null, {}]","escaped":"\\\"\n\t\r"}"#,
        r#"[{"unicode\u0020key":"\ud83d\ude03"}, "привет", "\u0000", ""]"#,
        r#"{"int": -9223372036854775808, "unsigned":18446744073709551615}"#,
        " \n [null, \t true, \r\n false, [ ], { }] ",
        "true",
        r#""top-level string""#,
    ] {
        let value: serde_json::Value = serde_json::from_str(source).unwrap();
        let node = FhirNode::parse_json(source).unwrap();
        assert_eq!(node.to_json(), value, "{source}");
    }
    let node = FhirNode::parse_json(r#"{"v":1.50e-3, "other":0.0200, "v":2.500E+2}"#).unwrap();
    assert_eq!(
        serde_json::to_string(&node).unwrap(),
        r#"{"v":2.500E+2,"other":0.0200}"#
    );
}

#[test]
fn invalid_input_and_depth_are_rejected_without_losing_numeric_precision() {
    for source in [
        "",
        "null true",
        "01",
        "-.1",
        "[1 2]",
        "[1e]",
        "{bad}",
        r#"{"missing colon" 1}"#,
        r#"{"x":true,}"#,
        r#"["\udc00"]"#,
        r#"{"\ud800":true}"#,
        "\"line\nbreak\"",
        r#"[{"v":1e999999999}]"#,
        r#"[{"v":1e-999999999}]"#,
    ] {
        assert!(FhirNode::parse_json(source).is_err(), "{source}");
    }
    let nested = |depth| format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
    assert!(FhirNode::parse_json(&nested(128)).is_ok());
    assert!(FhirNode::parse_json(&nested(129)).is_err());
}

#[test]
fn repeated_field_names_share_storage_in_a_prepared_array() {
    let input = FhirNode::parse_json(r#"[{"code":"a"},{"code":"b"},{"code":"c"}]"#).unwrap();
    let rows = input.as_array().unwrap();
    let key = |index: usize| &rows[index].as_object().unwrap()[0].0;
    assert!(Arc::ptr_eq(key(1), key(2)));
    assert_eq!(rows[2].get("code").unwrap().as_str(), Some("c"));
}

#[test]
fn scientific_notation_limits_apply_after_shifting_the_decimal_point() {
    for (token, expected) in [
        ("0.00000000000000000000000000000120e30", "1.20"),
        ("-0.0000000000000000000000000000000000000007E+39", "-0.7"),
        ("0.01e30", "10000000000000000000000000000"),
        (
            "0.79228162514264337593543950335e29",
            "79228162514264337593543950335",
        ),
        ("0e999999999", "0"),
    ] {
        let node = FhirNode::parse_json(token).unwrap_or_else(|e| panic!("{token}: {e}"));
        assert_eq!(serde_json::to_string(&node).unwrap(), token);
        let FhirNode::Decimal(amount, _) = node else {
            panic!("{token}")
        };
        assert_eq!(amount.to_string(), expected, "{token}");
    }
    for token in [
        "0.79228162514264337593543950336e29",
        "0.1e30",
        "1.0e-28",
        "1e2147483647",
        "1e-2147483648",
    ] {
        assert!(FhirNode::parse_json(token).is_err(), "{token}");
    }
}

#[tokio::test]
async fn shifted_source_precision_survives_navigation_and_boundaries() {
    let model = Arc::new(EmptyModelProvider);
    let input = Collection::from_json_str(
        r#"{"resourceType":"Observation","valueDecimal":0.00000000000000000000000000000120e30,"component":[{"valueDecimal":0.0000000000000000000000000000095e33},{"valueDecimal":0e999999999}]}"#,
        Some(model.clone()),
    ).await.unwrap();
    let context = EvaluationContext::new(input, model.clone(), None, None, None);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model)
        .await
        .unwrap();
    for expression in [
        "value.precision() = 2",
        "value.lowBoundary() = 1.195",
        "component.first().value.precision() = -2",
        "component.first().value.highBoundary() = 9550",
        "component.last().value.precision() = -999999999",
        "component.last().value.highBoundary().empty()",
    ] {
        let result = engine.evaluate(expression, &context).await.unwrap();
        assert_eq!(
            result.value.first().and_then(|v| v.as_boolean()),
            Some(true),
            "{expression}"
        );
    }
}
