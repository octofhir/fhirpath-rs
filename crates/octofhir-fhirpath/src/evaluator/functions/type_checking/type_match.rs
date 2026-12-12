//! Type specifiers refer to runtime types, not to the representation that
//! would result from a conversion. Resolve once per call, then match by reference.
use std::borrow::Cow;

use crate::ast::ExpressionNode;
use crate::core::error_code::ErrorCode;
use crate::core::model_provider::utils::{base_type_name, type_namespace};
use crate::core::{Collection, FhirPathError, FhirPathValue, ModelProvider, Result};

pub fn type_argument(arg: &ExpressionNode, error: ErrorCode) -> Result<Cow<'_, str>> {
    match arg {
        ExpressionNode::Identifier(id) => return Ok(Cow::Borrowed(&id.name)),
        ExpressionNode::PropertyAccess(access) => {
            if let ExpressionNode::Identifier(base) = access.object.as_ref() {
                return Ok(Cow::Owned(format!("{}.{}", base.name, access.property)));
            }
        }
        _ => {}
    }
    Err(FhirPathError::evaluation_error(
        error,
        "Expected an optionally qualified type identifier",
    ))
}

/// A model primitive retains its declared type even when stored as a Rust
/// string or number. The JSON discriminator takes precedence over a generic
/// Resource type on polymorphic paths such as Bundle.entry.resource.
pub fn runtime_type(value: &FhirPathValue) -> (&str, &str) {
    use FhirPathValue::*;
    let info = value.type_info();
    let name = info.name.as_deref().unwrap_or(&info.type_name);
    let name = name.strip_prefix("FHIR.").unwrap_or(name);
    if let Resource(node, ..) = value {
        if let Some(resource_type) = node.get("resourceType").and_then(|node| node.as_str()) {
            return ("FHIR", resource_type);
        }
        return (info.namespace.as_deref().unwrap_or("FHIR"), name);
    }
    if info.namespace.as_deref() == Some("FHIR") {
        let name = match value {
            Boolean(..) => "boolean",
            Integer(..) if !matches!(name, "positiveInt" | "unsignedInt" | "integer64") => {
                "integer"
            }
            Decimal(..) => "decimal",
            String(..) if name == "String" => "string",
            Date(..) => "date",
            DateTime(..) if name != "instant" => "dateTime",
            Time(..) => "time",
            Quantity { .. } if name.is_empty() || name == "Unknown" => "Quantity",
            _ => name,
        };
        return ("FHIR", name);
    }
    (
        "System",
        info.type_name
            .strip_prefix("System.")
            .unwrap_or(&info.type_name),
    )
}

pub struct TypeTarget<'a> {
    namespace: &'static str,
    name: &'a str,
}

impl<'a> TypeTarget<'a> {
    pub async fn resolve(name: &'a str, model: &dyn ModelProvider) -> Option<Self> {
        Some(Self {
            namespace: type_namespace(model, name).await?,
            name: base_type_name(name),
        })
    }

    pub async fn require(
        name: &'a str,
        model: &dyn ModelProvider,
        error: ErrorCode,
    ) -> Result<Self> {
        Self::resolve(name, model).await.ok_or_else(|| {
            FhirPathError::evaluation_error(error, format!("Invalid type name: {name}"))
        })
    }

    pub fn matches(&self, value: &FhirPathValue, model: &dyn ModelProvider) -> bool {
        let (namespace, actual) = runtime_type(value);
        if self.namespace == "System" && self.name == "Any" {
            return true;
        }
        if self.namespace != namespace {
            return false;
        }
        if self.name == actual {
            return true;
        }
        if namespace != "FHIR" {
            return false;
        }
        // Built-in primitive ancestry is needed with lightweight providers.
        model.is_type_derived_from(actual, self.name)
            || matches!(
                (actual, self.name),
                (
                    "code" | "id" | "markdown" | "uri" | "url" | "canonical" | "oid" | "uuid",
                    "string"
                ) | ("url" | "canonical" | "uuid" | "oid", "uri")
            )
    }

    /// as() and ofType() retain the original values and their element metadata.
    /// For FHIR string primitives a cast requires the declared string type.
    /// For instance, a code can pass is(string) without being a string element.
    pub fn filter(&self, input: Collection, model: &dyn ModelProvider) -> Collection {
        let matches = |value: &FhirPathValue| {
            if self.namespace == "FHIR" && self.name == "string" {
                runtime_type(value) == ("FHIR", "string")
            } else {
                self.matches(value, model)
            }
        };
        let ordered = input.is_ordered();
        if input.len() <= 1 {
            return if input.first().is_some_and(matches) {
                input
            } else {
                Collection::empty_with_ordering(ordered)
            };
        }
        let mut items = input.into_vec();
        items.retain(matches);
        Collection::from_values_with_ordering(items, ordered)
    }
}
