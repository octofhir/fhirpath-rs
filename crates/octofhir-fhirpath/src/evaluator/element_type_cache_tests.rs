use super::element_type_cache::ElementTypeCache;
use super::{EvaluationContext, FhirPathEngine, create_function_registry};
use crate::core::{Collection, FhirPathValue};
use octofhir_fhir_model::{
    ElementInfo, EmptyModelProvider, FhirPathEvaluator, JsonVariables, ModelError, ModelProvider,
    Result, TypeInfo,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Duration;
use tokio::sync::Semaphore;

impl ElementTypeCache {
    async fn resolve(
        &self,
        provider: &(dyn ModelProvider + Send + Sync),
        parent: &TypeInfo,
        property: &str,
    ) -> Result<Option<Arc<TypeInfo>>> {
        self.resolve_at(self.generation(), provider, parent, property)
            .await
    }
}

#[derive(Debug)]
struct Provider {
    mode: AtomicUsize,
    calls: AtomicUsize,
    pause_element: AtomicBool,
    pause_type: AtomicBool,
    entered: Semaphore,
    resume: Semaphore,
}

impl Provider {
    fn new(mode: usize) -> Arc<Self> {
        Arc::new(Self {
            mode: AtomicUsize::new(mode),
            calls: AtomicUsize::new(0),
            pause_element: AtomicBool::new(false),
            pause_type: AtomicBool::new(false),
            entered: Semaphore::new(0),
            resume: Semaphore::new(0),
        })
    }

    async fn pause(&self, flag: &AtomicBool) {
        if flag.swap(false, Ordering::SeqCst) {
            self.entered.add_permits(1);
            self.resume.acquire().await.unwrap().forget();
        }
    }

    async fn wait_until_entered(&self) {
        tokio::time::timeout(Duration::from_secs(5), self.entered.acquire())
            .await
            .unwrap()
            .unwrap()
            .forget();
    }
}

#[async_trait::async_trait]
impl ModelProvider for Provider {
    async fn get_type(&self, name: &str) -> Result<Option<TypeInfo>> {
        let result = TypeInfo::new_complex(name);
        self.pause(&self.pause_type).await;
        Ok(Some(result))
    }

    async fn get_element_type(&self, parent: &TypeInfo, _: &str) -> Result<Option<TypeInfo>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mode = self.mode.load(Ordering::SeqCst);
        self.pause(&self.pause_element).await;
        match mode {
            0 => Ok(Some(TypeInfo::new_complex("string"))),
            1 => Ok(Some(TypeInfo::new_complex("uri"))),
            2 => Ok(None),
            4 => Ok(Some(TypeInfo::new_complex(
                match parent.type_name.as_str() {
                    "Observation" => "date",
                    "Organization" => "uri",
                    _ => "string",
                },
            ))),
            _ => Err(ModelError::evaluation_error("temporary provider failure")),
        }
    }

    fn of_type(&self, info: &TypeInfo, target: &str) -> Option<TypeInfo> {
        EmptyModelProvider.of_type(info, target)
    }
    fn get_element_names(&self, _: &TypeInfo) -> Vec<String> {
        vec!["value".into()]
    }
    async fn get_children_type(&self, _: &TypeInfo) -> Result<Option<TypeInfo>> {
        Ok(None)
    }
    async fn get_elements(&self, _: &str) -> Result<Vec<ElementInfo>> {
        Ok(vec![])
    }
    async fn get_resource_types(&self) -> Result<Vec<String>> {
        Ok(vec!["Patient".into()])
    }
    async fn get_complex_types(&self) -> Result<Vec<String>> {
        Ok(vec![])
    }
    async fn get_primitive_types(&self) -> Result<Vec<String>> {
        Ok(vec!["string".into(), "uri".into()])
    }
}

async fn engine(provider: Arc<Provider>) -> Arc<FhirPathEngine> {
    Arc::new(
        FhirPathEngine::new(Arc::new(create_function_registry()), provider)
            .await
            .unwrap(),
    )
}

fn source() -> Arc<serde_json::Value> {
    Arc::new(serde_json::json!({"resourceType":"Patient", "value":"https://example.org"}))
}

#[tokio::test]
async fn prepared_navigation_reuses_types_and_retries_provider_errors() {
    let provider = Provider::new(3);
    let engine = engine(provider.clone()).await;
    let source = source();
    let variables = JsonVariables::new();
    let resource = engine
        .prepare_resource(source.clone(), &variables)
        .await
        .unwrap()
        .unwrap();
    let node = resource.node_id(&source).unwrap();
    let plans = [Arc::new(
        engine.compile_handle("value.exists()").await.unwrap(),
    )];
    let evaluate = async || {
        engine
            .evaluate_prepared_constraints(&resource, node, &source, None, &variables, &plans)
            .await
    };
    assert!(evaluate().await.unwrap()[0].is_err());
    provider.mode.store(0, Ordering::SeqCst);
    for _ in 0..2 {
        assert!(evaluate().await.unwrap()[0].as_ref().unwrap());
    }
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    engine.clear_element_type_cache();
    assert!(evaluate().await.is_err());
    let resource = engine
        .prepare_resource(source.clone(), &variables)
        .await
        .unwrap()
        .unwrap();
    let result = engine
        .evaluate_prepared_constraints(
            &resource,
            resource.node_id(&source).unwrap(),
            &source,
            None,
            &variables,
            &plans,
        )
        .await
        .unwrap();
    assert!(result[0].as_ref().unwrap());
    assert_eq!(provider.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalidation_discards_inflight_success_absence_and_error_without_overwriting_new_hits() {
    for (mode, warm_new_generation) in [
        (0, true),
        (2, true),
        (3, true),
        (0, false),
        (2, false),
        (3, false),
    ] {
        let provider = Provider::new(mode);
        let cache = Arc::new(ElementTypeCache::default());
        provider.pause_element.store(true, Ordering::SeqCst);
        let pending = tokio::spawn({
            let provider = provider.clone();
            let cache = cache.clone();
            async move {
                cache
                    .resolve(
                        provider.as_ref(),
                        &TypeInfo::new_complex("Patient"),
                        "value",
                    )
                    .await
            }
        });
        provider.wait_until_entered().await;
        provider.mode.store(1, Ordering::SeqCst);
        cache.invalidate();
        // Exercise both a new waiter and an otherwise cold new generation.
        if warm_new_generation {
            assert_eq!(
                cache
                    .resolve(
                        provider.as_ref(),
                        &TypeInfo::new_complex("Patient"),
                        "value"
                    )
                    .await
                    .unwrap()
                    .unwrap()
                    .name
                    .as_deref(),
                Some("uri")
            );
        }
        provider.resume.add_permits(1);
        let error = tokio::time::timeout(Duration::from_secs(5), pending)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert!(error.to_string().contains("Schema cache invalidated"));
        assert_eq!(
            provider.calls.load(Ordering::SeqCst),
            if warm_new_generation { 2 } else { 1 }
        );
        assert_eq!(
            cache
                .resolve(
                    provider.as_ref(),
                    &TypeInfo::new_complex("Patient"),
                    "value"
                )
                .await
                .unwrap()
                .unwrap()
                .name
                .as_deref(),
            Some("uri")
        );
        assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    }
}

#[tokio::test]
async fn only_authoritative_absence_is_cached_and_legacy_constructor_stays_compatible() {
    for cache in [
        ElementTypeCache::default(),
        ElementTypeCache::legacy(Arc::new(papaya::HashMap::new())),
    ] {
        let provider = Provider::new(3);
        let parent = TypeInfo::new_complex("Patient");
        assert!(
            cache
                .resolve(provider.as_ref(), &parent, "value")
                .await
                .is_err()
        );
        provider.mode.store(2, Ordering::SeqCst);
        assert!(
            cache
                .resolve(provider.as_ref(), &parent, "value")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            cache
                .resolve(provider.as_ref(), &parent, "value")
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    }
    let raw = Arc::new(papaya::HashMap::new());
    raw.pin().insert(
        "Patient.value".into(),
        Some(Arc::new(TypeInfo::new_complex("uri"))),
    );
    let provider = Provider::new(0);
    let context = EvaluationContext::new_with_server_and_element_type_cache(
        Collection::empty(),
        provider.clone(),
        None,
        None,
        None,
        None,
        raw,
    );
    assert_eq!(
        context
            .cached_element_type(&TypeInfo::new_complex("Patient"), "value")
            .await
            .unwrap()
            .name
            .as_deref(),
        Some("uri")
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn cancellation_does_not_hold_the_publication_lock() {
    let provider = Provider::new(0);
    let cache = Arc::new(ElementTypeCache::default());
    provider.pause_element.store(true, Ordering::SeqCst);
    let pending = tokio::spawn({
        let provider = provider.clone();
        let cache = cache.clone();
        async move {
            cache
                .resolve(
                    provider.as_ref(),
                    &TypeInfo::new_complex("Patient"),
                    "value",
                )
                .await
        }
    });
    provider.wait_until_entered().await;
    // This also proves invalidation does not wait for provider I/O.
    cache.invalidate();
    pending.abort();
    assert!(pending.await.unwrap_err().is_cancelled());
    assert!(
        cache
            .resolve(
                provider.as_ref(),
                &TypeInfo::new_complex("Patient"),
                "value"
            )
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn invalidation_rejects_retained_contexts_sessions_and_resources_but_keeps_plans() {
    let provider = Provider::new(0);
    let engine = engine(provider.clone()).await;
    let source = source();
    let vars = JsonVariables::new();
    let context = engine
        .prepare_context(source.clone(), None, &vars)
        .await
        .unwrap();
    let session = engine.validation_session(source.clone()).await.unwrap();
    let resource = engine
        .prepare_resource(source.clone(), &vars)
        .await
        .unwrap()
        .unwrap();
    let plans = [Arc::new(
        engine
            .compile_handle("descendants().exists()")
            .await
            .unwrap(),
    )];
    let plan = engine.compile_plan("descendants()").unwrap();
    let ast = engine.compile_ast("descendants()").unwrap();
    let old = engine.evaluate_plan(&plan, &context).await.unwrap();
    assert_eq!(
        old.value.first().unwrap().type_info().name.as_deref(),
        Some("string")
    );
    assert!(
        context
            .cached_descendants(context.input_collection().first().unwrap())
            .is_some()
    );
    context.get_or_fetch_type_info("Patient").await.unwrap();
    provider.mode.store(1, Ordering::SeqCst);
    engine.clear_element_type_cache();
    assert!(
        context
            .cached_descendants(context.input_collection().first().unwrap())
            .is_none()
    );
    assert!(context.get_or_fetch_type_info("Patient").await.is_none());
    assert!(
        engine
            .evaluate_plan(&plan, &context)
            .await
            .unwrap_err()
            .to_string()
            .contains("prepare a new")
    );
    assert!(engine.evaluate_ast(&ast, &context).await.is_err());
    assert!(
        engine
            .evaluate_with_metadata("descendants()", &context)
            .await
            .is_err()
    );
    assert!(session.context_at("", None).await.is_err());
    assert!(
        engine
            .evaluate_prepared_constraints(
                &resource,
                resource.node_id(&source).unwrap(),
                &source,
                None,
                &vars,
                &plans
            )
            .await
            .is_err()
    );
    let fresh = engine
        .prepare_context(source.clone(), None, &vars)
        .await
        .unwrap();
    let result = engine.evaluate_plan(&plan, &fresh).await.unwrap();
    assert_eq!(
        result.value.first().unwrap().type_info().name.as_deref(),
        Some("uri")
    );
    let resource = engine
        .prepare_resource(source.clone(), &vars)
        .await
        .unwrap()
        .unwrap();
    assert!(
        engine
            .evaluate_prepared_constraints(
                &resource,
                resource.node_id(&source).unwrap(),
                &source,
                None,
                &vars,
                &plans
            )
            .await
            .unwrap()
            .remove(0)
            .unwrap()
    );
}

#[tokio::test]
async fn invalidation_during_evaluation_rejects_mixed_generation_results() {
    let provider = Provider::new(0);
    let engine = engine(provider.clone()).await;
    let context = engine
        .prepare_context(source(), None, &JsonVariables::new())
        .await
        .unwrap();
    provider.pause_element.store(true, Ordering::SeqCst);
    let pending = tokio::spawn({
        let engine = engine.clone();
        async move { engine.evaluate("descendants()", &context).await }
    });
    provider.wait_until_entered().await;
    provider.mode.store(1, Ordering::SeqCst);
    engine.clear_element_type_cache();
    provider.resume.add_permits(1);
    assert!(
        tokio::time::timeout(Duration::from_secs(5), pending)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
}

#[tokio::test]
async fn invalidation_during_root_preparation_cannot_label_old_types_as_current() {
    let provider = Provider::new(0);
    let engine = engine(provider.clone()).await;
    provider.pause_type.store(true, Ordering::SeqCst);
    let pending = tokio::spawn({
        let engine = engine.clone();
        async move {
            engine
                .prepare_context(source(), None, &JsonVariables::new())
                .await
        }
    });
    provider.wait_until_entered().await;
    engine.clear_element_type_cache();
    provider.resume.add_permits(1);
    assert!(
        tokio::time::timeout(Duration::from_secs(5), pending)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    assert!(
        engine
            .prepare_context(source(), None, &JsonVariables::new())
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn transient_element_error_does_not_poison_retained_descendants() {
    let provider = Provider::new(3);
    let engine = engine(provider.clone()).await;
    let context = engine
        .prepare_context(source(), None, &JsonVariables::new())
        .await
        .unwrap();
    let root = context.input_collection().first().unwrap();
    let old = engine.evaluate("descendants()", &context).await.unwrap();
    assert!(matches!(old.value.first(), Some(FhirPathValue::String(..))));
    assert!(context.cached_descendants(root).is_none());
    provider.mode.store(1, Ordering::SeqCst);
    let fresh = engine.evaluate("descendants()", &context).await.unwrap();
    assert_eq!(
        fresh.value.first().unwrap().type_info().name.as_deref(),
        Some("uri")
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    engine.evaluate("descendants()", &context).await.unwrap();
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn stale_parent_metadata_cannot_seed_a_new_generation() {
    let provider = Provider::new(0);
    let engine = engine(provider.clone()).await;
    let context = engine
        .prepare_context(source(), None, &JsonVariables::new())
        .await
        .unwrap();
    provider.mode.store(1, Ordering::SeqCst);
    engine.clear_element_type_cache();
    // No lookup was in flight: an old context starts navigating only after clear.
    assert!(
        context
            .cached_element_type(&TypeInfo::new_complex("Patient"), "value")
            .await
            .is_none()
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    let fresh = engine
        .prepare_context(source(), None, &JsonVariables::new())
        .await
        .unwrap();
    assert_eq!(
        fresh
            .cached_element_type(&TypeInfo::new_complex("Patient"), "value")
            .await
            .unwrap()
            .name
            .as_deref(),
        Some("uri")
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn prepared_context_navigation_retries_failures_and_respects_schema_changes() {
    let provider = Provider::new(3);
    let engine = engine(provider.clone()).await;
    let context = engine
        .prepare_context(source(), None, &JsonVariables::new())
        .await
        .unwrap();
    assert!(engine.evaluate("value", &context).await.is_err());
    provider.mode.store(0, Ordering::SeqCst);
    for _ in 0..2 {
        let projected = engine.evaluate("value", &context).await.unwrap();
        assert_eq!(
            projected.value.first().unwrap().type_info().name.as_deref(),
            Some("string")
        );
    }
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
    provider.mode.store(1, Ordering::SeqCst);
    engine.clear_element_type_cache();
    assert!(engine.evaluate("value", &context).await.is_err());
    let fresh = engine
        .prepare_context(source(), None, &JsonVariables::new())
        .await
        .unwrap();
    let projected = engine.evaluate("value", &fresh).await.unwrap();
    assert_eq!(
        projected.value.first().unwrap().type_info().name.as_deref(),
        Some("uri")
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn ordinary_contexts_still_consult_dynamic_providers() {
    let provider = Provider::new(0);
    let engine = engine(provider.clone()).await;
    let context = EvaluationContext::new(
        Collection::single(FhirPathValue::resource((*source()).clone())),
        provider.clone(),
        None,
        None,
        None,
    );
    for (mode, name) in [(0, "string"), (1, "uri")] {
        provider.mode.store(mode, Ordering::SeqCst);
        let projected = engine.evaluate("value", &context).await.unwrap();
        assert_eq!(
            projected.value.first().unwrap().type_info().name.as_deref(),
            Some(name)
        );
    }
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn prepared_last_lookup_distinguishes_properties_types_and_providers() {
    let provider = Provider::new(2);
    let engine = engine(provider.clone()).await;
    let context = engine
        .prepare_context(source(), None, &JsonVariables::new())
        .await
        .unwrap();
    let model: Arc<dyn ModelProvider + Send + Sync> = provider.clone();
    let parent = Arc::new(TypeInfo::new_complex("Patient"));
    let other = Arc::new(TypeInfo::new_complex("Observation"));
    for _ in 0..2 {
        assert!(
            context
                .navigation_element_type(&model, &parent, "value")
                .await
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    provider.mode.store(0, Ordering::SeqCst);
    assert!(
        context
            .navigation_element_type(&model, &parent, "other")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        context
            .navigation_element_type(&model, &other, "other")
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 3);
    let foreign: Arc<dyn ModelProvider + Send + Sync> = Provider::new(2);
    assert!(
        context
            .navigation_element_type(&foreign, &other, "other")
            .await
            .unwrap()
            .is_none()
    );
    engine.clear_element_type_cache();
    assert!(
        context
            .navigation_element_type(&model, &other, "other")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn sibling_lookups_are_local_to_one_projection_and_parent_type() {
    let provider = Provider::new(2);
    let engine = engine(provider.clone()).await;
    let patient = FhirPathValue::resource((*source()).clone());
    let observation = FhirPathValue::resource(serde_json::json!({
        "resourceType": "Observation", "value": "other"
    }));
    let context = EvaluationContext::new(
        Collection::from_values(vec![patient.clone(), patient, observation]),
        provider.clone(),
        None,
        None,
        None,
    );
    let missing = engine.evaluate("value", &context).await.unwrap().value;
    assert_eq!(missing.len(), 3);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 2);

    provider.mode.store(3, Ordering::SeqCst);
    assert!(engine.evaluate("value", &context).await.is_err());
    provider.mode.store(1, Ordering::SeqCst);
    let fresh = engine.evaluate("value", &context).await.unwrap().value;
    assert!(
        fresh
            .iter()
            .all(|v| v.type_info().name.as_deref() == Some("uri"))
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 5);
}

#[tokio::test]
async fn repeating_property_rechecks_temporal_conversion_when_parent_changes() {
    let provider = Provider::new(4);
    let engine = engine(provider.clone()).await;
    let record = |kind: &str| {
        FhirPathValue::resource(serde_json::json!({
            "resourceType": kind, "value": ["2025-03-10", "2025-03-11"]
        }))
    };
    let strings = record("Patient");
    let context = EvaluationContext::new(
        Collection::from_values(vec![
            strings.clone(),
            strings.clone(),
            record("Observation"),
            strings,
        ]),
        provider.clone(),
        None,
        None,
        None,
    );
    let projected = engine.evaluate("value", &context).await.unwrap().value;
    assert_eq!(projected.len(), 8);
    for (i, item) in projected.iter().enumerate() {
        if (4..6).contains(&i) {
            assert!(matches!(item, FhirPathValue::Date(..)), "{item:?}");
        } else {
            assert!(matches!(item, FhirPathValue::String(..)), "{item:?}");
        }
    }
    assert_eq!(provider.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn mixed_string_types_survive_indexing_and_materialization() {
    let provider = Provider::new(4);
    let engine = engine(provider.clone()).await;
    let record = |kind: &str| {
        FhirPathValue::resource(serde_json::json!({
            "resourceType": kind, "value": ["https://example.org/1", "https://example.org/2"],
            "_value": [null, {"extension": [{"url":"flag", "valueBoolean": true}]}]
        }))
    };
    let patient = record("Patient");
    let context = EvaluationContext::new(
        Collection::from_values(vec![patient.clone(), record("Organization"), patient]),
        provider,
        None,
        None,
        None,
    );
    let values = engine.evaluate("value", &context).await.unwrap().value;
    assert_eq!(values.len(), 6);
    for (index, expected) in ["string", "string", "uri", "uri", "string", "string"]
        .iter()
        .enumerate()
    {
        let selected = values.select_at(index);
        assert_eq!(selected[0].type_info().type_name, *expected);
        assert_eq!(selected[0].has_primitive_extensions(), index % 2 == 1);
    }
    let owned = values.into_vec();
    assert_eq!(owned[3].type_info().type_name, "uri");
    assert!(owned[3].has_primitive_extensions());
    assert_eq!(owned[5].type_info().type_name, "string");
}

#[tokio::test]
async fn indexed_navigation_resumes_after_a_pending_provider_lookup() {
    let provider = Provider::new(0);
    provider.pause_element.store(true, Ordering::SeqCst);
    let engine = engine(provider.clone()).await;
    let context = EvaluationContext::new(
        Collection::single(FhirPathValue::resource((*source()).clone())),
        provider.clone(),
        None,
        None,
        None,
    );
    let task = tokio::spawn(async move { engine.evaluate("value[0]", &context).await });
    provider.wait_until_entered().await;
    provider.resume.add_permits(1);
    let result = tokio::time::timeout(Duration::from_secs(5), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        result.value.to_json_value(),
        serde_json::json!("https://example.org")
    );
}
