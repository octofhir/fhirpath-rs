//! Keep projected strings and primitive extensions in the input tree until a caller asks for owned
//! values. The public primitive representation stays independent of the tree.
use super::{FhirPathValue, WrappedExtension, WrappedPrimitiveElement};
use crate::core::node::FhirNode;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Default)]
pub struct PendingExtensions(Vec<(usize, Arc<[FhirNode]>)>);

impl PendingExtensions {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Reserve only after seeing metadata on the first sibling. Sparse
    /// projections with no extensions never allocate this buffer.
    pub(crate) fn reserve_siblings(&mut self, additional: usize) {
        if !self.0.is_empty() {
            self.0.reserve_exact(additional.min(128));
        }
    }

    /// Record the output position, which can differ from the JSON array
    /// position when a null slot is skipped. Keep only the extension array.
    pub(crate) fn record(&mut self, index: usize, node: &FhirNode) -> WrappedPrimitiveElement {
        if let Some(FhirNode::Array(items)) = node.get("extension")
            && !items.is_empty()
        {
            self.0.push((index, items.clone()));
        }
        WrappedPrimitiveElement::new()
    }
}

/// A string projection owns only references to immutable input text. Keep
/// metadata presence separate: even an empty primitive element is observable.
pub(super) struct SharedString {
    pub text: Arc<str>,
    other_type: Option<Arc<super::TypeInfo>>,
    has_element: bool,
}

/// Most projections have a single declared type. Retain it once until
/// materialization, with per-item overrides for heterogeneous parents.
#[derive(Default)]
pub struct SharedStrings {
    common: Option<Arc<super::TypeInfo>>,
    items: Vec<SharedString>,
}

impl SharedStrings {
    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn reserve_exact(&mut self, additional: usize) {
        self.items.reserve_exact(additional);
    }

    pub(crate) fn reserve(&mut self, additional: usize) {
        self.items.reserve(additional);
    }

    pub(crate) fn push(&mut self, text: &Arc<str>, ty: &Arc<super::TypeInfo>, has_element: bool) {
        let common = self.common.get_or_insert_with(|| ty.clone());
        self.items.push(SharedString {
            text: text.clone(),
            other_type: (!Arc::ptr_eq(common, ty)).then(|| ty.clone()),
            has_element,
        });
    }

    pub(crate) fn into_values(self) -> impl Iterator<Item = FhirPathValue> {
        let common = self.common.expect("nonempty string projection");
        self.items.into_iter().map(move |s| s.value(&common))
    }
}

impl SharedString {
    fn value(&self, common: &Arc<super::TypeInfo>) -> FhirPathValue {
        FhirPathValue::String(
            self.text.as_ref().to_owned(),
            self.other_type.as_ref().unwrap_or(common).clone(),
            self.has_element.then(WrappedPrimitiveElement::new),
        )
    }
}

pub(super) enum Values {
    Owned(Vec<FhirPathValue>),
    Strings(SharedStrings),
}

impl Values {
    fn len(&self) -> usize {
        match self {
            Self::Owned(values) => values.len(),
            Self::Strings(strings) => strings.len(),
        }
    }

    fn cloned_at(&self, index: usize) -> FhirPathValue {
        match self {
            Self::Owned(values) => values[index].clone(),
            Self::Strings(strings) => strings.items[index]
                .value(strings.common.as_ref().expect("nonempty string projection")),
        }
    }
}

struct Projection {
    values: Values,
    extensions: PendingExtensions,
}

impl Projection {
    fn materialize(self) -> Vec<FhirPathValue> {
        let mut values = Vec::new();
        self.append_to(&mut values);
        values
    }

    fn append_to(self, target: &mut Vec<FhirPathValue>) {
        let start = target.len();
        match self.values {
            Values::Owned(values) if start == 0 => *target = values,
            Values::Owned(values) => target.extend(values),
            Values::Strings(strings) if target.capacity() == 0 => {
                *target = strings.into_values().collect()
            }
            Values::Strings(strings) => target.extend(strings.into_values()),
        }
        // Pending indices are relative to this projection, not the entire select result.
        let appended = &mut target[start..];
        for (index, nodes) in self.extensions.0 {
            if let Some(element) = appended[index].primitive_slot_mut() {
                element
                    .get_or_insert_with(WrappedPrimitiveElement::new)
                    .extensions = parse_extensions(&nodes);
            }
        }
    }
}

pub(super) struct Deferred {
    pub(super) len: usize,
    // Move the original buffer into the shared, stable slice exactly once.
    // The lock is never needed for reads after initialization.
    pending: Mutex<Option<Projection>>,
    ready: OnceLock<Vec<FhirPathValue>>,
}

impl Deferred {
    pub(super) fn new(values: Values, extensions: PendingExtensions) -> Self {
        Self {
            len: values.len(),
            pending: Mutex::new(Some(Projection { values, extensions })),
            ready: OnceLock::new(),
        }
    }

    pub(super) fn values(&self) -> &[FhirPathValue] {
        self.ready.get_or_init(|| {
            let projection = self.pending.lock().unwrap().take().unwrap();
            projection.materialize()
        })
    }

    pub(super) fn with_strings<T>(&self, read: impl FnOnce(&[SharedString]) -> T) -> Option<T> {
        let guard = self.pending.try_lock().ok()?;
        match &guard.as_ref()?.values {
            Values::Strings(strings) => Some(read(&strings.items)),
            Values::Owned(_) => None,
        }
    }

    /// Clone a single result without forcing unrelated primitive metadata.
    pub(super) fn cloned_at(&self, index: usize) -> Option<FhirPathValue> {
        if index >= self.len {
            return None;
        }
        if let Ok(guard) = self.pending.try_lock()
            && let Some(projection) = guard.as_ref()
        {
            let mut value = projection.values.cloned_at(index);
            // Entries are appended in output order, omitting plain values.
            let entries = &projection.extensions.0;
            if let Ok(pos) = entries.binary_search_by_key(&index, |(i, _)| *i)
                && let Some(slot) = value.primitive_slot_mut()
            {
                slot.get_or_insert_with(WrappedPrimitiveElement::new)
                    .extensions = parse_extensions(&entries[pos].1);
            }
            return Some(value);
        }
        self.values().get(index).cloned()
    }

    pub(super) fn into_vec(self: Arc<Self>) -> Vec<FhirPathValue> {
        let mut values = Vec::new();
        self.append_to(&mut values);
        values
    }

    /// Flatten a projection directly into the destination of select().
    pub(super) fn append_to(self: Arc<Self>, target: &mut Vec<FhirPathValue>) {
        match Arc::try_unwrap(self) {
            Ok(inner) => match inner.ready.into_inner() {
                Some(values) if target.is_empty() => *target = values,
                Some(values) => target.extend(values),
                None => inner
                    .pending
                    .into_inner()
                    .unwrap()
                    .unwrap()
                    .append_to(target),
            },
            Err(shared) => target.extend_from_slice(shared.values()),
        }
    }

    /// Plain primitive projections can filter by URL without allocating a
    /// WrappedExtension for every sibling. Mixed collections, origins and
    /// already materialized inputs use the ordinary evaluator.
    pub(super) fn extensions(&self, url: Option<&str>) -> Option<Vec<FhirPathValue>> {
        let guard = self.pending.try_lock().ok()?;
        let projection = guard.as_ref()?;
        if let Values::Owned(values) = &projection.values
            && !values.iter().all(|v| {
                matches!(
                    v,
                    FhirPathValue::Boolean(..)
                        | FhirPathValue::String(..)
                        | FhirPathValue::Integer(..)
                        | FhirPathValue::Decimal(..)
                        | FhirPathValue::Date(..)
                        | FhirPathValue::DateTime(..)
                        | FhirPathValue::Time(..)
                ) && !v.has_primitive_extensions()
                    && v.origin().is_none()
            })
        {
            return None;
        }
        let mut result = Vec::new();
        let entries = &projection.extensions.0;
        for (index, (_, nodes)) in entries.iter().enumerate() {
            // Four matching siblings suggest a dense projection. Bound the
            // reservation in case later entries carry a different URL.
            if index == 4 && result.len() == index {
                result.reserve_exact((entries.len() - index).min(128));
            }
            for node in nodes.iter().filter(|n| n.is_object()) {
                if url.is_none_or(|url| url == extension_url(node)) {
                    let node = if normalized(node) {
                        node.clone()
                    } else {
                        parse_extension(node).to_node()
                    };
                    result.push(FhirPathValue::extension_resource(node));
                }
            }
        }
        Some(result)
    }
}

fn extension_url(node: &FhirNode) -> &str {
    node.get("url").and_then(FhirNode::as_str).unwrap_or("")
}

// Reuse an input node only when the wrapped representation would return
// exactly these fields in this order. Complex payloads, source decimals,
// extra fields and malformed extensions retain the usual conversion.
fn normalized(node: &FhirNode) -> bool {
    let Some(fields) = node.as_object() else {
        return false;
    };
    let is_url =
        |(key, value): &(Arc<str>, FhirNode)| key.as_ref() == "url" && value.as_str().is_some();
    match fields {
        [url] => is_url(url),
        [url, (key, value)] if key.starts_with("value") && is_url(url) => matches!(
            value,
            FhirNode::Bool(_) | FhirNode::Str(_) | FhirNode::Number(_) | FhirNode::Null
        ),
        [a, b] => {
            let (url, (key, value)) = if *super::URL_FIRST { (a, b) } else { (b, a) };
            is_url(url)
                && key.as_ref() == "extension"
                && value
                    .as_array()
                    .is_some_and(|items| !items.is_empty() && items.iter().all(normalized))
        }
        _ => false,
    }
}

pub fn parse_extensions(nodes: &[FhirNode]) -> Vec<WrappedExtension> {
    let mut result = Vec::with_capacity(nodes.len());
    result.extend(nodes.iter().filter(|n| n.is_object()).map(parse_extension));
    result
}

fn parse_extension(node: &FhirNode) -> WrappedExtension {
    let url = extension_url(node).to_owned();
    let mut ext = if let Some((key, value)) = node.entries().find(|(k, _)| k.starts_with("value")) {
        WrappedExtension::with_value(url, key.to_owned(), value.to_json())
    } else {
        WrappedExtension::new(url)
    };
    if let Some(nested) = node.get("extension").and_then(FhirNode::as_array) {
        ext.extensions = nested.iter().map(parse_extension).collect();
    }
    ext
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Collection;
    use serde_json::json;

    fn projected() -> Collection {
        let meta = FhirNode::from_json(&json!({"extension":[
            null,
            {"url":"a","valueString":"first"},
            {"url":"a","extension":[{"url":"child","valueBoolean":true}]},
            {"url":"b","id":"ignored","valueCoding":{"code":"c"}}
        ]}));
        let mut pending = PendingExtensions::default();
        pending.record(1, &meta);
        Collection::deferred(
            vec![FhirPathValue::boolean(false), FhirPathValue::boolean(true)],
            pending,
        )
    }

    #[test]
    fn flattening_string_projections_keeps_metadata_local_to_each_group() {
        let names = || {
            let mut strings = SharedStrings::default();
            let ty = &octofhir_fhir_model::type_constants::STRING_TYPE;
            strings.push(&Arc::from("Alice"), ty, false);
            strings.push(&Arc::from("Beth"), ty, true);
            let mut extensions = PendingExtensions::default();
            extensions.record(
                1,
                &FhirNode::from_json(&json!({
                    "extension":[{"url":"u","valueString":"second"}]
                })),
            );
            Collection::shared_strings(strings, extensions)
        };

        let mut out = vec![FhirPathValue::string("prefix")];
        let shared = names();
        names().append_to(&mut out);
        shared.clone().append_to(&mut out);
        shared.append_to(&mut out);
        assert_eq!(out.len(), 7);
        assert_eq!(out[0], FhirPathValue::string("prefix"));
        assert!(!out[0].has_primitive_extensions());
        for pair in out[1..].chunks_exact(2) {
            assert_eq!(pair[0].to_json_value(), "Alice");
            assert!(!pair[0].has_primitive_extensions());
            assert_eq!(pair[1].to_json_value(), "Beth");
            assert!(pair[1].has_primitive_extensions());
        }
    }

    #[test]
    fn selecting_one_position_leaves_other_extensions_deferred() {
        let input = projected();
        assert!(input.select_at(2).is_empty());
        assert!(!input.select_at(0)[0].has_primitive_extensions());
        let selected = input.select_at(1);
        assert!(selected[0].has_primitive_extensions());
        assert_eq!(input.projected_extensions(None).unwrap().len(), 3);
        assert_eq!(selected[0], input[1]);
        assert_eq!(input.select_at(1), selected);
    }

    #[test]
    fn direct_lookup_matches_materialization_without_forcing_it() {
        let values = projected();
        assert_eq!(values.len(), 2);
        assert!(
            values
                .projected_extensions(Some("missing"))
                .unwrap()
                .is_empty()
        );
        let matches = values.projected_extensions(Some("a")).unwrap();
        assert_eq!(matches.len(), 2);
        let all = values.projected_extensions(None).unwrap();
        let ext = &values
            .last()
            .unwrap()
            .wrapped_primitive_element()
            .unwrap()
            .extensions;
        assert_eq!(ext.len(), 3);
        for (value, wrapped) in all.iter().zip(ext) {
            assert_eq!(value.to_json_value(), wrapped.to_json());
        }
        assert_eq!(all.len(), ext.len());
        assert!(values.projected_extensions(None).is_none());
        assert_eq!(values, Collection::from_values(projected().into_vec()));
    }

    #[test]
    fn concurrent_readers_share_the_same_slice_and_push_detaches() {
        let values = projected();
        let mut copy = values.clone();
        std::thread::scope(|scope| {
            let reader = scope.spawn(|| values.values());
            let other = copy.values();
            assert!(std::ptr::eq(other, reader.join().unwrap()));
        });
        copy.push(FhirPathValue::integer(1));
        assert_eq!(copy.len(), 3);
        assert_eq!(values.len(), 2);
        assert!(copy.get(1).unwrap().has_primitive_extensions());
        let mut out = vec![FhirPathValue::integer(0)];
        projected().append_to(&mut out);
        assert!(out[2].has_primitive_extensions());
    }
}
