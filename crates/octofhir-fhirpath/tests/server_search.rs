//! The FHIRPath boundary must preserve the caller's method and query exactly.
use std::sync::{Arc, Mutex};

use octofhir_fhir_model::{EmptyModelProvider, ModelError, Result, server::ServerProvider};
use octofhir_fhirpath::{
    Collection, EvaluationContext, FhirPathValue,
    core::error_code::{FP0105, FP0107},
    testing::test_engine,
};
use serde_json::{Value, json};

#[derive(Debug, Default)]
struct SearchServer {
    calls: Mutex<Vec<(bool, Value)>>,
    response: Mutex<Option<Result<Option<Value>>>>,
}

impl SearchServer {
    fn context(self: &Arc<Self>) -> EvaluationContext {
        EvaluationContext::new_with_server(
            Collection::empty(),
            Arc::new(EmptyModelProvider),
            None,
            None,
            None,
            Some(self.clone()),
        )
    }
}

#[async_trait::async_trait]
impl ServerProvider for SearchServer {
    async fn search(&self, post: bool, parameters: &Value) -> Result<Option<Value>> {
        self.calls.lock().unwrap().push((post, parameters.clone()));
        self.response
            .lock()
            .unwrap()
            .take()
            .expect("unexpected search")
    }
    fn base_url(&self) -> &str {
        "https://example.invalid/fhir"
    }
    async fn read(&self, _: &str, _: &str) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn create(&self, _: &Value) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn update(&self, _: &Value) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn delete(&self, _: &Value) -> Result<bool> {
        unreachable!()
    }
    async fn patch(&self, _: &Value) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn capabilities(&self, _: Option<&str>) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn validate(&self, _: &Value, _: &str, _: &Value) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn transform(&self, _: &Value, _: &Value) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn everything(&self, _: &str, _: &str, _: &Value) -> Result<Option<Value>> {
        unreachable!()
    }
    async fn apply(&self, _: &Value, _: &str, _: &Value) -> Result<Option<Value>> {
        unreachable!()
    }
}

#[tokio::test]
async fn forwards_boolean_and_search_parameters_without_reencoding() {
    let engine = test_engine().await;
    let server = Arc::new(SearchServer::default());
    let ctx = server.context();
    let query = "name=A%26B&name=C&phone=%2B555";
    let parameters = json!({"resourceType":"Parameters","parameter":[
        {"name":"name","valueString":"A&B"},
        {"name":"name","valueString":"C"}
    ]});
    ctx.set_variable("params".into(), FhirPathValue::resource(parameters.clone()));
    let bundle = json!({"resourceType":"Bundle","type":"searchset","total":0});
    for expression in [
        format!("%server.search(false, '{query}')"),
        "%server.search(true, %params)".into(),
    ] {
        *server.response.lock().unwrap() = Some(Ok(Some(bundle.clone())));
        let result = engine.evaluate(&expression, &ctx).await.unwrap();
        assert_eq!(result.value.to_json_value(), bundle);
    }
    assert_eq!(
        *server.calls.lock().unwrap(),
        vec![(false, json!(query)), (true, parameters)]
    );
}

#[tokio::test]
async fn invalid_methods_and_parameter_collections_never_trigger_a_search() {
    let engine = test_engine().await;
    let server = Arc::new(SearchServer::default());
    let ctx = server.context();
    ctx.set_variable(
        "patient".into(),
        FhirPathValue::resource(json!({"resourceType":"Patient"})),
    );
    for expression in [
        "%server.search('true', 'name=A')",
        "%server.search(true | false, 'name=A')",
        "%server.search(false, 'name=A' | 'name=B')",
        "%server.search(true, %patient)",
        "%server.search(true)",
    ] {
        assert!(
            engine.evaluate(expression, &ctx).await.is_err(),
            "{expression}"
        );
    }
    for expression in ["%server.search({}, 'name=A')", "%server.search(true, {})"] {
        assert!(
            engine
                .evaluate(expression, &ctx)
                .await
                .unwrap()
                .value
                .is_empty(),
            "{expression}"
        );
    }
    assert!(server.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn distinguishes_no_response_from_invalid_or_failed_requests() {
    let engine = test_engine().await;
    let server = Arc::new(SearchServer::default());
    let ctx = server.context();
    let expression = "%server.search(true, 'name=A')";
    *server.response.lock().unwrap() = Some(Ok(None));
    assert!(
        engine
            .evaluate(expression, &ctx)
            .await
            .unwrap()
            .value
            .is_empty()
    );
    *server.response.lock().unwrap() = Some(Ok(Some(json!({"resourceType":"Patient"}))));
    assert_eq!(
        *engine
            .evaluate(expression, &ctx)
            .await
            .unwrap_err()
            .error_code(),
        FP0107
    );
    *server.response.lock().unwrap() = Some(Err(ModelError::Generic {
        message: "sensitive-search-query".into(),
    }));
    let error = engine.evaluate(expression, &ctx).await.unwrap_err();
    assert_eq!(*error.error_code(), FP0105);
    assert!(!error.to_string().contains("sensitive-search-query"));
}
