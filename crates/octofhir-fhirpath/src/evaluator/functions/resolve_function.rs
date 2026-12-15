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

    /// Flattened references can share the same text but originate at different
    /// REST bases. Build this ownership index only for relative Reference objects.
    fn reference_base(
        bundle: &FhirNode,
        source: &FhirNode,
        context: &EvaluationContext,
    ) -> Option<Arc<str>> {
        let marker = format!("bundle-bases:{}", bundle.identity()?);
        let key = format!("{marker}:{}", source.identity()?);
        let cache = context.resolved_nodes().pin();
        if cache.get(&marker).is_none() {
            let mut stack = Vec::new();
            for entry in bundle["entry"].as_array()? {
                let resource = &entry["resource"];
                let Some((base, kind, id)) = entry["fullUrl"].as_str().and_then(|url| {
                    let (prefix, id) = url.rsplit_once('/')?;
                    let (base, kind) = prefix.rsplit_once('/')?;
                    Some((base, kind, id))
                }) else {
                    continue;
                };
                if !(base.starts_with("https://") || base.starts_with("http://"))
                    || resource["resourceType"].as_str() != Some(kind)
                    || id.is_empty()
                    || resource["id"].as_str().is_some_and(|v| v != id)
                    || kind == "Bundle"
                {
                    continue;
                }
                let base = FhirNode::Str(Arc::from(base));
                stack.push(resource);
                while let Some(node) = stack.pop() {
                    if let Some(items) = node.as_array() {
                        stack.extend(items);
                    } else if node.is_object() {
                        if let Some(value) = node["reference"].as_str()
                            && !value.starts_with('#')
                            && !value.contains(':')
                            && value.contains('/')
                            && let Some(identity) = node.identity()
                        {
                            cache.insert(format!("{marker}:{identity}"), base.clone());
                        }
                        stack.extend(node.entries().map(|(_, child)| child));
                    }
                }
            }
            cache.insert(marker, bundle.clone());
        }
        match cache.get(&key)? {
            FhirNode::Str(base) => Some(base.clone()),
            _ => None,
        }
    }

    /// Index both full URLs and relative aliases in the owning Bundle. A
    /// repeated key is ambiguous, including a repeated key with a version.
    /// Keep that state distinct from an absent key to prevent server fallback.
    fn bundle_entry(
        &self,
        reference: &str,
        source: &FhirPathValue,
        context: &EvaluationContext,
    ) -> Option<FhirNode> {
        let root = context
            .get_variable("%rootResource")
            .or_else(|| context.root_resource_value())?;
        let bundle = root.unwrap_json()?;
        if bundle["resourceType"].as_str() != Some("Bundle") {
            return None;
        }
        let marker = format!("bundle-entry:{}", bundle.identity()?);
        let cache = context.resolved_nodes().pin();
        if cache.get(&marker).is_none() {
            let mut entries = std::collections::HashMap::new();
            for entry in bundle["entry"].as_array()? {
                let Some(resource) = entry.get("resource") else {
                    continue;
                };
                let Some(kind) = resource["resourceType"].as_str() else {
                    continue;
                };
                let mut add = |key: String| {
                    entries
                        .entry(key)
                        .and_modify(|v| *v = FhirNode::Null)
                        .or_insert_with(|| resource.clone());
                };
                let mut index = |url: &str| {
                    add(format!("{marker}:{url}"));
                    if let Some(version) = resource["meta"]["versionId"]
                        .as_str()
                        .filter(|v| !v.is_empty())
                    {
                        add(format!("{marker}:{url}/_history/{version}"));
                    }
                };
                if let Some(url) = entry["fullUrl"].as_str().filter(|s| s.contains(':')) {
                    index(url);
                }
                if let Some(id) = resource["id"].as_str() {
                    index(&format!("{kind}/{id}"));
                }
            }
            for (key, target) in entries {
                cache.insert(key, target);
            }
            // Pin the owner for the lifetime of keys based on its identity.
            cache.insert(marker.clone(), bundle.clone());
        }
        if !reference.contains(':')
            && let FhirPathValue::Resource(node, ..) = source
            && let Some(base) = Self::reference_base(bundle, node, context)
        {
            // A scoped miss must not fall through to a different server's
            // Type/id alias or the provider's unqualified read(Type, id).
            return Some(
                cache
                    .get(&format!("{marker}:{base}/{reference}"))
                    .cloned()
                    .unwrap_or(FhirNode::Null),
            );
        }
        cache.get(&format!("{marker}:{reference}")).cloned()
    }

    fn resolve_contained_reference_from_json(
        &self,
        resource_json: &FhirNode,
        id: &str,
    ) -> Option<FhirNode> {
        let mut matches = resource_json["contained"]
            .as_array()?
            .iter()
            .filter(|resource| resource["id"].as_str() == Some(id));
        let target = matches.next()?;
        matches.next().is_none().then(|| target.clone())
    }

    /// A fragment belongs to the entry that owns the Reference. Flattening
    /// `entry.resource.device` can put identical "#id" references from distinct
    /// entries in the same collection, so the string alone cannot be a key.
    fn owned_fragment(
        &self,
        root: &FhirNode,
        reference: &FhirNode,
        context: &EvaluationContext,
    ) -> Option<FhirNode> {
        let marker = format!("owned-fragments:{}", root.identity()?);
        let key = format!("{marker}:{}", reference.identity()?);
        let cache = context.resolved_nodes().pin();
        if cache.get(&marker).is_none() {
            let mut resources = vec![root];
            let mut stack = Vec::new();
            while let Some(resource) = resources.pop() {
                if resource["resourceType"].as_str() == Some("Bundle") {
                    resources.extend(
                        resource["entry"]
                            .as_array()
                            .unwrap_or_default()
                            .iter()
                            .filter_map(|entry| entry.get("resource")),
                    );
                    continue;
                }
                let Some(contained) = resource["contained"].as_array() else {
                    continue;
                };
                let mut targets = std::collections::HashMap::new();
                for item in contained {
                    if let Some(id) = item["id"].as_str() {
                        // Preserve ambiguity even when a third resource repeats the ID.
                        targets
                            .entry(id)
                            .and_modify(|target| *target = None)
                            .or_insert(Some(item));
                    }
                }
                // A bare '#' points back to the container only from inside
                // its contained subtree. A named fragment can occur in either.
                stack.extend(
                    resource
                        .entries()
                        .map(|(field, node)| (node, field == "contained")),
                );
                while let Some((node, inside)) = stack.pop() {
                    if let Some(items) = node.as_array() {
                        stack.extend(items.iter().map(|child| (child, inside)));
                        continue;
                    }
                    if let Some(id) = node["reference"].as_str().and_then(|r| r.strip_prefix('#'))
                        && let Some(identity) = node.identity()
                    {
                        let target = if id.is_empty() {
                            inside.then_some(resource)
                        } else {
                            targets.get(id).copied().flatten()
                        };
                        if let Some(target) = target {
                            cache.insert(format!("{marker}:{identity}"), target.clone());
                        }
                    }
                    stack.extend(node.entries().map(|(_, child)| (child, inside)));
                }
            }
            // Keep the tree alive as long as we use allocation identities.
            cache.insert(marker, root.clone());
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
        if reference == "#" {
            let FhirPathValue::Resource(node, ..) = source else {
                return None;
            };
            let root = context
                .get_variable("%rootResource")
                .or_else(|| context.root_resource_value())?;
            return self.owned_fragment(root.unwrap_json()?, node, context);
        }
        // In a prepared invariant the focus can be a Reference or a
        // contained sibling. Named fragments and REST references to the
        // host must resolve against the same root in both cases.
        let host_root = if reference.starts_with('#') || reference.contains('/') {
            context.get_variable("%rootResource")
        } else {
            None
        };
        if let Some(id) = reference.strip_prefix('#')
            && let Some(FhirPathValue::Resource(root, ..)) = &host_root
            && root["resourceType"].as_str() == Some("Bundle")
        {
            if let FhirPathValue::Resource(node, ..) = source
                && let Some(target) = self.owned_fragment(root, node, context)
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

        if !reference.starts_with('#') && (reference.contains(':') || reference.contains('/')) {
            if let Some(target) = self.bundle_entry(reference, source, context) {
                return Some(target);
            }
            if reference.contains(':') {
                return None;
            }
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
        let mut root_resource_opt = host_root
            .or_else(|| context.root_resource_value())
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
                let (kind, tail) = reference.split_once('/')?;
                // Bundle resolution above owns all entry aliases and history.
                if kind == "Bundle" || resource_json["resourceType"].as_str() != Some(kind) {
                    return None;
                }
                let id = match tail.split_once('/') {
                    None => tail,
                    Some((id, history)) => {
                        let version = history.strip_prefix("_history/")?;
                        if version.is_empty()
                            || version.contains('/')
                            || resource_json["meta"]["versionId"].as_str() != Some(version)
                        {
                            return None;
                        }
                        id
                    }
                };
                return (!id.is_empty() && resource_json["id"].as_str() == Some(id))
                    .then(|| resource_json.clone());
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
        if id.contains('/') {
            // read(Type, id) has no version argument.
            return None;
        }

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
                    // Ambiguous and base-scoped misses must stay unresolved.
                    Some(FhirNode::Null) => continue,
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
