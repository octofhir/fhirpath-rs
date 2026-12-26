//! FHIRPath value types - Re-export of core types with JsonValue integration
//!
//! This module provides compatibility layer for value types, integrating with our
//! consolidated implementation while maintaining compatibility with serde_json::Value.

use crate::core::types::FhirPathValue;
use async_recursion::async_recursion;
use serde_json::Value as JsonValue;

/// Extension trait for JsonValue to add FHIRPath-specific functionality
pub trait JsonValueExt {
    /// Get the inner JSON value (compatibility method)
    fn as_inner(&self) -> &JsonValue;

    /// Get an iterator over object entries
    fn object_iter(&self) -> Option<serde_json::map::Iter<'_>>;

    /// Get an iterator over array elements
    fn array_iter(&self) -> Option<std::slice::Iter<'_, JsonValue>>;

    /// Get a property from an object
    fn get_property(&self, key: &str) -> Option<&JsonValue>;

    /// Check if this JSON value represents a FHIR resource
    fn is_fhir_resource(&self) -> bool;

    /// Get the resource type if this is a FHIR resource
    fn resource_type(&self) -> Option<&str>;
}

impl JsonValueExt for JsonValue {
    fn as_inner(&self) -> &JsonValue {
        self
    }

    fn object_iter(&self) -> Option<serde_json::map::Iter<'_>> {
        self.as_object().map(|obj| obj.iter())
    }

    fn array_iter(&self) -> Option<std::slice::Iter<'_, JsonValue>> {
        self.as_array().map(|arr| arr.iter())
    }

    fn get_property(&self, key: &str) -> Option<&JsonValue> {
        self.as_object().and_then(|obj| obj.get(key))
    }

    fn is_fhir_resource(&self) -> bool {
        self.as_object()
            .and_then(|obj| obj.get("resourceType"))
            .and_then(|rt| rt.as_str())
            .is_some()
    }

    fn resource_type(&self) -> Option<&str> {
        self.as_object()
            .and_then(|obj| obj.get("resourceType"))
            .and_then(|rt| rt.as_str())
    }
}

/// Utility functions for working with JSON values in FHIRPath context
pub mod utils {
    use super::{FhirPathValue, JsonValue, async_recursion};
    use crate::core::model_provider::ModelProvider;
    use rust_decimal::Decimal;
    use std::sync::Arc;

    /// The decimal a JSON number was written as.
    ///
    /// Reads the number's text rather than its `f64` value, so `1.0` keeps
    /// its decimal place and `0.1` stays `0.1` (through `f64` it becomes
    /// `1` and `0.1000000000000000055511151231`).
    pub fn decimal_from_json_number(n: &serde_json::Number) -> Option<Decimal> {
        if let Some(n) = n.as_i64() {
            return Some(n.into());
        }
        if let Some(n) = n.as_u64() {
            return Some(n.into());
        }
        decimal_from_text(&n.to_string())
    }

    /// Parse the written decimal without rounding a mantissa or converting
    /// unsupported magnitudes to a floating-point approximation.
    pub fn decimal_from_text(text: &str) -> Option<Decimal> {
        decimal_and_scale(text).map(|(value, _)| value)
    }

    /// Return the exact amount and the source scale, including negative scales.
    pub(crate) fn decimal_and_scale(text: &str) -> Option<(Decimal, i32)> {
        let Some((mantissa, exponent)) = text.split_once(['e', 'E']) else {
            let value = Decimal::from_str_exact(text).ok()?;
            return Some((value, value.scale() as i32));
        };
        // The mantissa can have more than 28 fractional digits even when
        // the final value and its written precision fit. Accumulate only the
        // coefficient, with no allocation proportional to the exponent.
        let exponent = exponent.parse::<i32>().ok()?;
        let unsigned = mantissa.strip_prefix(['-', '+']).unwrap_or(mantissa);
        let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        let mut coefficient = 0i128;
        for digit in whole.bytes().chain(fraction.bytes()) {
            if !digit.is_ascii_digit() {
                return None;
            }
            coefficient = coefficient
                .checked_mul(10)?
                .checked_add(i128::from(digit - b'0'))?;
        }
        if mantissa.starts_with('-') {
            coefficient = -coefficient;
        }
        let scale = i32::try_from(fraction.len()).ok()?.checked_sub(exponent)?;
        if scale < 0 && coefficient != 0 {
            let places = scale.unsigned_abs();
            coefficient = coefficient.checked_mul(10i128.checked_pow(places)?)?;
        }
        let value = Decimal::try_from_i128_with_scale(coefficient, scale.max(0) as u32).ok()?;
        Some((value, scale))
    }

    /// Convert a shared node while preserving source decimals and object identity.
    pub fn node_to_fhirpath_value(node: &crate::core::node::FhirNode) -> FhirPathValue {
        use crate::core::node::FhirNode;
        match node {
            FhirNode::Decimal(value, source) => {
                let mut element = crate::core::WrappedPrimitiveElement::new();
                element.numeric_source = Some(source.clone());
                FhirPathValue::Decimal(
                    *value,
                    octofhir_fhir_model::type_constants::DECIMAL_TYPE.clone(),
                    Some(element),
                )
            }
            FhirNode::Object(_) => FhirPathValue::resource_from_node(node.clone()),
            FhirNode::Array(values) => {
                FhirPathValue::collection(values.iter().map(node_to_fhirpath_value).collect())
            }
            FhirNode::Null => FhirPathValue::Empty,
            FhirNode::Bool(value) => FhirPathValue::boolean(*value),
            FhirNode::Str(text) => FhirPathValue::string(text.as_ref()),
            FhirNode::Number(n) => number_value(n),
        }
    }

    /// Only infer a quantity when the amount can be represented. Incomplete
    /// or invalid objects remain navigable, including their original value.
    fn infer_quantity(obj: &serde_json::Map<String, JsonValue>) -> Option<FhirPathValue> {
        if obj.contains_key("resourceType") {
            return None;
        }
        let text = |key: &str| obj.get(key)?.as_str().filter(|s| !s.is_empty());
        let unit = text("unit");
        let code = text("code");
        if unit.is_none() && code.is_none() {
            return None;
        }
        let value = match obj.get("value")? {
            JsonValue::Number(n) => decimal_from_json_number(n)?,
            JsonValue::String(s) => decimal_from_text(s)?,
            _ => return None,
        };
        Some(FhirPathValue::fhir_quantity(
            value,
            unit.map(str::to_owned),
            code.map(str::to_owned),
            text("system").map(str::to_owned),
        ))
    }

    fn number_value(n: &serde_json::Number) -> FhirPathValue {
        if let Some(i) = n.as_i64() {
            FhirPathValue::integer(i)
        } else if let Some(decimal) = decimal_from_json_number(n) {
            FhirPathValue::decimal(decimal)
        } else {
            FhirPathValue::string(n.to_string())
        }
    }

    /// Convert a JsonValue to a FhirPathValue
    pub fn json_to_fhirpath_value(json: JsonValue) -> FhirPathValue {
        match json {
            JsonValue::Bool(b) => FhirPathValue::boolean(b),
            JsonValue::Number(n) => number_value(&n),
            JsonValue::String(s) => FhirPathValue::string(s),
            JsonValue::Array(arr) => {
                let values: Vec<FhirPathValue> =
                    arr.into_iter().map(json_to_fhirpath_value).collect();
                FhirPathValue::collection(values)
            }
            JsonValue::Object(ref obj) => {
                infer_quantity(obj).unwrap_or_else(|| FhirPathValue::resource(json))
            }
            JsonValue::Null => FhirPathValue::Empty,
        }
    }

    /// Like [`json_to_fhirpath_value`] but reuses an existing `Arc<JsonValue>`
    /// for the object case instead of deep-cloning the JSON out of the Arc and
    /// re-wrapping it. Use this whenever the caller already holds the value
    /// behind an `Arc` — it turns a full subtree deep-clone into a cheap Arc
    /// bump. Primitive/array inputs (rare on this path) fall back to the owned
    /// converter.
    pub fn json_to_fhirpath_value_arc(json: Arc<JsonValue>) -> FhirPathValue {
        match &*json {
            JsonValue::Object(obj) => {
                infer_quantity(obj).unwrap_or_else(|| FhirPathValue::resource_from_arc(json))
            }
            _ => json_to_fhirpath_value((*json).clone()),
        }
    }

    /// Convert a JsonValue to a FhirPathValue with proper FHIR resource typing using ModelProvider
    #[async_recursion]
    pub async fn json_to_fhirpath_value_with_model_provider(
        json: JsonValue,
        model_provider: Arc<dyn ModelProvider + Send + Sync>,
    ) -> crate::core::Result<FhirPathValue> {
        match json {
            JsonValue::Bool(b) => Ok(FhirPathValue::boolean(b)),
            JsonValue::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Ok(FhirPathValue::integer(i))
                } else if n.is_f64() {
                    let decimal = decimal_from_json_number(&n).ok_or_else(|| {
                        crate::core::FhirPathError::evaluation_error(
                            crate::core::error_code::FP0054,
                            format!("Invalid decimal value: {n}"),
                        )
                    })?;
                    Ok(FhirPathValue::decimal(decimal))
                } else {
                    Ok(FhirPathValue::string(n.to_string()))
                }
            }
            JsonValue::String(s) => Ok(FhirPathValue::string(s)),
            JsonValue::Array(arr) => {
                let mut values = Vec::new();
                for item in arr {
                    let value =
                        json_to_fhirpath_value_with_model_provider(item, model_provider.clone())
                            .await?;
                    values.push(value);
                }
                Ok(FhirPathValue::collection(values))
            }
            JsonValue::Object(ref obj) => {
                // Check if this is a FHIR resource (has resourceType property)
                if let Some(resource_type) = obj.get("resourceType").and_then(|rt| rt.as_str()) {
                    // Extract resourceType and get proper TypeInfo from ModelProvider
                    let type_info = model_provider
                        .get_type(resource_type)
                        .await
                        .map_err(|e| {
                            crate::core::FhirPathError::evaluation_error(
                                crate::core::error_code::FP0054,
                                format!("ModelProvider error getting type '{resource_type}': {e}"),
                            )
                        })?
                        .unwrap_or_else(|| crate::core::model_provider::TypeInfo {
                            type_name: resource_type.to_string(),
                            singleton: Some(true),
                            namespace: Some("FHIR".to_string()),
                            name: Some(resource_type.to_string()),
                            is_empty: Some(false),
                        });

                    // Create properly typed resource
                    Ok(FhirPathValue::Resource(
                        crate::core::node::FhirNode::from_json(&json),
                        Arc::new(type_info),
                        None,
                    ))
                } else {
                    Ok(infer_quantity(obj).unwrap_or_else(|| FhirPathValue::resource(json)))
                }
            }
            JsonValue::Null => Ok(FhirPathValue::Empty),
        }
    }

    /// Extract a path from a JSON object (dot notation)
    pub fn extract_json_path<'a>(json: &'a JsonValue, path: &str) -> Option<&'a JsonValue> {
        let mut current = json;

        for part in path.split('.') {
            current = current.as_object()?.get(part)?;
        }

        Some(current)
    }

    /// Check if a JSON value matches a type name
    pub fn json_value_type_name(value: &JsonValue) -> &'static str {
        match value {
            JsonValue::Bool(_) => "Boolean",
            JsonValue::Number(n) => {
                if n.is_i64() {
                    "Integer"
                } else {
                    "Decimal"
                }
            }
            JsonValue::String(_) => "String",
            JsonValue::Array(_) => "Array",
            JsonValue::Object(_) => "Object",
            JsonValue::Null => "Null",
        }
    }
}
