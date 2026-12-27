//! Prepared resources. Cache entries own their original JSON allocation.
use super::{EvaluationContext, FhirPathEngine};
use crate::core::{
    Collection, FhirPathError, FhirPathValue, Result, node::FhirNode, types::input_type_info,
};
use std::sync::Arc;

pub(super) struct PreparedRoot {
    source: Arc<serde_json::Value>,
    value: FhirPathValue,
    weight: u32,
}

pub(super) struct PreparedRoots(moka::sync::Cache<usize, Arc<PreparedRoot>>);

impl Default for PreparedRoots {
    fn default() -> Self {
        Self(
            moka::sync::Cache::builder()
                .max_capacity(32 * 1024 * 1024)
                .weigher(|_: &usize, value: &Arc<PreparedRoot>| value.weight)
                .build(),
        )
    }
}

impl PreparedRoots {
    pub(super) fn value(&self, json: Arc<serde_json::Value>) -> FhirPathValue {
        let root = self.0.get_with(Arc::as_ptr(&json) as usize, || {
            let (node, estimated_size) = FhirNode::from_json_with_weight(&json);
            let value = FhirPathValue::resource_from_node(node);
            // The cache also retains the original serde tree. Capacity is an
            // accounting budget rather than an exact process RSS limit.
            let weight = estimated_size
                .saturating_mul(2)
                .saturating_add(256)
                .min(u32::MAX as usize) as u32;
            Arc::new(PreparedRoot {
                source: json.clone(),
                value,
                weight,
            })
        });
        // An entry owns the original Arc: it cannot be mutated in place or have
        // its address reused while cached. Check identity before returning data.
        assert!(Arc::ptr_eq(&root.source, &json));
        root.value.clone()
    }
}

/// One resource for an entire validation run. Node contexts share the immutable
/// root and per-resource caches. Never reuse a session for a different resource.
pub struct ValidationSession<'a> {
    engine: &'a FhirPathEngine,
    root: FhirPathValue,
    context: Arc<EvaluationContext>,
}

impl<'a> ValidationSession<'a> {
    pub(super) async fn new(
        engine: &'a FhirPathEngine,
        json: Arc<serde_json::Value>,
    ) -> Result<Self> {
        let context = engine
            .prepare_context(json, None, &Default::default())
            .await
            .map_err(|error| {
                FhirPathError::evaluation_error(crate::core::error_code::FP0054, error.to_string())
            })?;
        let root = context.input_collection().first().cloned().ok_or_else(|| {
            FhirPathError::evaluation_error(crate::core::error_code::FP0054, "Resource is empty")
        })?;
        context.set_variable("rootResource".into(), root.clone());
        Ok(Self {
            engine,
            root,
            context: Arc::new(context),
        })
    }

    /// Prepared root value. Clones share the same immutable tree.
    pub fn root(&self) -> &FhirPathValue {
        &self.root
    }

    /// Isolated node scope selected by JSON Pointer. Complex nodes share their
    /// original allocation; scalar typing follows the model evaluator interface.
    pub async fn context_at(
        &self,
        pointer: &str,
        type_name: Option<&str>,
    ) -> Result<EvaluationContext> {
        self.context.ensure_current_schema()?;
        let FhirPathValue::Resource(root, _, _) = &self.root else {
            unreachable!()
        };
        let node = root.pointer(pointer).ok_or_else(|| {
            FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                format!("Unknown resource pointer: {pointer}"),
            )
        })?;
        let collection = if pointer.is_empty() {
            Collection::single(self.root.clone())
        } else if node.is_object() {
            let declared = node
                .get("resourceType")
                .and_then(FhirNode::as_str)
                .or(type_name);
            let value = if let Some(name) = declared {
                let info = self
                    .engine
                    .get_model_provider()
                    .get_type(name)
                    .await
                    .ok()
                    .flatten()
                    .map(Arc::new)
                    .unwrap_or_else(|| input_type_info(name));
                FhirPathValue::Resource(node.clone(), info, None)
            } else {
                FhirPathValue::resource_from_node(node.clone())
            };
            Collection::single(value)
        } else if let Some(name) = type_name
            && !node.is_array()
        {
            match node.as_str() {
                Some(text) => Collection::typed_string(text, name),
                None => Collection::typed_scalar(&node.to_json(), name),
            }
        } else {
            Collection::from_json_typed_arc(
                Arc::new(node.to_json()),
                type_name,
                Some(self.engine.get_model_provider()),
            )
            .await?
        };
        let context = self.context.focused_child(collection, None, None);
        context.ensure_current_schema()?;
        Ok(context)
    }

    /// Evaluate a group of invariants. Each expression gets its own variable
    /// scope, so defineVariable bindings cannot leak to another invariant.
    pub async fn evaluate_constraints(
        &self,
        pointer: &str,
        type_name: Option<&str>,
        expressions: &[&str],
    ) -> Result<Vec<Result<bool>>> {
        let context = Arc::new(self.context_at(pointer, type_name).await?);
        let mut results = Vec::with_capacity(expressions.len());
        let mut child: Option<EvaluationContext> = None;
        for expression in expressions {
            let scope = match &mut child {
                Some(scope) => {
                    scope.reset_constraint_variables();
                    scope
                }
                None => child.insert(context.clone().nest_shared()),
            };
            results.push(
                self.engine
                    .evaluate(expression, scope)
                    .await
                    .map(|result| result.is_constraint_satisfied()),
            );
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn prepared_context_preserves_untyped_scalar_and_array_inputs() {
        let engine = crate::testing::test_engine().await;
        for input in [
            serde_json::json!(5),
            serde_json::json!([1, 2]),
            serde_json::json!(true),
            serde_json::json!("abc"),
            serde_json::Value::Null,
        ] {
            let input = Arc::new(input);
            // Preserve the model interface contract: untyped JSON is an opaque
            // resource. Primitive interpretation requires an explicit FHIR type.
            let expected = Collection::from_json_typed_arc(
                input.clone(),
                None,
                Some(engine.get_model_provider()),
            )
            .await
            .unwrap();
            let context = engine
                .prepare_context(input, None, &Default::default())
                .await
                .unwrap();
            assert_eq!(context.input_collection(), &expected);
        }
    }

    #[tokio::test]
    async fn session_scalar_types_match_direct_inputs() {
        use serde_json::json;
        let engine = crate::testing::test_engine().await;
        for (input, typ) in [
            (json!("Smith"), Some("string")),
            (json!("invalid-date"), Some("date")),
            (json!("2020-04-05T12:23:00Z"), Some("instant")),
            (json!(true), Some("boolean")),
            (json!(12.5), Some("decimal")),
            (json!(["Smith"]), Some("string")),
            (json!("Smith"), None),
        ] {
            let resource = Arc::new(json!({"resourceType":"Patient","field":input}));
            let session = engine.validation_session(resource).await.unwrap();
            let context = session.context_at("/field", typ).await.unwrap();
            let expected = Collection::from_json_typed_arc(
                Arc::new(input),
                typ,
                Some(engine.get_model_provider()),
            )
            .await
            .unwrap();
            assert_eq!(context.input_collection(), &expected);
            assert_eq!(
                context.input_collection().first().unwrap().type_info(),
                expected.first().unwrap().type_info()
            );
        }
    }

    #[tokio::test]
    async fn retained_field_contexts_and_constraint_scopes_are_independent() {
        let engine = crate::testing::test_engine().await;
        let resource = Arc::new(serde_json::json!({
            "resourceType":"Patient", "id":"p1", "name":[{"given":["Alice","Beth"]}]
        }));
        let session = engine.validation_session(resource).await.unwrap();
        let alice = session
            .context_at("/name/0/given/0", Some("string"))
            .await
            .unwrap();
        let beth = session
            .context_at("/name/0/given/1", Some("string"))
            .await
            .unwrap();
        assert_eq!(
            alice.get_variable("$this").unwrap().to_json_value(),
            "Alice"
        );
        assert_eq!(beth.get_variable("$this").unwrap().to_json_value(), "Beth");
        alice.set_this(FhirPathValue::string("overridden"));
        assert_eq!(beth.get_variable("$this").unwrap().to_json_value(), "Beth");
        let checks = session
            .evaluate_constraints(
                "/name/0/given/0",
                Some("string"),
                &[
                    "true.defineVariable('local', 1)",
                    "true.defineVariable('local', 2)",
                    "$this = 'Alice' and %rootResource.id = 'p1'",
                ],
            )
            .await
            .unwrap();
        assert_eq!(checks.len(), 3);
        assert!(checks.into_iter().all(|v| v.unwrap()));
    }

    #[tokio::test]
    async fn session_shares_tree_and_preserves_root_and_temporal_typing() {
        let engine = crate::testing::test_engine().await;
        let mut resource = Arc::new(serde_json::json!({
            "resourceType":"Patient","id":"one","name":[{"family":"Smith"}],"birthDate":"2000-01-02"
        }));
        let first = engine.prepared_value(resource.clone());
        let second = engine.prepared_value(resource.clone());
        let (FhirPathValue::Resource(a, _, _), FhirPathValue::Resource(b, _, _)) = (first, second)
        else {
            panic!()
        };
        assert_eq!(a.identity(), b.identity());
        let session = engine.validation_session(resource.clone()).await.unwrap();
        let context = session
            .context_at("/name/0", Some("HumanName"))
            .await
            .unwrap();
        let FhirPathValue::Resource(node, _, _) = context.input_collection().first().unwrap()
        else {
            panic!()
        };
        assert_eq!(node.identity(), a.pointer("/name/0").unwrap().identity());
        assert_eq!(
            engine
                .evaluate("%rootResource.id", &context)
                .await
                .unwrap()
                .value
                .to_json_value(),
            serde_json::json!("one")
        );
        let context = session
            .context_at("/birthDate", Some("date"))
            .await
            .unwrap();
        assert_eq!(
            engine
                .evaluate("$this is date", &context)
                .await
                .unwrap()
                .value
                .to_json_value(),
            serde_json::json!(true)
        );
        assert!(session.context_at("/missing", None).await.is_err());
        // Mutating the caller's Arc must produce a separate resource identity.
        Arc::make_mut(&mut resource)["id"] = serde_json::json!("two");
        let updated = engine.prepared_value(resource);
        assert_eq!(updated.to_json_value()["id"], "two");
        assert_eq!(session.root().to_json_value()["id"], "one");
    }
}
