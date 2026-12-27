//! Simple evaluation context for FHIRPath
//!
//! This module provides a simplified evaluation context with proper variable scoping using
//! parent chain pattern for variable scoping.

use papaya::HashMap as LockFreeHashMap;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::{
    Arc, LazyLock, OnceLock,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use super::debug_trace::DebugRecorder;
use super::element_type_cache::ElementTypeCache;

use crate::core::model_provider::TypeInfo;
use crate::core::trace::SharedTraceProvider;
use crate::core::{Collection, FhirPathValue, ModelProvider};
use octofhir_fhir_model::{ServerProvider, TerminologyProvider, ValidationProvider};

/// Cached base environment variables (sct, loinc, ucum, vs-*, ext-*).
/// Built once via LazyLock, shared across all EvaluationContext instances.
static BASE_ENV_VARIABLES: LazyLock<Arc<LockFreeHashMap<String, FhirPathValue>>> =
    LazyLock::new(|| {
        let env_vars = crate::evaluator::environment_variables::EnvironmentVariables::new();
        let map = LockFreeHashMap::new();

        {
            let guard = map.pin();

            // Standard FHIR environment variables
            if let Some(sct_url) = env_vars.sct_url {
                guard.insert("sct".to_string(), FhirPathValue::string(sct_url));
            }
            if let Some(loinc_url) = env_vars.loinc_url {
                guard.insert("loinc".to_string(), FhirPathValue::string(loinc_url));
            }

            // Value set variables (%vs-*)
            for (name, url) in env_vars.value_sets {
                guard.insert(format!("vs-{name}"), FhirPathValue::string(url));
            }

            // Extension variables (%ext-*)
            for (name, url) in env_vars.extensions {
                guard.insert(format!("ext-{name}"), FhirPathValue::string(url));
            }

            // Custom variables (strip % prefix)
            for (key, value) in env_vars.custom_variables {
                let var_name = if let Some(stripped) = key.strip_prefix('%') {
                    stripped.to_string()
                } else {
                    key
                };
                guard.insert(var_name, value);
            }
        }

        Arc::new(map)
    });

/// Repeating siblings often project the same property from the same shared
/// parent type. Keep one entry per prepared context to avoid hashing the full
/// TypeInfo on each item. The engine cache remains authoritative on a miss.
#[derive(Default)]
struct LastNavigation {
    parent: Option<Arc<TypeInfo>>,
    property: String,
    value: Option<Arc<TypeInfo>>,
}

// Each papaya map owns a reclamation domain. Most expressions need only
// a subset of these caches. Keep initialization local to this context tree.
type LazyMap<K, V> = LazyLock<Arc<LockFreeHashMap<K, V>>>;

/// Shared state that is identical across all child/nested contexts created
/// from the same root. Consolidating these behind a single Arc reduces clone
/// cost from ~12 Arc increments to ~5.
struct SharedContextState {
    model_provider: Arc<dyn ModelProvider + Send + Sync>,
    terminology_provider: Option<Arc<dyn TerminologyProvider>>,
    validation_provider: Option<Arc<dyn ValidationProvider>>,
    server_provider: Option<Arc<dyn ServerProvider>>,
    trace_provider: Option<SharedTraceProvider>,
    /// Set for a traced evaluation; see [`super::debug_trace`].
    debug: OnceLock<Arc<DebugRecorder>>,
    resolution_cache: LazyMap<String, Arc<serde_json::Value>>,
    resolved_nodes: LazyMap<String, crate::core::node::FhirNode>,
    type_info_cache: LazyMap<String, Arc<TypeInfo>>,
    descendants_cache: LazyMap<DescendantsKey, DescendantsEntry>,
    element_type_cache: Arc<ElementTypeCache>,
    schema_generation: u64,
    schema_lookup_failed: AtomicBool,
    last_navigation: OnceLock<RwLock<LastNavigation>>,
    server_registry: LazyMap<String, Arc<dyn ServerProvider>>,
    base_env_variables: Arc<LockFreeHashMap<String, FhirPathValue>>,
    /// Record where navigated values sit (for `pathname()`); off until an expression
    /// that calls `pathname` runs, as it costs an allocation per navigated value.
    track_paths: AtomicBool,
    strict_type_casts: AtomicBool,
    ordered_equivalence: AtomicBool,
    max_collection_items: AtomicUsize,
    max_string_bytes: AtomicUsize,
}

/// Snapshot settings once per loop or evaluation stack, outside hot paths.
#[derive(Clone, Copy)]
pub(crate) struct ValueLimits {
    pub(crate) items: usize,
    pub(crate) string_bytes: usize,
}

impl ValueLimits {
    #[inline]
    pub(crate) fn is_enabled(self) -> bool {
        self.items != usize::MAX || self.string_bytes != usize::MAX
    }

    #[inline]
    pub(crate) fn check(self, size: usize) -> crate::core::Result<()> {
        if size > self.items {
            return Err(crate::core::FhirPathError::evaluation_error(
                crate::core::error_code::FP0064,
                format!(
                    "Collection of {size} items exceeds the configured limit of {}",
                    self.items
                ),
            ));
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn check_values(self, values: &Collection) -> crate::core::Result<()> {
        self.check(values.len())?;
        if self.string_bytes != usize::MAX
            && let Some(size) = values.string_over_limit(self.string_bytes)
        {
            check_string_size(size, self.string_bytes)?;
        }
        Ok(())
    }
}

#[inline]
pub(crate) fn check_string_size(size: usize, max: usize) -> crate::core::Result<()> {
    if size > max {
        return Err(crate::core::FhirPathError::evaluation_error(
            crate::core::error_code::FP0065,
            format!("String exceeds the configured limit of {max} UTF-8 bytes"),
        ));
    }
    Ok(())
}

/// Key for [`SharedContextState::descendants_cache`]: node allocation address plus
/// the type it was navigated as. The type is part of the key because the same JSON
/// subtree yields differently-typed children depending on the element it came from.
type DescendantsKey = (usize, Arc<str>);

/// Memoized `descendants()` output.
///
/// `_root` is the node the traversal started from, kept alive purely so its
/// allocation address stays reserved — see [`crate::core::node::FhirNode::identity`].
#[derive(Clone)]
struct DescendantsEntry {
    _root: FhirPathValue,
    values: Arc<Vec<FhirPathValue>>,
}

/// Pre-evaluated results for loop-invariant subexpressions of a lambda argument.
///
/// Produced by [`crate::evaluator::lambda_hoisting`] when a lambda function is about
/// to iterate, and inherited by every child context created during that iteration.
///
/// Entries are keyed by the *address* of the AST node. That is sound only because
/// the scope is owned by the lambda call frame: the argument AST it points into
/// outlives the scope, so no address it holds can be recycled while lookups can
/// still reach it. Nested lambdas push a new scope whose `parent` keeps the outer
/// one reachable.
pub struct HoistScope {
    entries: std::collections::HashMap<usize, Collection>,
    parent: Option<Arc<HoistScope>>,
}

impl HoistScope {
    /// Build a scope from `(node address, value)` pairs, nested inside `parent`.
    pub fn new(
        entries: std::collections::HashMap<usize, Collection>,
        parent: Option<Arc<HoistScope>>,
    ) -> Self {
        Self { entries, parent }
    }

    fn lookup(&self, key: usize) -> Option<&Collection> {
        match self.entries.get(&key) {
            Some(value) => Some(value),
            None => self.parent.as_ref().and_then(|parent| parent.lookup(key)),
        }
    }
}

/// Simple evaluation context for FHIRPath
/// Uses parent chain for variable scoping
pub struct EvaluationContext {
    /// Input collection being evaluated
    input_collection: Collection,
    /// Shared state (providers, caches) — single Arc clone on context clone
    shared: Arc<SharedContextState>,
    /// Variables defined in current scope (includes system variables like $this, $index, $total)
    /// Scopes are small and normally owned by one evaluation. A compact map
    /// avoids concurrent-map allocation/reclamation on every lambda iteration.
    /// The short lock keeps cloned contexts safe to share across tasks.
    variables: Arc<RwLock<ScopeVariables>>,
    /// Parent context for variable scoping
    /// Variables are resolved by checking current scope, then walking parent chain
    /// Using Arc instead of Box to avoid deep cloning of parent chain
    parent_context: Option<Arc<EvaluationContext>>,
    /// Shared root resource value for $this, %resource, %context aliases
    /// Stored as Arc to avoid cloning the same value 5 times during context creation
    root_resource: Option<Arc<FhirPathValue>>,
    /// Loop-invariant subexpressions already evaluated by an enclosing lambda.
    /// `None` on the common path, which keeps the lookup in the node evaluator
    /// down to a null check.
    hoist_scope: Option<Arc<HoistScope>>,
}

/// Scratch space for one lambda loop. A provider may retain a context clone
/// or its input, so only reuse allocations with exclusive ownership.
pub(super) struct IterationScope {
    parent: Arc<EvaluationContext>,
    child: Option<EvaluationContext>,
}

impl IterationScope {
    pub(super) fn new(parent: EvaluationContext) -> Self {
        Self {
            parent: Arc::new(parent),
            child: None,
        }
    }

    pub(super) fn bind(&mut self, item: &FhirPathValue, index: usize) -> &EvaluationContext {
        if let Some(child) = &mut self.child {
            // Drop the old focus before testing whether the singleton is unique.
            // A retained context or result must still see the previous item.
            if Arc::get_mut(&mut child.variables).is_none() {
                child.variables = Arc::new(RwLock::new(ScopeVariables::default()));
            }
            let variables = Arc::get_mut(&mut child.variables).unwrap().get_mut();
            *variables = ScopeVariables::default();
            child.input_collection.reset_single(item);
            variables.focus = Some(child.input_collection.clone());
            variables.index = Some(FhirPathValue::integer(index as i64));
        } else {
            self.child = Some(self.parent.iteration_context(item, index, None));
        }
        self.child.as_ref().unwrap()
    }
}

/// Fixed slots avoid variable-name allocations and hashing inside lambdas.
#[derive(Default, Clone)]
struct ScopeVariables {
    this: Option<FhirPathValue>,
    focus: Option<Collection>,
    index: Option<FhirPathValue>,
    total: Option<FhirPathValue>,
    named: HashMap<String, FhirPathValue>,
}

impl ScopeVariables {
    fn get(&self, name: &str) -> Option<&FhirPathValue> {
        match name {
            "$this" => self.this.as_ref().or_else(|| self.focus.as_ref()?.first()),
            "$index" => self.index.as_ref(),
            "$total" => self.total.as_ref(),
            _ => self.named.get(name),
        }
    }

    fn insert(&mut self, name: String, value: FhirPathValue) {
        match name.as_str() {
            "$this" => self.this = Some(value),
            "$index" => self.index = Some(value),
            "$total" => self.total = Some(value),
            _ => {
                self.named.insert(name, value);
            }
        }
    }
}

// The factory descriptor contains no resource or provider data. Construct it
// only when an expression actually references the built-in variable.
static FACTORY: LazyLock<FhirPathValue> =
    LazyLock::new(crate::evaluator::factory_variable::FactoryVariable::to_fhir_path_value);

/// Helper to create dynamic-only variables (terminologies, server).
/// Base environment variables are cached in BASE_ENV_VARIABLES via LazyLock.
fn create_dynamic_variables(
    terminology_provider: &Option<Arc<dyn TerminologyProvider>>,
    server_provider: &Option<Arc<dyn ServerProvider>>,
) -> ScopeVariables {
    let mut map = HashMap::new();

    // Add %terminologies variable if terminology provider is available
    if let Some(tp) = terminology_provider {
        let terminologies_var =
            crate::evaluator::terminologies_variable::TerminologiesVariable::new(tp.clone());
        map.insert(
            "terminologies".to_string(),
            terminologies_var.to_fhir_path_value(),
        );
    }

    // Add %server variable if server provider is available
    if let Some(sp) = server_provider {
        let server_var = crate::evaluator::server_variable::ServerVariable::new(sp.clone());
        map.insert("server".to_string(), server_var.to_fhir_path_value());
    }

    ScopeVariables {
        named: map,
        ..Default::default()
    }
}

impl EvaluationContext {
    /// Create new evaluation context
    pub fn new(
        input_collection: Collection,
        model_provider: Arc<dyn ModelProvider + Send + Sync>,
        terminology_provider: Option<Arc<dyn TerminologyProvider>>,
        validation_provider: Option<Arc<dyn ValidationProvider>>,
        trace_provider: Option<SharedTraceProvider>,
    ) -> Self {
        Self::new_with_server(
            input_collection,
            model_provider,
            terminology_provider,
            validation_provider,
            trace_provider,
            None,
        )
    }

    /// Create new evaluation context with optional server provider
    pub fn new_with_server(
        input_collection: Collection,
        model_provider: Arc<dyn ModelProvider + Send + Sync>,
        terminology_provider: Option<Arc<dyn TerminologyProvider>>,
        validation_provider: Option<Arc<dyn ValidationProvider>>,
        trace_provider: Option<SharedTraceProvider>,
        server_provider: Option<Arc<dyn ServerProvider>>,
    ) -> Self {
        // Fresh, context-local element-type cache: each root context gets its own.
        Self::new_with_schema_cache(
            input_collection,
            model_provider,
            terminology_provider,
            validation_provider,
            trace_provider,
            server_provider,
            Arc::new(ElementTypeCache::default()),
            0,
        )
    }

    /// Like [`new_with_server`](Self::new_with_server), but reuses a caller-owned
    /// `element_type_cache`.
    ///
    /// Element-type resolution (`get_element_type(parentType, property)`) is a
    /// pure function of the loaded schema set, so its results are safe to share
    /// across every context an engine builds. The FHIRPath validator resolves the
    /// same `(type, property)` pairs on every element of every resource (`ele-1`'s
    /// `children()`, `dom-3`'s `descendants()`), so a fresh per-context cache
    /// re-walks the schema from cold each time. Threading one cache through lets
    /// those lookups plateau. The key space is bounded by the schema set, so this
    /// Caller-owned maps require external coordination when schemas change:
    /// stop users of the old map and construct new contexts with a fresh map.
    /// Engine-prepared contexts instead use an internal generation-aware cache.
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_server_and_element_type_cache(
        input_collection: Collection,
        model_provider: Arc<dyn ModelProvider + Send + Sync>,
        terminology_provider: Option<Arc<dyn TerminologyProvider>>,
        validation_provider: Option<Arc<dyn ValidationProvider>>,
        trace_provider: Option<SharedTraceProvider>,
        server_provider: Option<Arc<dyn ServerProvider>>,
        element_type_cache: Arc<LockFreeHashMap<String, Option<Arc<TypeInfo>>>>,
    ) -> Self {
        Self::new_with_schema_cache(
            input_collection,
            model_provider,
            terminology_provider,
            validation_provider,
            trace_provider,
            server_provider,
            Arc::new(ElementTypeCache::legacy(element_type_cache)),
            0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn new_with_schema_cache(
        input_collection: Collection,
        model_provider: Arc<dyn ModelProvider + Send + Sync>,
        terminology_provider: Option<Arc<dyn TerminologyProvider>>,
        validation_provider: Option<Arc<dyn ValidationProvider>>,
        trace_provider: Option<SharedTraceProvider>,
        server_provider: Option<Arc<dyn ServerProvider>>,
        element_type_cache: Arc<ElementTypeCache>,
        schema_generation: u64,
    ) -> Self {
        // Only create dynamic variables (terminologies, server).
        // Base env vars (sct, loinc, ucum, vs-*, ext-*) are in BASE_ENV_VARIABLES.
        let variables = create_dynamic_variables(&terminology_provider, &server_provider);

        // Wrap root value in Arc once to avoid 5x cloning for aliases
        // (this, %resource, resource, %context, context all point to same value)
        let root_resource = input_collection.shared_first();

        // Initialize server registry and register default provider by its base_url
        let server_registry: LazyMap<String, Arc<dyn ServerProvider>> = LazyLock::new(Arc::default);
        if let Some(ref sp) = server_provider {
            let base = sp.base_url();
            if !base.is_empty() {
                server_registry.pin().insert(base.to_string(), sp.clone());
            }
        }

        let shared = Arc::new(SharedContextState {
            model_provider,
            terminology_provider,
            validation_provider,
            server_provider,
            trace_provider,
            debug: OnceLock::new(),
            resolution_cache: LazyLock::new(Arc::default),
            resolved_nodes: LazyLock::new(Arc::default),
            type_info_cache: LazyLock::new(Arc::default),
            descendants_cache: LazyLock::new(Arc::default),
            element_type_cache,
            schema_generation,
            schema_lookup_failed: AtomicBool::new(false),
            last_navigation: OnceLock::new(),
            server_registry,
            base_env_variables: BASE_ENV_VARIABLES.clone(),
            track_paths: AtomicBool::new(false),
            strict_type_casts: AtomicBool::new(false),
            ordered_equivalence: AtomicBool::new(false),
            max_collection_items: AtomicUsize::new(usize::MAX),
            max_string_bytes: AtomicUsize::new(usize::MAX),
        });

        Self {
            input_collection,
            shared,
            variables: Arc::new(RwLock::new(variables)),
            parent_context: None,
            root_resource,
            hoist_scope: None,
        }
    }

    /// Start recording where navigated values sit in the root resource (for `pathname()`).
    pub fn enable_path_tracking(&self) {
        self.shared
            .track_paths
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether navigated values record where they sit in the root resource.
    pub fn tracks_paths(&self) -> bool {
        self.shared
            .track_paths
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Require `as()` to operate on at most one item, as specified by FHIRPath.
    /// Disabled by default for compatibility with FHIR invariants such as dom-3
    /// that use collection casts. Call before evaluating; child scopes inherit it.
    pub fn enable_strict_type_casts(&self) {
        self.shared.strict_type_casts.store(true, Ordering::Relaxed);
    }

    pub(crate) fn strict_type_casts(&self) -> bool {
        self.shared.strict_type_casts.load(Ordering::Relaxed)
    }

    /// Opt into the FHIRPath 3.1 ballot rule for `~` and `!~` (FHIR-59883).
    /// Compare collections positionally, including repeated fields in objects.
    /// By default equivalence ignores order for compatibility with STU3.
    /// Configure before evaluation. Clones and child scopes share this setting.
    pub fn enable_ordered_equivalence(&self) {
        self.shared
            .ordered_equivalence
            .store(true, Ordering::Relaxed);
    }

    pub(crate) fn ordered_equivalence(&self) -> bool {
        self.shared.ordered_equivalence.load(Ordering::Relaxed)
    }

    /// Bound input, intermediate and final collection sizes for this context.
    /// Call before evaluation. Clones and child scopes share the setting.
    /// `None` (the default) disables this limit. Exceeding it yields FP0064
    /// without truncating results.
    ///
    /// This counts items, not bytes. Some functions allocate their results
    /// before the size check. Enforce separate memory and time limits for
    /// untrusted expressions.
    pub fn set_max_collection_items(&self, limit: Option<usize>) {
        self.shared
            .max_collection_items
            .store(limit.unwrap_or(usize::MAX), Ordering::Relaxed);
    }

    /// Set a per-string UTF-8 byte limit. The default is `None` (unlimited).
    /// Applies to string values produced by evaluation, including intermediate
    /// values. This does not scan unvisited resource fields or cap total memory.
    /// Configure before evaluation. Clones and child scopes share the setting.
    pub fn set_max_string_bytes(&self, limit: Option<usize>) {
        self.shared
            .max_string_bytes
            .store(limit.unwrap_or(usize::MAX), Ordering::Relaxed);
    }

    pub(crate) fn value_limits(&self) -> ValueLimits {
        ValueLimits {
            items: self.shared.max_collection_items.load(Ordering::Relaxed),
            string_bytes: self.shared.max_string_bytes.load(Ordering::Relaxed),
        }
    }

    /// Get root resource if available
    pub fn root_resource_value(&self) -> Option<FhirPathValue> {
        self.root_resource
            .as_ref()
            .map(|root| root.as_ref().clone())
    }

    /// Get variable value using parent chain pattern
    pub fn get_variable(&self, name: &str) -> Option<FhirPathValue> {
        // The original focus is independent of the resource that owns it.
        if let Some(ref root) = self.root_resource {
            match name {
                "this" => return Some(root.as_ref().clone()),
                "context" | "%context" => {
                    if matches!(root.as_ref(), FhirPathValue::Resource(_, _, _)) {
                        return Some(root.as_ref().clone());
                    }
                }
                _ => {}
            }
        }

        // The read guard is dropped before walking the parent or awaiting I/O.
        if let Some(value) = self.variables.read().get(name) {
            return Some(value.clone());
        }

        // Resolve the default only at the root. A child must still see a
        // caller's override in an enclosing scope.
        if name == "factory" && self.parent_context.is_none() {
            return Some(FACTORY.clone());
        }

        // Check cached base environment variables (sct, loinc, ucum, vs-*, ext-*)
        if let Some(value) = self.shared.base_env_variables.pin().get(name) {
            return Some(value.clone());
        }

        // Walk parent chain to resolve variable
        if let Some(parent) = &self.parent_context
            && let Some(value) = parent.get_variable(name)
        {
            return Some(value);
        }

        // %rootResource (FHIR) is the top-level resource. A host that evaluates on part of a
        // resource (a validator running an element's invariant) sets it as a variable, found
        // above; otherwise it is the evaluation's root resource, like %resource.
        if matches!(name, "rootResource" | "%rootResource")
            && let Some(root) = &self.root_resource
            && matches!(root.as_ref(), FhirPathValue::Resource(_, _, _))
        {
            return Some(root.as_ref().clone());
        }

        // Host and prepared owner bindings take precedence, including when
        // an invariant's focus is itself a nested resource. An ordinary
        // evaluation on a standalone resource still uses that resource.
        if matches!(name, "resource" | "%resource") {
            return self
                .root_resource_value()
                .filter(is_resource_value)
                .or_else(|| self.get_variable("rootResource").filter(is_resource_value));
        }

        None
    }

    /// Set variable in current scope
    pub fn set_variable(&self, name: String, value: FhirPathValue) {
        self.variables.write().insert(name, value);
    }

    /// Bind a lambda's focus without allocating a variable name or hash table.
    pub fn set_this(&self, value: FhirPathValue) {
        self.variables.write().this = Some(value);
    }

    /// Bind a lambda's zero-based index without allocating a variable name.
    pub fn set_index(&self, index: usize) {
        self.variables.write().index = Some(FhirPathValue::integer(index as i64));
    }

    /// Bind an aggregate accumulator without allocating a variable name.
    pub fn set_total(&self, value: FhirPathValue) {
        self.variables.write().total = Some(value);
    }

    /// Create independent context for union operations (isolates user-defined variables)
    pub fn create_independent_context(&self) -> Self {
        // Only dynamic variables; base env vars are in shared.base_env_variables
        let variables = create_dynamic_variables(
            &self.shared.terminology_provider,
            &self.shared.server_provider,
        );

        Self {
            input_collection: self.input_collection.clone(),
            shared: self.shared.clone(),
            variables: Arc::new(RwLock::new(variables)),
            parent_context: None, // Independent context has no parent
            root_resource: self.root_resource.clone(), // Share Arc reference
            hoist_scope: self.hoist_scope.clone(),
        }
    }

    /// A method receiver provides its own root aliases, with the same providers,
    /// caches and evaluation settings as the caller and no local variables.
    pub(super) fn receiver_context(&self, input: Collection) -> Self {
        Self {
            root_resource: input.shared_first(),
            input_collection: input,
            hoist_scope: None,
            ..self.create_independent_context()
        }
    }

    /// Create nested context for defineVariable scoping
    /// Uses Arc to share parent context without deep cloning
    pub fn nest(&self) -> Self {
        Arc::new(self.clone()).nest_shared()
    }

    /// A prepared constraint batch already owns its parent. Every expression
    /// still gets fresh writable variables for defineVariable and local focus.
    pub(super) fn nest_shared(self: Arc<Self>) -> Self {
        Self {
            input_collection: self.input_collection.clone(),
            shared: self.shared.clone(),
            variables: Arc::new(RwLock::new(ScopeVariables::default())),
            root_resource: self.root_resource.clone(),
            hoist_scope: self.hoist_scope.clone(),
            parent_context: Some(self),
        }
    }

    /// Keep the same focus and parent across a batch. A retained context
    /// must continue to see the bindings of its original expression.
    pub(super) fn reset_constraint_variables(&mut self) {
        if let Some(scope) = Arc::get_mut(&mut self.variables) {
            *scope.get_mut() = ScopeVariables::default();
        } else {
            self.variables = Arc::new(RwLock::new(ScopeVariables::default()));
        }
    }

    /// New invariant focus with shared resource caches but fresh root aliases.
    pub(super) fn constraint_context(
        &self,
        input: Collection,
        root: Option<FhirPathValue>,
        owner: Option<FhirPathValue>,
    ) -> Self {
        // Plans write only to nest_shared() children. Copy the host bindings
        // only when this focus needs additional resource aliases.
        let variables = if root.is_none() && owner.is_none() {
            self.variables.clone()
        } else {
            let mut vars = self.variables.read().clone();
            for (name, alias, value) in [
                ("rootResource", "%rootResource", root),
                ("resource", "%resource", owner),
            ] {
                if let Some(value) = value {
                    vars.insert(name.into(), value.clone());
                    vars.insert(alias.into(), value);
                }
            }
            Arc::new(RwLock::new(vars))
        };
        Self {
            root_resource: input.shared_first(),
            input_collection: input,
            shared: self.shared.clone(),
            variables,
            parent_context: None,
            hoist_scope: None,
        }
    }

    /// Create child context with new input collection
    /// Uses Arc to share parent context without deep cloning
    pub fn create_child_context(&self, new_input: Collection) -> Self {
        Self {
            input_collection: new_input,
            shared: self.shared.clone(),
            variables: Arc::new(RwLock::new(ScopeVariables::default())),
            parent_context: Some(Arc::new(self.clone())), // Arc avoids recursive deep clone
            root_resource: self.root_resource.clone(),    // Share Arc reference
            hoist_scope: self.hoist_scope.clone(),
        }
    }

    /// Create an isolated lambda scope using one shared parent for the loop.
    pub(crate) fn iteration_context(
        self: &Arc<Self>,
        item: &FhirPathValue,
        index: usize,
        total: Option<usize>,
    ) -> Self {
        self.focused_child(Collection::single(item.clone()), Some(index), total)
    }

    /// A fresh local scope whose focus shares the input collection. Prepared
    /// fields have no lambda index or accumulator.
    pub(super) fn focused_child(
        self: &Arc<Self>,
        input_collection: Collection,
        index: Option<usize>,
        total: Option<usize>,
    ) -> Self {
        let variables = ScopeVariables {
            focus: Some(input_collection.clone()),
            index: index.map(|i| FhirPathValue::integer(i as i64)),
            total: total.map(|size| FhirPathValue::integer(size as i64)),
            ..ScopeVariables::default()
        };
        Self {
            input_collection,
            shared: self.shared.clone(),
            variables: Arc::new(RwLock::new(variables)),
            parent_context: Some(self.clone()),
            root_resource: self.root_resource.clone(),
            hoist_scope: self.hoist_scope.clone(),
        }
    }

    /// Resolve `%vs-[name]` and `%ext-[name]` environment variables dynamically
    /// Dynamic environment variable resolution
    pub fn resolve_environment_variable(&self, name: &str) -> Option<FhirPathValue> {
        // First check if this is a user-defined variable (stored without prefix)
        if let Some(value) = self.get_variable(name) {
            return Some(value);
        }

        // Handle %vs-[name] pattern for value sets
        if let Some(vs_name) = name.strip_prefix("vs-") {
            // Remove "vs-" prefix
            return Some(FhirPathValue::string(format!(
                "http://hl7.org/fhir/ValueSet/{vs_name}"
            )));
        }

        // Handle %ext-[name] pattern for extensions
        if let Some(ext_name) = name.strip_prefix("ext-") {
            // Remove "ext-" prefix
            return Some(FhirPathValue::string(format!(
                "http://hl7.org/fhir/StructureDefinition/{ext_name}"
            )));
        }

        None
    }

    /// Get input collection
    pub fn input_collection(&self) -> &Collection {
        &self.input_collection
    }

    /// Get model provider
    pub fn model_provider(&self) -> &Arc<dyn ModelProvider + Send + Sync> {
        &self.shared.model_provider
    }

    /// Get terminology provider
    pub fn terminology_provider(&self) -> Option<&Arc<dyn TerminologyProvider>> {
        self.shared.terminology_provider.as_ref()
    }

    /// Get validation provider
    pub fn validation_provider(&self) -> Option<&Arc<dyn ValidationProvider>> {
        self.shared.validation_provider.as_ref()
    }

    /// Get server provider
    pub fn server_provider(&self) -> Option<&Arc<dyn ServerProvider>> {
        self.shared.server_provider.as_ref()
    }

    /// Get or create a server provider for a given URL from the registry.
    /// If the URL is already registered, returns the existing provider.
    /// Otherwise, asks the default provider to create a new instance via `with_base_url`.
    pub fn get_or_register_server(&self, url: &str) -> Option<Arc<dyn ServerProvider>> {
        // Check registry first
        if let Some(provider) = self.shared.server_registry.pin().get(url) {
            return Some(provider.clone());
        }
        // Ask default provider to create instance for this URL
        let default = self.shared.server_provider.as_ref()?;
        let new_provider = default.with_base_url(url)?;
        self.shared
            .server_registry
            .pin()
            .insert(url.to_string(), new_provider.clone());
        Some(new_provider)
    }

    /// Register a server provider for a given URL.
    /// Allows external code to pre-register custom providers (e.g., internal FHIR storage).
    pub fn register_server(&self, url: String, provider: Arc<dyn ServerProvider>) {
        self.shared.server_registry.pin().insert(url, provider);
    }

    /// Get the shared server registry
    pub fn server_registry(&self) -> &Arc<LockFreeHashMap<String, Arc<dyn ServerProvider>>> {
        &self.shared.server_registry
    }

    /// Get trace provider
    pub fn trace_provider(&self) -> Option<&SharedTraceProvider> {
        self.shared.trace_provider.as_ref()
    }

    /// The recorder of a traced evaluation.
    pub(crate) fn debug_recorder(&self) -> Option<&Arc<DebugRecorder>> {
        self.shared.debug.get()
    }

    /// Records every evaluation on this context and the ones derived from it. A context is
    /// traced once: a later recorder is ignored.
    pub fn set_debug_recorder(&self, recorder: Arc<DebugRecorder>) {
        let _ = self.shared.debug.set(recorder);
    }

    /// Get the shared resolution cache used by resolve() and other reference operations
    pub fn resolution_cache(&self) -> &Arc<LockFreeHashMap<String, Arc<serde_json::Value>>> {
        &self.shared.resolution_cache
    }

    pub(crate) fn resolved_nodes(
        &self,
    ) -> &Arc<LockFreeHashMap<String, crate::core::node::FhirNode>> {
        &self.shared.resolved_nodes
    }

    /// Get or fetch TypeInfo from cache, falling back to model provider on cache miss
    /// This reduces redundant model provider calls for the same type
    pub async fn get_or_fetch_type_info(&self, type_name: &str) -> Option<Arc<TypeInfo>> {
        if !self.schema_is_current() {
            return None;
        }
        // Check cache first
        if let Some(cached) = self.shared.type_info_cache.pin().get(type_name) {
            return Some(cached.clone());
        }

        // Cache miss - fetch from model provider
        let resolved = self.shared.model_provider.get_type(type_name).await;
        if !self.schema_is_current() {
            return None;
        }
        match resolved {
            Ok(Some(type_info)) => {
                let arc_type_info = Arc::new(type_info);
                self.shared
                    .type_info_cache
                    .pin()
                    .insert(type_name.to_string(), arc_type_info.clone());
                Some(arc_type_info)
            }
            Err(_) => {
                self.shared
                    .schema_lookup_failed
                    .store(true, Ordering::Relaxed);
                None
            }
            Ok(None) => None,
        }
    }

    /// Get the shared TypeInfo cache
    pub fn type_info_cache(&self) -> &Arc<LockFreeHashMap<String, Arc<TypeInfo>>> {
        &self.shared.type_info_cache
    }

    pub(super) fn schema_is_current(&self) -> bool {
        self.shared.schema_generation == self.shared.element_type_cache.generation()
    }

    pub(super) fn ensure_current_schema(&self) -> crate::core::Result<()> {
        if self.schema_is_current() {
            Ok(())
        } else {
            Err(crate::core::FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "Schema cache invalidated; prepare a new evaluation context or validation resource",
            ))
        }
    }

    /// Return this context with `scope` pushed on top of any inherited scope.
    pub fn with_hoist_scope(
        mut self,
        entries: std::collections::HashMap<usize, Collection>,
    ) -> Self {
        if entries.is_empty() {
            return self;
        }
        self.hoist_scope = Some(Arc::new(HoistScope::new(entries, self.hoist_scope.take())));
        self
    }

    /// The hoist scope in effect, if a lambda established one.
    pub fn hoist_scope(&self) -> Option<&Arc<HoistScope>> {
        self.hoist_scope.as_ref()
    }

    /// Look up the pre-evaluated value of the AST node at address `key`.
    ///
    /// Returns `None` immediately when no enclosing lambda hoisted anything, which
    /// is the case for almost every node evaluated.
    pub fn hoisted_value(&self, key: usize) -> Option<Collection> {
        self.hoist_scope.as_ref()?.lookup(key).cloned()
    }

    pub(super) fn cache_prepared_navigation_types(&self) {
        self.shared.last_navigation.get_or_init(Default::default);
    }

    pub(super) async fn navigation_element_type(
        &self,
        provider: &Arc<dyn ModelProvider + Send + Sync>,
        parent_type: &Arc<TypeInfo>,
        property: &str,
    ) -> octofhir_fhir_model::Result<Option<Arc<TypeInfo>>> {
        if let Some(last) = self.shared.last_navigation.get()
            && Arc::ptr_eq(&self.shared.model_provider, provider)
        {
            let cache = &self.shared.element_type_cache;
            let generation = self.shared.schema_generation;
            // Contention only costs a cache miss. Never hold a guard over I/O.
            if let Some(hit) = last.try_read()
                && hit
                    .parent
                    .as_ref()
                    .is_some_and(|parent| Arc::ptr_eq(parent, parent_type))
                && hit.property == property
                && generation == cache.generation()
            {
                return Ok(hit.value.clone());
            }
            let value = cache
                .resolve_at(generation, provider.as_ref(), parent_type, property)
                .await?;
            if let Some(mut slot) = last.try_write() {
                slot.parent = Some(parent_type.clone());
                property.clone_into(&mut slot.property);
                slot.value = value.clone();
            }
            return Ok(value);
        }
        provider
            .get_element_type(parent_type, property)
            .await
            .map(|value| value.map(Arc::new))
    }

    /// Resolve the type of the `property` element of `parent_type`, memoized.
    ///
    /// Tree walks resolve the same handful of (type, property) pairs thousands of
    /// times. Caching skips the schema lookup, and — because the result is handed
    /// out as a shared `Arc` — also the per-node `TypeInfo` clone that tagging a
    /// child value would otherwise cost.
    pub async fn cached_element_type(
        &self,
        parent_type: &TypeInfo,
        property: &str,
    ) -> Option<Arc<TypeInfo>> {
        match self
            .shared
            .element_type_cache
            .resolve_at(
                self.shared.schema_generation,
                self.shared.model_provider.as_ref(),
                parent_type,
                property,
            )
            .await
        {
            Ok(value) => value,
            Err(_) => {
                // Preserve the optional-lookup API, but don't retain a traversal
                // whose fallback typing was caused by a transient provider error.
                self.shared
                    .schema_lookup_failed
                    .store(true, Ordering::Relaxed);
                None
            }
        }
    }

    /// Look up a memoized `descendants()` result for `value`.
    ///
    /// Returns `None` for scalars (no stable identity) and on a miss.
    pub fn cached_descendants(&self, value: &FhirPathValue) -> Option<Arc<Vec<FhirPathValue>>> {
        if !self.schema_is_current() || self.shared.schema_lookup_failed.load(Ordering::Relaxed) {
            return None;
        }
        let key = descendants_key(value)?;
        self.shared
            .descendants_cache
            .pin()
            .get(&key)
            .map(|entry| entry.values.clone())
    }

    /// Memoize `descendants` as the full descendant list of `value`.
    ///
    /// No-op for values without a stable identity. The cache lives for the
    /// lifetime of the shared context state, so it is bounded by the resources
    /// actually navigated during one evaluation.
    pub fn cache_descendants(&self, value: &FhirPathValue, descendants: Arc<Vec<FhirPathValue>>) {
        if !self.schema_is_current() || self.shared.schema_lookup_failed.load(Ordering::Relaxed) {
            return;
        }
        let Some(key) = descendants_key(value) else {
            return;
        };
        self.shared.descendants_cache.pin().insert(
            key,
            DescendantsEntry {
                _root: value.clone(),
                values: descendants,
            },
        );
    }
}

/// Build the memoization key for `value`, or `None` if it has no stable identity.
fn descendants_key(value: &FhirPathValue) -> Option<DescendantsKey> {
    let FhirPathValue::Resource(node, type_info, _) = value else {
        return None;
    };
    let identity = node.identity()?;
    let type_name: Arc<str> = match &type_info.name {
        Some(name) => Arc::from(name.as_str()),
        None => Arc::from(""),
    };
    Some((identity, type_name))
}

/// Clone implementation for EvaluationContext
/// Note: shared fields use Arc, so cloning increments reference counts
/// instead of creating deep copies. With SharedContextState, clone is
/// only 5 Arc increments instead of 12.
impl Clone for EvaluationContext {
    fn clone(&self) -> Self {
        Self {
            input_collection: self.input_collection.clone(),
            shared: self.shared.clone(),
            variables: self.variables.clone(),
            parent_context: self.parent_context.clone(),
            root_resource: self.root_resource.clone(),
            hoist_scope: self.hoist_scope.clone(),
        }
    }
}

/// A resource (it names its `resourceType`), not a backbone element or untyped object, which are
/// carried as `Resource` values as well.
fn is_resource_value(value: &FhirPathValue) -> bool {
    matches!(value, FhirPathValue::Resource(node, _, _) if node.get("resourceType").is_some())
}

#[cfg(test)]
mod scope_tests {
    use super::*;

    #[test]
    fn factory_default_respects_nested_overrides_and_isolated_contexts() {
        let root = crate::testing::test_context();
        let child = root.nest();
        let default = child.get_variable("factory").unwrap();
        assert!(crate::evaluator::factory_variable::is_factory_variable(
            &default
        ));
        root.set_variable("factory".into(), FhirPathValue::integer(1));
        assert_eq!(
            child.get_variable("factory"),
            Some(FhirPathValue::integer(1))
        );
        child.set_variable("factory".into(), FhirPathValue::integer(2));
        assert_eq!(
            child.nest().get_variable("factory"),
            Some(FhirPathValue::integer(2))
        );
        assert_eq!(
            root.get_variable("factory"),
            Some(FhirPathValue::integer(1))
        );
        assert_eq!(
            crate::testing::test_context().get_variable("factory"),
            Some(default)
        );
    }

    #[test]
    fn child_scopes_shadow_without_mutating_parent_or_siblings() {
        let root = crate::testing::test_context();
        root.set_variable("answer".into(), FhirPathValue::integer(1));
        let child = root.create_child_context(Collection::single(FhirPathValue::integer(2)));
        let sibling = root.nest();
        assert_eq!(
            child.get_variable("answer"),
            Some(FhirPathValue::integer(1))
        );
        child.set_variable("answer".into(), FhirPathValue::integer(2));
        assert_eq!(root.get_variable("answer"), Some(FhirPathValue::integer(1)));
        assert_eq!(
            sibling.get_variable("answer"),
            Some(FhirPathValue::integer(1))
        );
        assert_eq!(
            child.get_variable("answer"),
            Some(FhirPathValue::integer(2))
        );
        assert!(
            root.create_independent_context()
                .get_variable("answer")
                .is_none()
        );
    }

    #[test]
    fn constraint_reset_isolates_retained_contexts_and_reuses_unique_scopes() {
        let parent = Arc::new(crate::testing::test_context());
        let mut child = parent.clone().nest_shared();
        child.set_variable("local".into(), FhirPathValue::integer(1));
        child.set_index(7);
        let saved = child.clone();
        child.reset_constraint_variables();
        assert_eq!(child.get_variable("local"), None);
        assert_eq!(child.get_variable("$index"), parent.get_variable("$index"));
        child.set_variable("local".into(), FhirPathValue::integer(2));
        assert_eq!(saved.get_variable("local"), Some(FhirPathValue::integer(1)));
        assert_eq!(
            saved.get_variable("$index"),
            Some(FhirPathValue::integer(7))
        );
        assert_eq!(parent.get_variable("local"), None);
        let unique = Arc::as_ptr(&child.variables);
        child.reset_constraint_variables();
        assert_eq!(unique, Arc::as_ptr(&child.variables));
        assert_eq!(child.get_variable("local"), None);
    }

    #[test]
    fn iteration_scopes_bind_focus_and_keep_locals_separate() {
        let parent = Arc::new(crate::testing::test_context());
        parent.set_variable("parent".into(), FhirPathValue::integer(1));
        let first = parent.iteration_context(&FhirPathValue::integer(7), 0, Some(2));
        let second = parent.iteration_context(&FhirPathValue::integer(9), 1, Some(2));
        first.set_variable("local".into(), FhirPathValue::boolean(true));
        assert_eq!(first.get_variable("$this"), Some(FhirPathValue::integer(7)));
        assert_eq!(
            second.get_variable("$index"),
            Some(FhirPathValue::integer(1))
        );
        assert_eq!(
            second.get_variable("$total"),
            Some(FhirPathValue::integer(2))
        );
        assert_eq!(
            second.get_variable("parent"),
            Some(FhirPathValue::integer(1))
        );
        assert_eq!(second.get_variable("local"), None);
    }

    #[test]
    fn rebinding_strings_preserves_saved_focus_and_resets_overrides() {
        let mut scope = IterationScope::new(crate::testing::test_context());
        let text = FhirPathValue::string("abc".repeat(100));
        let first = scope.bind(&text, 0);
        let saved = first.input_collection().clone();
        first.set_variable("$this".into(), FhirPathValue::integer(42));
        assert_eq!(
            first.get_variable("$this"),
            Some(FhirPathValue::integer(42))
        );
        scope.bind(&FhirPathValue::string("longer"), 1);
        let last = scope.bind(&FhirPathValue::string("x"), 2);
        assert_eq!(last.get_variable("$this"), Some(FhirPathValue::string("x")));
        assert_eq!(saved.first(), Some(&text));
    }

    #[test]
    fn loop_rebinding_preserves_retained_contexts_and_clears_locals() {
        let parent = crate::testing::test_context();
        parent.set_variable("outer".into(), FhirPathValue::integer(7));
        let mut scope = IterationScope::new(parent);
        let first = scope.bind(&FhirPathValue::integer(10), 0).clone();
        first.set_variable("local".into(), FhirPathValue::integer(8));
        let second = scope.bind(&FhirPathValue::integer(20), 1);
        assert_eq!(second.get_variable("local"), None);
        let saved_input = second.input_collection().clone();
        second.set_variable("temp".into(), FhirPathValue::boolean(true));
        let third = scope.bind(&FhirPathValue::integer(30), 2);
        assert_eq!(third.get_variable("temp"), None);
        assert_eq!(third.get_variable("outer"), Some(FhirPathValue::integer(7)));
        assert_eq!(
            third.get_variable("$this"),
            Some(FhirPathValue::integer(30))
        );
        assert_eq!(
            third.get_variable("$index"),
            Some(FhirPathValue::integer(2))
        );
        assert_eq!(first.get_variable("local"), Some(FhirPathValue::integer(8)));
        assert_eq!(
            first.get_variable("$this"),
            Some(FhirPathValue::integer(10))
        );
        assert_eq!(saved_input.first(), Some(&FhirPathValue::integer(20)));
    }

    #[test]
    fn lazy_caches_are_shared_only_inside_one_context_tree() {
        let root = crate::testing::test_context();
        let other = crate::testing::test_context();
        let child = root.create_child_context(Collection::empty());
        assert!(std::sync::Arc::ptr_eq(
            root.resolution_cache(),
            child.resolution_cache()
        ));
        assert!(!std::sync::Arc::ptr_eq(
            root.resolution_cache(),
            other.resolution_cache()
        ));
        assert!(std::sync::Arc::ptr_eq(
            root.server_registry(),
            child.server_registry()
        ));
        assert!(!std::sync::Arc::ptr_eq(
            root.type_info_cache(),
            other.type_info_cache()
        ));
    }

    #[test]
    fn cloned_contexts_share_updates_across_threads() {
        let root = crate::testing::test_context();
        std::thread::scope(|scope| {
            for i in 0..8 {
                let clone = root.clone();
                scope.spawn(move || clone.set_variable(format!("v{i}"), FhirPathValue::integer(i)));
            }
        });
        for i in 0..8 {
            assert_eq!(
                root.get_variable(&format!("v{i}")),
                Some(FhirPathValue::integer(i))
            );
        }
    }
}
