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

#[tokio::test]
async fn exact_full_urls_resolve_without_logical_ids() {
    let urn = "urn:uuid:01c31a2f-321d-4c6e-8349-206af8a88088";
    let url = "https://records.example/Patient/123";
    let bundle = json!({"resourceType":"Bundle","type":"collection","entry":[
        {"resource":{"resourceType":"Observation","subject":{"reference":urn}}},
        {"resource":{"resourceType":"Observation","subject":{"reference":url}}},
        {"fullUrl":urn,"resource":{"resourceType":"Patient","active":true}},
        {"fullUrl":url,"resource":{"resourceType":"Patient","id":"123","active":false}}
    ]});
    let expressions = [
        "entry.resource.subject.resolve().count() = 2",
        "entry.resource.subject.first().resolve().where(active = true).exists()",
        "entry.resource.subject.last().resolve().where(active = false).exists()",
        "'Patient/123'.resolve().where(active = false).exists()",
        "'https://other.example/Patient/123'.resolve().empty()",
        "'urn:uuid:missing'.resolve().empty()",
    ];
    assert_eq!(
        invariants(bundle, &expressions).await,
        vec![true; expressions.len()]
    );
}

#[tokio::test]
async fn an_ambiguous_full_url_does_not_pick_the_last_version() {
    let bundle = json!({"resourceType":"Bundle","type":"history","entry":[
        {"fullUrl":"https://records.example/Patient/1","resource":{"resourceType":"Patient","id":"1","meta":{"versionId":"1"}}},
        {"fullUrl":"https://records.example/Patient/1","resource":{"resourceType":"Patient","id":"1","meta":{"versionId":"2"}}}
    ]});
    assert_eq!(
        invariants(
            bundle,
            &["'https://records.example/Patient/1'.resolve().empty()"]
        )
        .await,
        [true]
    );
}

#[tokio::test]
async fn history_references_require_one_exact_version() {
    let entry = |version: &str| {
        json!({
            "fullUrl":"https://records.example/Observation/ox",
            "resource":{"resourceType":"Observation","id":"ox","meta":{"versionId":version}}
        })
    };
    let document = json!({"resourceType":"Bundle","type":"document","entry":[
        {"resource":{"resourceType":"Composition","section":[{"entry":[
            {"reference":"Observation/ox/_history/1"},
            {"reference":"https://records.example/Observation/ox/_history/2"}
        ]}]}},
        entry("2"),entry("1")
    ]});
    let expressions = [
        "entry.first().resource.section.entry[0].resolve().meta.versionId.where($this = '1').exists()",
        "entry.first().resource.section.entry[1].resolve().meta.versionId.where($this = '2').exists()",
        "'Observation/ox'.resolve().empty()",
        "'Observation/ox/_history/3'.resolve().empty()",
        "'https://records.example/Observation/ox/_history/1'.resolve().exists()",
        "'https://other.example/Observation/ox/_history/1'.resolve().empty()",
    ];
    assert_eq!(
        invariants(document, &expressions).await,
        vec![true; expressions.len()]
    );
    let duplicate = json!({"resourceType":"Bundle","entry":[entry("1"),entry("1")]});
    assert_eq!(
        invariants(
            duplicate,
            &[
                "'Observation/ox/_history/1'.resolve().empty()",
                "'https://records.example/Observation/ox/_history/1'.resolve().empty()"
            ]
        )
        .await,
        [true, true]
    );
}

#[tokio::test]
async fn relative_references_use_their_own_entry_rest_base() {
    let source = |base: &str, reference: &str| {
        json!({
            "fullUrl":format!("{base}/Observation/ox"),
            "resource":{"resourceType":"Observation","id":"ox","subject":{"reference":reference}}
        })
    };
    let patient = |base: &str, active: bool| {
        json!({
            "fullUrl":format!("{base}/Patient/1"),
            "resource":{"resourceType":"Patient","id":"1","active":active,"meta":{"versionId":"2"}}
        })
    };
    let a = "https://records.example/fhir/a";
    let b = "https://records.example/fhir/b";
    let doc = json!({"resourceType":"Bundle","type":"collection","entry":[
        source(a,"Patient/1"), source(b,"Patient/1"), patient(b,false), patient(a,true)
    ]});
    let checks = [
        "entry.resource.subject.resolve().count() = 2",
        "entry.resource.subject.resolve().active[0].where($this = true).exists()",
        "entry.resource.subject.resolve().active[1].where($this = false).exists()",
        "'Patient/1'.resolve().empty()",
    ];
    assert_eq!(invariants(doc, &checks).await, vec![true; checks.len()]);
    let doc = json!({"resourceType":"Bundle","type":"collection","entry":[
        source(a,"Patient/1/_history/2"), source(b,"Patient/1/_history/2"), patient(b,false)
    ]});
    let checks = [
        "entry.resource.subject.first().resolve().empty()",
        "entry.resource.subject.last().resolve().where(active = false).exists()",
        "entry.resource.subject.resolve().count() = 1",
    ];
    assert_eq!(invariants(doc, &checks).await, vec![true; checks.len()]);
}

fn organization(id: &str) -> Value {
    json!({"resourceType":"Organization","id":id,"partOf":{"reference":"#"},
    "contained":[
        {"resourceType":"OrganizationAffiliation","id":"affiliate","organization":{"reference":"#"},
         "participatingOrganization":{"reference":"#agent"}},
        {"resourceType":"Organization","id":"agent"},
        {"resourceType":"HealthcareService","id":"service","providedBy":{"reference":"#"}}
    ]})
}

#[tokio::test]
async fn contained_back_references_resolve_only_to_their_owner() {
    let bundle = json!({"resourceType":"Bundle","type":"collection","entry":[
        {"resource":organization("one")},{"resource":organization("two")}
    ]});
    let expressions = [
        "entry.resource.contained.organization.resolve().count() = 2",
        "entry.resource.contained.organization.resolve().first().where(id = 'one').exists()",
        "entry.resource.contained.providedBy.resolve().last().where(id = 'two').exists()",
        "entry.resource.contained.participatingOrganization.resolve().count() = 2",
        "entry.resource.partOf.resolve().empty()",
        "'#'.resolve().empty()",
    ];
    assert_eq!(
        invariants(bundle, &expressions).await,
        vec![true; expressions.len()]
    );
}

#[tokio::test]
async fn standalone_contained_back_references_do_not_leak_to_unrelated_references() {
    let expressions = [
        "contained.organization.resolve().where(id = 'one').exists()",
        "contained.providedBy.resolve().where(id = 'one').exists()",
        "contained.participatingOrganization.resolve().where(id = 'agent').exists()",
        "partOf.resolve().empty()",
        "'#'.resolve().empty()",
    ];
    assert_eq!(
        invariants(organization("one"), &expressions).await,
        vec![true; expressions.len()]
    );
}

#[tokio::test]
async fn duplicate_contained_ids_do_not_choose_a_target_by_position() {
    let mut ambiguous = organization("ambiguous");
    ambiguous["contained"].as_array_mut().unwrap().push(json!({
        "resourceType":"Organization","id":"agent"
    }));
    let checks = [
        "contained.participatingOrganization.resolve().empty()",
        "contained.organization.resolve().where(id = 'ambiguous').exists()",
    ];
    let standalone = invariants(ambiguous.clone(), &checks).await;
    let bundle = json!({"resourceType":"Bundle","type":"collection","entry":[
        {"resource":ambiguous}, {"resource":organization("unique")}
    ]});
    let entries = invariants(
        bundle,
        &[
            "entry.first().resource.contained.participatingOrganization.resolve().empty()",
            "entry.last().resource.contained.participatingOrganization.resolve().exists()",
        ],
    )
    .await;
    assert_eq!((standalone, entries), (vec![true, true], vec![true, true]));
}
