//! Resolve function implementation
//!
//! The resolve function resolves references to resources within the current resource tree.
//! This includes contained resources and Bundle entries.
//! Syntax: reference.resolve()

use std::sync::Arc;

use crate::core::node::FhirNode;
use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, ProviderPureFunctionEvaluator,
};
use crate::evaluator::{EvaluationContext, EvaluationResult};

/// Resolve function evaluator
pub struct ResolveFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl ResolveFunctionEvaluator {
    /// Create a new resolve function evaluator
    pub fn create() -> Arc<dyn ProviderPureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "resolve".to_string(),
                description: "Resolves references to resources".to_string(),
                signature: FunctionSignature {
                    input_type: "Reference|uri|canonical|url".to_string(),
                    parameters: vec![],
                    return_type: "Resource".to_string(),
                    polymorphic: true,
                    min_params: 0,
                    max_params: Some(0),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: false, // Resolution may depend on external state
                category: FunctionCategory::Utility,
                requires_terminology: false,
                requires_model: true, // Requires model provider for resolution
            },
        })
    }

    /// Extract reference string from various input types
    fn extract_reference(&self, value: &FhirPathValue) -> Option<String> {
        match value {
            // Reference resource - extract reference field
            FhirPathValue::Resource(resource_json, _, _) => {
                // Check if this is a Reference resource type
                if let Some(reference_value) = resource_json.get("reference") {
                    reference_value.as_str().map(|ref_str| ref_str.to_string())
                } else {
                    None
                }
            }
            // Direct string URI/canonical/url
            FhirPathValue::String(uri, _, _) => Some(uri.clone()),
            _ => None,
        }
    }

    fn ensure_bundle_index(&self, resource_json: &FhirNode, context: &EvaluationContext) {
        const BUNDLE_INDEX_MARKER: &str = "bundle-index-ready";
        let cache = context.resolved_nodes();
        let cache_guard = cache.pin();
        if cache_guard.get(BUNDLE_INDEX_MARKER).is_some() {
            return;
        }

        if let Some(rt) = resource_json.get("resourceType")
            && let Some(rt_str) = rt.as_str()
            && rt_str == "Bundle"
            && let Some(entries_array) = resource_json.get("entry")
            && let Some(entries) = entries_array.as_array()
        {
            for entry in entries {
                if let Some(entry_resource) = entry.get("resource")
                    && let Some(resource_type) = entry_resource
                        .get("resourceType")
                        .and_then(|rt| rt.as_str())
                    && let Some(id) = entry_resource.get("id").and_then(|id_val| id_val.as_str())
                {
                    let key = format!("bundle:{resource_type}/{id}");
                    cache_guard.insert(key, entry_resource.clone());
                }
            }
        }

        cache_guard.insert(BUNDLE_INDEX_MARKER.to_string(), FhirNode::Null);
    }

    /// Absolute References match an entry's fullUrl verbatim, even without
    /// a logical id. Index only on demand, separately from Type/id aliases.
    fn resolve_full_url(&self, reference: &str, context: &EvaluationContext) -> Option<FhirNode> {
        let root = context
            .get_variable("%rootResource")
            .or_else(|| context.root_resource_value())?;
        let bundle = root.unwrap_json()?;
        if bundle["resourceType"].as_str() != Some("Bundle") {
            return None;
        }
        let marker = format!("bundle-full-url:{}", bundle.identity()?);
        let cache = context.resolved_nodes().pin();
        if cache.get(&marker).is_none() {
            let mut entries = std::collections::HashMap::new();
            for entry in bundle["entry"].as_array()? {
                if let Some(url) = entry["fullUrl"].as_str()
                    && let Some(resource) = entry.get("resource")
                    && resource["resourceType"].as_str().is_some()
                {
                    // A history Bundle can carry several versions at a single
                    // address. Without a unique target, leave it unresolved.
                    entries
                        .entry(url)
                        .and_modify(|v| *v = None)
                        .or_insert(Some(resource));
                }
            }
            for (url, target) in entries {
                if let Some(resource) = target {
                    cache.insert(format!("{marker}:{url}"), resource.clone());
                }
            }
            // Pin the owner for the lifetime of keys based on its identity.
            cache.insert(marker.clone(), bundle.clone());
        }
        cache.get(&format!("{marker}:{reference}")).cloned()
    }

    fn resolve_contained_reference_from_json(
        &self,
        resource_json: &FhirNode,
        id: &str,
    ) -> Option<FhirNode> {
        if let Some(contained_array) = resource_json.get("contained")
            && let Some(contained_list) = contained_array.as_array()
        {
            for contained_resource in contained_list {
                if let Some(item_id) = contained_resource.get("id")
                    && let Some(id_str) = item_id.as_str()
                    && id_str == id
                {
                    return Some(contained_resource.clone());
                }
            }
        }
        None
    }

    /// A fragment belongs to the entry that owns the Reference. Flattening
    /// `entry.resource.device` can put identical "#id" references from distinct
    /// entries in the same collection, so the string alone cannot be a key.
    fn bundle_fragment(
        &self,
        bundle: &FhirNode,
        reference: &FhirNode,
        context: &EvaluationContext,
    ) -> Option<FhirNode> {
        let marker = format!("bundle-fragments:{}", bundle.identity()?);
        let key = format!("{marker}:{}", reference.identity()?);
        let cache = context.resolved_nodes().pin();
        if cache.get(&marker).is_none() {
            let mut bundles = vec![bundle];
            let mut stack = Vec::new();
            while let Some(current) = bundles.pop() {
                for entry in current["entry"].as_array().unwrap_or_default() {
                    let resource = &entry["resource"];
                    if resource["resourceType"].as_str() == Some("Bundle") {
                        bundles.push(resource);
                        continue;
                    }
                    let Some(contained) = resource["contained"].as_array() else {
                        continue;
                    };
                    let targets: std::collections::HashMap<_, _> = contained
                        .iter()
                        .filter_map(|item| Some((item["id"].as_str()?, item)))
                        .collect();
                    stack.push(resource);
                    while let Some(node) = stack.pop() {
                        if let Some(items) = node.as_array() {
                            stack.extend(items);
                            continue;
                        }
                        if let Some(id) =
                            node["reference"].as_str().and_then(|r| r.strip_prefix('#'))
                            && let Some(&target) = targets.get(id)
                            && let Some(identity) = node.identity()
                        {
                            cache.insert(format!("{marker}:{identity}"), target.clone());
                        }
                        stack.extend(node.entries().map(|(_, child)| child));
                    }
                }
            }
            // Keep the tree alive as long as we use allocation identities.
            cache.insert(marker, bundle.clone());
        }
        cache.get(&key).cloned()
    }

    /// Resolve reference within the current resource tree
    fn resolve_reference_in_tree(
        &self,
        reference: &str,
        source: &FhirPathValue,
        context: &EvaluationContext,
    ) -> Option<FhirNode> {
        if let Some(id) = reference.strip_prefix('#')
            && let Some(FhirPathValue::Resource(root, ..)) = context.get_variable("%rootResource")
            && root["resourceType"].as_str() == Some("Bundle")
        {
            if let FhirPathValue::Resource(node, ..) = source
                && let Some(target) = self.bundle_fragment(&root, node, context)
            {
                return Some(target);
            }
            // A caller can supply an entry as a separate tree, or a primitive
            // reference string with no object identity. Search only that local
            // focus. The shared id-only cache would mix different entries.
            return self.resolve_contained_reference_from_json(
                context.root_resource_value()?.unwrap_json()?,
                id,
            );
        }

        if !reference.starts_with('#') && reference.contains(':') {
            return self.resolve_full_url(reference, context);
        }

        // Build cache key based on reference form
        let cache_key = if let Some(stripped) = reference.strip_prefix('#') {
            format!("contained:{}", stripped)
        } else if reference.contains('/') {
            // e.g., "Patient/123"
            format!("bundle:{}", reference)
        } else {
            // simple id referring to contained
            format!("contained:{}", reference)
        };

        // Fast path: check shared resolution cache
        if let Some(cached) = context.resolved_nodes().pin().get(&cache_key) {
            return Some(cached.clone());
        }

        if let Some(json) = context.resolution_cache().pin().get(&cache_key) {
            return Some(FhirNode::from_json(json));
        }

        // Determine the appropriate root for resolution.
        // Prefer variables that actually hold a Resource, walking parent scopes via get_variable.
        let mut root_resource_opt = context
            .root_resource_value()
            .filter(|value| matches!(value, FhirPathValue::Resource(_, _, _)));

        // Fall back to finding any Resource in the current input collection
        if root_resource_opt.is_none() {
            for v in context.input_collection().iter() {
                if matches!(v, FhirPathValue::Resource(_, _, _)) {
                    root_resource_opt = Some(v.clone());
                    break;
                }
            }
        }

        let result = if let Some(FhirPathValue::Resource(resource_node, _type_info, _primitive)) =
            root_resource_opt.as_ref()
        {
            let resource_json = resource_node;
            if reference.contains('/') {
                if let Some(rt) = resource_json.get("resourceType")
                    && let Some(rt_str) = rt.as_str()
                {
                    if rt_str == "Bundle" {
                        self.ensure_bundle_index(resource_json, context);
                        return context.resolved_nodes().pin().get(&cache_key).cloned();
                    }

                    if let Some((resource_type, id)) = reference.split_once('/') {
                        let matches_type = rt_str == resource_type;
                        let matches_id = resource_json
                            .get("id")
                            .and_then(|id_val| id_val.as_str())
                            .map(|id_str| id_str == id)
                            .unwrap_or(false);

                        if matches_type && matches_id {
                            return Some(resource_json.clone());
                        }
                    }
                }

                return None;
            }

            // Handle different reference types
            if let Some(stripped) = reference.strip_prefix('#') {
                // Internal contained resource reference
                self.resolve_contained_reference_from_json(resource_json, stripped)
            } else {
                // Simple id reference - check contained resources
                self.resolve_contained_reference_from_json(resource_json, reference)
            }
        } else {
            None
        };

        // Populate cache on hit
        if let Some(ref arc_json) = result {
            context
                .resolved_nodes()
                .pin()
                .insert(cache_key, arc_json.clone());
        }

        result
    }

    /// Try to resolve a reference using the server provider (fallback)
    ///
    /// Only attempts server resolution for references in the form `Type/id`.
    /// Contained references (#id) are never resolved via server.
    async fn resolve_reference_on_server(
        &self,
        reference: &str,
        context: &EvaluationContext,
    ) -> Option<FhirNode> {
        // Only resolve Type/id references on server
        if reference.starts_with('#') || reference.contains(':') || !reference.contains('/') {
            return None;
        }

        // Check if server provider is available
        let server_provider = context.server_provider()?;

        // Parse reference into type and id
        let (resource_type, id) = reference.split_once('/')?;

        // Attempt server read
        match server_provider.read(resource_type, id).await {
            Ok(Some(json)) => {
                let arc_json = FhirNode::from_json(&json);
                // Cache for future lookups
                let cache_key = format!("bundle:{reference}");
                context
                    .resolved_nodes()
                    .pin()
                    .insert(cache_key, arc_json.clone());
                Some(arc_json)
            }
            _ => None,
        }
    }
}

#[async_trait::async_trait]
impl ProviderPureFunctionEvaluator for ResolveFunctionEvaluator {
    async fn evaluate(
        &self,
        input: Collection,
        args: Vec<Collection>,
        context: &EvaluationContext,
    ) -> Result<EvaluationResult> {
        if !args.is_empty() {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "resolve function takes no arguments".to_string(),
            ));
        }

        if input.is_empty() {
            return Ok(EvaluationResult {
                value: crate::core::Collection::empty(),
            });
        }

        let mut resolved_resources: Vec<FhirPathValue> = Vec::new();

        for value in &input {
            if let Some(reference_string) = self.extract_reference(value) {
                // Resolve reference within the current resource tree
                let resolved_json =
                    self.resolve_reference_in_tree(&reference_string, value, context);

                // If tree-based resolution fails, try server provider as fallback
                let resolved_json = match resolved_json {
                    Some(json) => Some(json),
                    None => {
                        self.resolve_reference_on_server(&reference_string, context)
                            .await
                    }
                };

                if let Some(resolved_json) = resolved_json {
                    // Determine resource type
                    let resource_type = resolved_json
                        .get("resourceType")
                        .and_then(|rt| rt.as_str())
                        .unwrap_or("Resource");

                    // Obtain precise TypeInfo from ModelProvider if available
                    let type_info = context
                        .get_or_fetch_type_info(resource_type)
                        .await
                        .unwrap_or_else(|| {
                            Arc::new(crate::core::model_provider::TypeInfo {
                                type_name: resource_type.to_string(),
                                singleton: Some(true),
                                namespace: Some("FHIR".to_string()),
                                name: Some(resource_type.to_string()),
                                is_empty: Some(false),
                            })
                        });

                    // Wrap the resolved JSON as a Resource with correct type info
                    resolved_resources.push(FhirPathValue::Resource(
                        resolved_json,
                        type_info,
                        None,
                    ));
                }
                // If resolution fails, the item is ignored (per FHIR spec)
            }
        }

        Ok(EvaluationResult {
            value: crate::core::Collection::from(resolved_resources),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
