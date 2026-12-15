//! The FHIRPath focus, containing resource and root resource are independent.
//! The HL7 R4 bundle-invariant and contained-invariant profiles constrain
//! both a nested resource and its child elements.
use octofhir_fhir_model::{EmptyModelProvider, FhirPathEvaluator, JsonVariables};
use octofhir_fhirpath::{FhirPathEngine, create_function_registry};
use serde_json::{Value, json};
use std::sync::Arc;

async fn engine() -> FhirPathEngine {
    FhirPathEngine::new(
        Arc::new(create_function_registry()),
        Arc::new(EmptyModelProvider),
    )
    .await
    .unwrap()
}

const ENTRY: &str = "%context.type().name = 'Patient' and %resource.type().name = 'Bundle' and %rootResource.type().name = 'Bundle'";

#[tokio::test]
async fn explicit_owner_is_visible_even_when_the_focus_is_a_resource() {
    let engine = engine().await;
    let focus = Arc::new(json!({"resourceType":"Patient","name":[{"family":"Example"}]}));
    let owner = Arc::new(
        json!({"resourceType":"Bundle","type":"collection","entry":[{"resource":*focus}]}),
    );
    let vars = JsonVariables::from([
        ("resource".into(), owner.clone()),
        ("rootResource".into(), owner),
    ]);
    let checks = [
        ENTRY,
        "name.all(%resource.type().name = 'Bundle')",
        "%resource.entry.exists()",
    ];
    let results = engine
        .evaluate_constraints_shared_context(focus.clone(), &vars, &checks)
        .await
        .unwrap();
    for (check, result) in checks.iter().zip(results) {
        assert!(result.unwrap(), "{check}");
    }
    let result = engine
        .evaluate_constraints_shared_context(
            focus,
            &JsonVariables::new(),
            &["%resource.name.exists()"],
        )
        .await
        .unwrap();
    assert!(matches!(result.as_slice(), [Ok(true)]));
}

async fn check_tree(source: Value, cases: &[(&str, &str, &str)]) {
    let engine = engine().await;
    let source = Arc::new(source);
    let variables = JsonVariables::from([("rootResource".into(), source.clone())]);
    let prepared = engine
        .prepare_resource(source.clone(), &variables)
        .await
        .unwrap()
        .unwrap();
    let mut failed = Vec::new();
    for &(path, ty, expression) in cases {
        let node = source.pointer(path).unwrap();
        let plans = [Arc::new(engine.compile_handle(expression).await.unwrap())];
        let results = engine
            .evaluate_prepared_constraints(
                &prepared,
                prepared.node_id(node).unwrap(),
                node,
                Some(ty),
                &variables,
                &plans,
            )
            .await
            .unwrap();
        if !matches!(results.as_slice(), [Ok(true)]) {
            failed.push(format!("{path}: {expression} => {results:?}"));
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

#[tokio::test]
async fn a_prepared_bundle_constraint_uses_the_owner_until_it_enters_the_entry() {
    let source = json!({"resourceType":"Bundle","type":"collection","entry":[
        {"resource":{"resourceType":"Patient","name":[{"family":"First"}]}},
        {"resource":{"resourceType":"Patient","name":[{"family":"Second"}]}}
    ]});
    check_tree(
        source,
        &[
            ("/entry/0/resource", "Patient", ENTRY),
            ("/entry/0/resource/name/0", "HumanName", "%resource.name.family.where($this = 'First').exists() and %rootResource.entry.count() = 2"),
            ("/entry/1/resource", "Patient", ENTRY),
            ("/entry/1/resource/name/0", "HumanName", "%resource.name.family.where($this = 'Second').exists()"),
        ],
    ).await;
}

#[tokio::test]
async fn a_contained_resource_owns_its_children_but_not_its_siblings() {
    let source = json!({"resourceType":"Patient","contained":[
        {"resourceType":"Practitioner","id":"p1","name":[{"text":"Example"}]}
    ],"generalPractitioner":[{"reference":"#p1"}]});
    check_tree(
        source,
        &[
            ("/contained/0", "Practitioner", "%context.type().name = 'Practitioner' and %resource.type().name = 'Patient' and %rootResource.type().name = 'Patient'"),
            ("/contained/0/name/0", "HumanName", "%context.type().name = 'HumanName' and %resource.type().name = 'Practitioner' and %rootResource.type().name = 'Patient'"),
            ("/generalPractitioner/0", "Reference", "%context.type().name = 'Reference' and %resource.type().name = 'Patient' and %rootResource.type().name = 'Patient'"),
        ],
    ).await;
}

#[tokio::test]
async fn prepared_fragment_results_do_not_cross_entry_boundaries() {
    let entry = |status: &str| {
        json!({"resource":{
            "resourceType":"Observation","device":{"reference":"#same"},
            "contained":[{"resourceType":"Device","id":"same","status":status}]
        }})
    };
    let source = json!({"resourceType":"Bundle","type":"collection","entry":[entry("active"),entry("inactive")]});
    check_tree(
        source,
        &[
            (
                "/entry/0/resource",
                "Observation",
                "device.resolve().where(status = 'active').exists()",
            ),
            (
                "/entry/1/resource",
                "Observation",
                "device.resolve().where(status = 'inactive').exists()",
            ),
            (
                "/entry/0/resource/device",
                "Reference",
                "$this.resolve().where(status = 'active').exists()",
            ),
            (
                "/entry/1/resource/device",
                "Reference",
                "$this.resolve().where(status = 'inactive').exists()",
            ),
        ],
    )
    .await;
}

#[tokio::test]
async fn prepared_host_bindings_take_precedence_over_inferred_owners() {
    let engine = engine().await;
    let source = Arc::new(
        json!({"resourceType":"Patient","contained":[{"resourceType":"Practitioner","name":[{"family":"Smith"}]}]}),
    );
    let variables = JsonVariables::from([
        (
            "resource".into(),
            Arc::new(json!({"resourceType":"Encounter"})),
        ),
        (
            "rootResource".into(),
            Arc::new(json!({"resourceType":"Bundle"})),
        ),
    ]);
    let prepared = engine
        .prepare_resource(source.clone(), &variables)
        .await
        .unwrap()
        .unwrap();
    let expression = concat!(
        "%resource.type().where(name = 'Encounter').exists() and ",
        "%rootResource.type().where(name = 'Bundle').exists()"
    );
    let plan = Arc::new(engine.compile_handle(expression).await.unwrap());
    for path in ["/contained/0", "/contained/0/name/0"] {
        let node = source.pointer(path).unwrap();
        let results = engine
            .evaluate_prepared_constraints(
                &prepared,
                prepared.node_id(node).unwrap(),
                node,
                None,
                &variables,
                std::slice::from_ref(&plan),
            )
            .await
            .unwrap();
        assert!(
            matches!(results.as_slice(), [Ok(true)]),
            "{path}: {results:?}"
        );
    }
}

#[tokio::test]
async fn standalone_fragments_resolve_from_the_reference_focus_and_its_siblings() {
    let source = json!({
        "resourceType":"Organization","id":"container","partOf":{"reference":"#agent"},
        "contained":[
            {"resourceType":"OrganizationAffiliation","id":"affiliation",
             "organization":{"reference":"#"},"participatingOrganization":{"reference":"#agent"}},
            {"resourceType":"Organization","id":"agent"}
        ]
    });
    check_tree(
        source,
        &[
            (
                "/contained/0/participatingOrganization",
                "Reference",
                "$this.resolve().where(id = 'agent').exists()",
            ),
            (
                "/contained/0",
                "OrganizationAffiliation",
                "participatingOrganization.resolve().where(id = 'agent').exists()",
            ),
            (
                "/contained/0/organization",
                "Reference",
                "$this.resolve().where(id = 'container').exists()",
            ),
            (
                "/partOf",
                "Reference",
                "$this.resolve().where(id = 'agent').exists()",
            ),
        ],
    )
    .await;
}

#[tokio::test]
async fn contained_references_can_target_the_exact_host_version() {
    let source = json!({
        "resourceType":"Patient","id":"p","meta":{"versionId":"2"},
        "contained":[
            {"resourceType":"RelatedPerson","id":"one","patient":{"reference":"Patient/p"}},
            {"resourceType":"RelatedPerson","id":"two","patient":{"reference":"Patient/p/_history/2"}},
            {"resourceType":"RelatedPerson","id":"three","patient":{"reference":"Patient/p/_history/1"}},
            {"resourceType":"RelatedPerson","id":"four","patient":{"reference":"Patient/p/_history/2/extra"}}
        ]
    });
    let matched = "$this.resolve().where(id = 'p').exists()";
    let missed = "$this.resolve().empty()";
    check_tree(
        source,
        &[
            ("/contained/0/patient", "Reference", matched),
            ("/contained/1/patient", "Reference", matched),
            ("/contained/2/patient", "Reference", missed),
            ("/contained/3/patient", "Reference", missed),
            (
                "",
                "Patient",
                "contained[1].patient.resolve().where(id = 'p').exists()",
            ),
        ],
    )
    .await;
}
