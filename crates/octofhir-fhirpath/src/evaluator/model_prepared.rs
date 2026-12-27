//! Prepared validation bridge for consumers of the fhir-model trait.
use super::{EvaluationContext, FhirPathEngine, plan::CompiledPlan};
use crate::core::{Collection, FhirPathValue, node::FhirNode, types::input_type_info};
use octofhir_fhir_model::{
    ExecutableExpression, JsonVariables, ModelError, NodeId, PreparedResource, Result,
};
use serde_json::Value;
use std::sync::{Arc, OnceLock};

struct State {
    owner: Arc<()>,
    context: Arc<EvaluationContext>,
    nodes: OnceLock<NodeIndex>,
    // FHIRSchema normally supplies only the source as %rootResource.
    // PreparedResource already owns it, so no second map is necessary.
    extra_bindings: Option<JsonVariables>,
}

fn only_source(variables: &JsonVariables, source: &Arc<Value>) -> bool {
    variables.len() == 1
        && variables
            .get("rootResource")
            .is_some_and(|value| Arc::ptr_eq(value, source))
}

struct NodeIndex {
    nodes: Vec<FhirNode>,
    // Only record transitions. Ordinary resources need no extra per-node data.
    owners: Vec<(usize, usize)>,
}

impl NodeIndex {
    fn owner(&self, index: usize) -> usize {
        let end = self.owners.partition_point(|&(start, _)| start <= index);
        self.owners[..end].last().map_or(0, |&(_, owner)| owner)
    }
}

impl State {
    fn node(&self, index: usize) -> &FhirNode {
        let Some(FhirPathValue::Resource(root, _, _)) = self.context.input_collection().first()
        else {
            unreachable!("prepared validation requires a JSON tree");
        };
        if index == 0 {
            return root;
        }
        // FhirNode conversion and PreparedResource assign the same preorder.
        // Root invariants can use the root directly before any element is visited.
        &self
            .nodes
            .get_or_init(|| {
                let mut nodes = Vec::new();
                let mut owners = Vec::new();
                let mut previous = 0;
                let mut stack = vec![(root, 0)];
                while let Some((node, owner)) = stack.pop() {
                    let index = nodes.len();
                    if owner != previous {
                        owners.push((index, owner));
                        previous = owner;
                    }
                    nodes.push(node.clone());
                    match node {
                        FhirNode::Array(values) => {
                            stack.extend(values.iter().rev().map(|child| (child, owner)))
                        }
                        FhirNode::Object(values) => {
                            // A constraint on Bundle.entry.resource belongs to
                            // the Bundle. Only its children enter the new scope.
                            let child_owner = if node["resourceType"].as_str().is_some() {
                                index
                            } else {
                                owner
                            };
                            stack.extend(values.iter().rev().map(|(_, child)| (child, child_owner)))
                        }
                        _ => {}
                    }
                }
                NodeIndex { nodes, owners }
            })
            .nodes[index]
    }
}

pub(super) async fn prepare(
    engine: &FhirPathEngine,
    source: Arc<Value>,
    variables: &JsonVariables,
) -> Result<Option<PreparedResource>> {
    let context = engine
        .prepare_context(source.clone(), None, variables)
        .await?;
    if !matches!(
        context.input_collection().first(),
        Some(FhirPathValue::Resource(..))
    ) {
        return Ok(None);
    }
    let extra_bindings = (!only_source(variables, &source)).then(|| variables.clone());
    Ok(Some(PreparedResource::new(
        source,
        Arc::new(State {
            owner: engine.plan_owner.clone(),
            context: Arc::new(context),
            nodes: OnceLock::new(),
            extra_bindings,
        }),
    )))
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn evaluate(
    engine: &FhirPathEngine,
    resource: &PreparedResource,
    id: NodeId,
    json: &Value,
    type_name: Option<&str>,
    variables: &JsonVariables,
    expressions: &[Arc<ExecutableExpression>],
) -> Result<Vec<Result<bool>>> {
    let state = resource
        .payload::<State>()
        .ok_or_else(|| ModelError::evaluation_error("Foreign prepared resource"))?;
    if !Arc::ptr_eq(&state.owner, &engine.plan_owner) || resource.node_id(json) != Some(id) {
        return Err(ModelError::evaluation_error(
            "Foreign prepared resource or node",
        ));
    }
    let node = state.node(id.index());
    state
        .context
        .ensure_current_schema()
        .map_err(|error| ModelError::evaluation_error(error.to_string()))?;
    let unchanged = match &state.extra_bindings {
        None => only_source(variables, resource.source()),
        Some(saved) => {
            saved.len() == variables.len()
                && saved.iter().all(|(name, value)| {
                    variables
                        .get(name)
                        .is_some_and(|other| Arc::ptr_eq(value, other))
                })
        }
    };
    if !unchanged {
        return Err(ModelError::evaluation_error(
            "Prepared variables changed; prepare a new resource",
        ));
    }
    // Root invariants use the prepared input and aliases unchanged. A typed
    // non-resource root still needs conversion, just like a nested scalar.
    let context = if id.index() == 0 && (type_name.is_none() || json.get("resourceType").is_some())
    {
        state.context.clone()
    } else {
        let input = match type_name {
            Some(name) if json.get("resourceType").is_none() => match json {
                Value::Object(_) => Collection::single(FhirPathValue::Resource(
                    node.clone(),
                    input_type_info(name),
                    None,
                )),
                Value::Array(_) => {
                    Collection::single(FhirPathValue::resource_from_node(node.clone()))
                }
                _ => Collection::typed_scalar(json, name),
            },
            _ => {
                let value = if let Some(name) = json.get("resourceType").and_then(Value::as_str)
                    && let Ok(Some(info)) = engine.get_model_provider().get_type(name).await
                {
                    FhirPathValue::Resource(node.clone(), Arc::new(info), None)
                } else {
                    FhirPathValue::resource_from_node(node.clone())
                };
                Collection::single(value)
            }
        };
        let mut root = None;
        let mut owner = None;
        if id.index() != 0
            && let Some(index) = state.nodes.get()
        {
            if !variables.contains_key("rootResource") && !variables.contains_key("%rootResource") {
                root = state.context.root_resource_value();
            }
            let containing = index.owner(id.index());
            if (containing != 0 || json.get("resourceType").is_some())
                && !variables.contains_key("resource")
                && !variables.contains_key("%resource")
            {
                owner = Some(FhirPathValue::resource_from_node(
                    index.nodes[containing].clone(),
                ));
            }
        }
        Arc::new(state.context.constraint_context(input, root, owner))
    };
    let mut results = Vec::with_capacity(expressions.len());
    let mut child: Option<EvaluationContext> = None;
    for expression in expressions {
        let Some(plan) = expression.payload::<CompiledPlan>() else {
            results.push(Err(ModelError::evaluation_error(
                "Foreign compiled expression",
            )));
            continue;
        };
        let scope = match &mut child {
            Some(scope) => {
                scope.reset_constraint_variables();
                scope
            }
            None => child.insert(context.clone().nest_shared()),
        };
        results.push(
            engine
                .evaluate_plan(plan, scope)
                .await
                .map(|result| result.is_constraint_satisfied())
                .map_err(|e| ModelError::evaluation_error(e.to_string())),
        );
    }
    state
        .context
        .ensure_current_schema()
        .map_err(|error| ModelError::evaluation_error(error.to_string()))?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use octofhir_fhir_model::FhirPathEvaluator;

    #[tokio::test]
    async fn prepared_root_checks_the_binding_name_and_allocation() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!({"resourceType":"Patient", "id":"p1"}));
        let vars = JsonVariables::from([("rootResource".into(), source.clone())]);
        let prepared = engine
            .prepare_resource(source.clone(), &vars)
            .await
            .unwrap()
            .unwrap();
        let id = prepared.node_id(&source).unwrap();
        let plans = [Arc::new(
            engine
                .compile_handle("%rootResource.id = 'p1'")
                .await
                .unwrap(),
        )];
        for changed in [
            JsonVariables::new(),
            JsonVariables::from([("resource".into(), source.clone())]),
            JsonVariables::from([("rootResource".into(), Arc::new((*source).clone()))]),
            JsonVariables::from([
                ("rootResource".into(), source.clone()),
                ("x".into(), source.clone()),
            ]),
        ] {
            let error = engine
                .evaluate_prepared_constraints(&prepared, id, &source, None, &changed, &plans)
                .await
                .unwrap_err();
            assert!(error.to_string().contains("Prepared variables changed"));
        }
        let result = engine
            .evaluate_prepared_constraints(&prepared, id, &source, None, &vars, &plans)
            .await
            .unwrap();
        assert!(result.into_iter().next().unwrap().unwrap());
    }

    #[tokio::test]
    async fn prepared_node_indices_follow_the_source_order() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!({
            "z": [{"child": true}, null],
            "a": "string",
            "m": {"n": 42},
        }));
        let prepared = engine
            .prepare_resource(source.clone(), &JsonVariables::new())
            .await
            .unwrap()
            .unwrap();
        let state = prepared.payload::<State>().unwrap();
        assert_eq!(state.node(0).to_json(), *source);
        assert!(state.nodes.get().is_none());
        for json in [
            &source["z"][0],
            &source["z"][1],
            &source["a"],
            &source["m"]["n"],
        ] {
            let id = prepared.node_id(json).unwrap();
            assert_eq!(state.node(id.index()).to_json(), *json);
        }
    }

    #[tokio::test]
    async fn reused_root_preserves_host_variables_and_isolates_each_invariant() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!({"resourceType":"Patient", "id":"p1"}));
        let mut vars = JsonVariables::new();
        vars.insert("rootResource".into(), source.clone());
        let prepared = engine
            .prepare_resource(source.clone(), &vars)
            .await
            .unwrap()
            .unwrap();
        let id = prepared.node_id(&source).unwrap();
        let mut plans = Vec::new();
        for expression in [
            "%rootResource.id = 'p1'",
            "%resource.id = 'p1'",
            "true.defineVariable('local', 1)",
            "true.defineVariable('local', 2)",
        ] {
            plans.push(Arc::new(engine.compile_handle(expression).await.unwrap()));
        }
        for _ in 0..2 {
            let results = engine
                .evaluate_prepared_constraints(&prepared, id, &source, None, &vars, &plans)
                .await
                .unwrap();
            assert_eq!(results.len(), plans.len());
            assert!(results.into_iter().all(|result| result.unwrap()));
        }
    }

    #[tokio::test]
    async fn prepared_root_matches_typed_batch_with_independent_expression_scopes() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!("2000-01-02"));
        let vars = JsonVariables::new();
        let prepared = engine
            .prepare_resource(source.clone(), &vars)
            .await
            .unwrap()
            .unwrap();
        let id = prepared.node_id(&source).unwrap();
        let expressions = [
            "$this is date",
            "$this = @2000-01-02",
            "true.defineVariable('local', 1)",
            "true.defineVariable('local', 2)",
        ];
        let mut plans = Vec::new();
        for expression in expressions {
            plans.push(Arc::new(engine.compile_handle(expression).await.unwrap()));
        }
        let expected = engine
            .evaluate_constraints_shared_context_typed(
                source.clone(),
                Some("date"),
                &vars,
                &expressions,
            )
            .await
            .unwrap();
        let actual = engine
            .evaluate_prepared_constraints(&prepared, id, &source, Some("date"), &vars, &plans)
            .await
            .unwrap();
        assert!(expected.into_iter().all(|result| result.unwrap()));
        assert!(actual.into_iter().all(|result| result.unwrap()));
    }

    /// An element-level invariant (StructureDefinition sdf-8a on `differential`) reads the
    /// resource the element is in through `%resource`, also inside lambdas; the element is
    /// carried as a `Resource` value but is not one.
    #[tokio::test]
    async fn resource_variable_is_the_containing_resource_at_element_level() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!({"resourceType":"StructureDefinition",
            "kind":"logical","type":"http://example.org/Flat",
            "differential":{"element":[{"path":"Flat"},{"path":"Flat.family"}]}}));
        let expressions = [
            "%resource.kind.exists() and %resource.element.exists().not()",
            "%context.element.count() = 2",
            "element.tail().all(%resource.kind.exists())",
            "(%resource.kind = 'logical' or element.first().path.startsWith(%resource.type)) and (element.tail().empty() or element.tail().all(path.startsWith(%resource.differential.element.first().path.replaceMatches('\\\\..*','')&'.')))",
        ];
        let mut plans = Vec::new();
        for expression in expressions {
            plans.push(Arc::new(engine.compile_handle(expression).await.unwrap()));
        }
        // Given by the host, or else the top-level resource.
        for vars in [
            JsonVariables::from([
                ("rootResource".into(), source.clone()),
                ("resource".into(), source.clone()),
            ]),
            JsonVariables::from([("rootResource".into(), source.clone())]),
        ] {
            let prepared = engine
                .prepare_resource(source.clone(), &vars)
                .await
                .unwrap()
                .unwrap();
            let node = source.pointer("/differential").unwrap();
            let id = prepared.node_id(node).unwrap();
            let results = engine
                .evaluate_prepared_constraints(&prepared, id, node, None, &vars, &plans)
                .await
                .unwrap();
            let failed: Vec<_> = expressions
                .iter()
                .zip(results)
                .filter(|(_, result)| !matches!(result, Ok(true)))
                .map(|(expression, result)| format!("{expression}: {result:?}"))
                .collect();
            assert!(failed.is_empty(), "{failed:#?}");
        }
    }

    #[tokio::test]
    async fn inferred_owner_never_leaks_into_sibling_batches() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!({
            "resourceType":"Bundle","id":"outer","identifier":{"value":"a"},
            "entry":[{"resource":{"resourceType":"Patient","id":"inner","name":[{"family":"X"}]}}]
        }));
        let vars = JsonVariables::from([("rootResource".into(), source.clone())]);
        let prepared = engine
            .prepare_resource(source.clone(), &vars)
            .await
            .unwrap()
            .unwrap();
        let nested = (
            "/entry/0/resource/name/0",
            "%resource.id = 'inner' and %context.family = 'X'",
        );
        let outer = (
            "/identifier",
            "%resource.id = 'outer' and %context.value = 'a'",
        );
        for (path, expression) in [nested, outer, outer, nested] {
            let node = source.pointer(path).unwrap();
            let id = prepared.node_id(node).unwrap();
            let mut plans = Vec::new();
            for rule in [expression, "%rootResource.id = 'outer'"] {
                plans.push(Arc::new(engine.compile_handle(rule).await.unwrap()));
            }
            let results = engine
                .evaluate_prepared_constraints(&prepared, id, node, None, &vars, &plans)
                .await
                .unwrap();
            assert!(
                matches!(results.as_slice(), [Ok(true), Ok(true)]),
                "{path}: {results:?}"
            );
        }
    }

    #[tokio::test]
    async fn changed_variables_and_foreign_plans_are_rejected_without_aborting_other_slots() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!({"resourceType":"Patient","id":"root"}));
        let vars = JsonVariables::from([("rootResource".into(), source.clone())]);
        let prepared = engine
            .prepare_resource(source.clone(), &vars)
            .await
            .unwrap()
            .unwrap();
        let id = prepared.node_id(&source).unwrap();
        let other = crate::testing::test_engine().await;
        let plans = vec![
            Arc::new(other.compile_handle("true").await.unwrap()),
            Arc::new(ExecutableExpression::new("true")),
            Arc::new(engine.compile_handle("true").await.unwrap()),
            Arc::new(engine.compile_handle("false").await.unwrap()),
        ];
        let results = engine
            .evaluate_prepared_constraints(&prepared, id, &source, None, &vars, &plans)
            .await
            .unwrap();
        assert!(results[0].is_err());
        assert!(results[1].is_err());
        assert!(matches!(results[2], Ok(true)));
        assert!(matches!(results[3], Ok(false)));
        // Equal JSON is not the same prepared variable allocation.
        let replaced = JsonVariables::from([("rootResource".into(), Arc::new((*source).clone()))]);
        for changed in [replaced, JsonVariables::new()] {
            assert!(
                engine
                    .evaluate_prepared_constraints(&prepared, id, &source, None, &changed, &plans,)
                    .await
                    .is_err()
            );
        }
    }

    #[tokio::test]
    async fn prepared_nodes_match_typed_batch_and_reject_foreign_handles() {
        let engine = crate::testing::test_engine().await;
        let source = Arc::new(serde_json::json!({"resourceType":"Patient","id":"root",
            "name":[{"family":"Smith"}],"birthDate":"2000-01-02"}));
        let vars = JsonVariables::from([("rootResource".into(), source.clone())]);
        let prepared = engine
            .prepare_resource(source.clone(), &vars)
            .await
            .unwrap()
            .unwrap();
        for (pointer, typ, expressions) in [
            (
                "/name/0",
                None,
                vec![
                    "family = 'Smith'",
                    "%context.family = 'Smith'",
                    "%rootResource.id = 'root'",
                ],
            ),
            (
                "/name/0",
                Some("HumanName"),
                vec!["$this is HumanName", "family = 'Smith'"],
            ),
            (
                "/name/0/family",
                Some("string"),
                vec!["$this is string", "$this = 'Smith'"],
            ),
            (
                "/birthDate",
                Some("date"),
                vec!["$this is date", "$this = @2000-01-02"],
            ),
        ] {
            let node = source.pointer(pointer).unwrap();
            let id = prepared.node_id(node).unwrap();
            let mut plans = Vec::new();
            for expression in &expressions {
                plans.push(Arc::new(engine.compile_handle(expression).await.unwrap()));
            }
            let expected = engine
                .evaluate_constraints_shared_context_typed(
                    Arc::new(node.clone()),
                    typ,
                    &vars,
                    &expressions,
                )
                .await
                .unwrap();
            let actual = engine
                .evaluate_prepared_constraints(&prepared, id, node, typ, &vars, &plans)
                .await
                .unwrap();
            assert!(expected.into_iter().all(|r| r.unwrap()));
            assert!(actual.into_iter().all(|r| r.unwrap()));
            let other = crate::testing::test_engine().await;
            assert!(
                other
                    .evaluate_prepared_constraints(&prepared, id, node, typ, &vars, &plans)
                    .await
                    .is_err()
            );
            assert!(
                engine
                    .evaluate_prepared_constraints(&prepared, id, &node.clone(), typ, &vars, &plans)
                    .await
                    .is_err()
            );
        }
    }
}
