//! Fragment references belong to the containing resource, even when a
//! constraint starts at the Bundle. See HL7 validator/bundle-resolve-deep.
use octofhir_fhir_model::{EmptyModelProvider, FhirPathEvaluator};
use octofhir_fhirpath::{FhirPathEngine, create_function_registry};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};

async fn invariants(bundle: Value, expressions: &[&str]) -> Vec<bool> {
    let engine = FhirPathEngine::new(
        Arc::new(create_function_registry()),
        Arc::new(EmptyModelProvider),
    )
    .await
    .unwrap();
    engine
        .evaluate_constraints_shared_context(Arc::new(bundle), &HashMap::new(), expressions)
        .await
        .unwrap()
        .into_iter()
        .map(|v| v.unwrap())
        .collect()
}

fn observation(status: &str) -> Value {
    json!({"resource":{"resourceType":"Observation","device":{"reference":"#local"},
        "contained":[{"resourceType":"Device","id":"local","status":status}]}})
}

#[tokio::test]
async fn bundle_invariant_resolves_devices_in_their_own_entries() {
    let bundle = json!({"resourceType":"Bundle","type":"collection",
        "entry":[observation("active"),observation("inactive")]});
    let expressions = [
        "entry.resource.ofType(Observation).all(device.resolve().exists())",
        "entry.resource.device.resolve().status.count() = 2",
        "entry.resource.device.resolve().status[0].where($this = 'active').exists()",
        "entry.resource.device.resolve().status[1].where($this = 'inactive').exists()",
        "entry.resource.last().device.resolve().where(status = 'inactive').exists()",
    ];
    assert_eq!(
        invariants(bundle, &expressions).await,
        vec![true; expressions.len()]
    );
}

#[tokio::test]
async fn a_missing_fragment_cannot_borrow_a_neighbours_target() {
    let mut missing = observation("inactive");
    missing["resource"]
        .as_object_mut()
        .unwrap()
        .remove("contained");
    let bundle = json!({"resourceType":"Bundle","type":"collection",
        "entry":[observation("active"),missing]});
    let expressions = [
        "entry.resource.ofType(Observation).all(device.resolve().exists())",
        "entry.resource.first().device.resolve().exists()",
        "entry.resource.last().device.resolve().empty()",
        "entry.resource.device.resolve().count() = 1",
    ];
    assert_eq!(
        invariants(bundle, &expressions).await,
        [false, true, true, true]
    );
}
