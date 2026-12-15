//! FHIR-59883 is opt-in while the R5 and R6 suites expect unordered equivalence.
use octofhir_fhirpath::testing::{test_context, test_context_with_json, test_engine};

#[tokio::test]
async fn one_plan_supports_both_modes_across_scopes() {
    let engine = test_engine().await;
    let default = test_context();
    let ballot = test_context();
    let child = ballot.nest();
    ballot.enable_ordered_equivalence();
    for (expr, legacy, ordered) in [
        ("list(1,2,1) ~ list(1,1,2)", true, false),
        ("list(1,2) !~ list(2,1)", false, true),
        ("list(1,2).all(list($this,0) !~ list(0,$this))", false, true),
        ("list(1,2) ~ list(1,2,2)", false, false),
        ("list('a',1) ~ list('A',1.0)", true, true),
        ("{} ~ {}", true, true),
        ("{} !~ 1", true, true),
        ("list(1,2) = list(2,1)", false, false),
    ] {
        let plan = engine.compile_plan(expr).unwrap();
        for (ctx, expected) in [
            (&default, legacy),
            (&ballot, ordered),
            (&child, ordered),
            (&default, legacy),
        ] {
            let result = engine.evaluate_plan(&plan, ctx).await.expect(expr);
            assert_eq!(
                result.value.first().and_then(|v| v.as_boolean()),
                Some(expected),
                "{expr}"
            );
        }
    }
}

#[tokio::test]
async fn repeated_fields_are_ordered_but_object_keys_are_not() {
    let engine = test_engine().await;
    let ctx = test_context_with_json(
        r#"{"resourceType":"Patient","name":[{"family":"Smith","given":["A","B"]},{"given":["b","a"],"family":"Smith"},{"given":["a","b"],"family":"SMITH"}]}"#,
    );
    for ordered in [false, true] {
        if ordered {
            ctx.enable_ordered_equivalence();
        }
        for (expr, expected) in [
            ("name[0] ~ name[1]", !ordered),
            ("name[0] !~ name[1]", ordered),
            ("name[0] ~ name[2]", true),
        ] {
            let result = engine.evaluate(expr, &ctx).await.expect(expr);
            assert_eq!(
                result.value.first().and_then(|v| v.as_boolean()),
                Some(expected),
                "{expr}"
            );
        }
    }
}
