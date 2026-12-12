//! Equivalent (~) operator implementation
//!
//! Implements FHIRPath equivalence comparison which is similar to equality
//! but has different handling of empty values and string case sensitivity.

use async_trait::async_trait;
use rust_decimal::Decimal;
use std::sync::Arc;

use crate::core::model_provider::TypeInfo;
use crate::core::node::FhirNode;
use crate::core::{Collection, FhirPathType, FhirPathValue, Result, TypeSignature};
use crate::evaluator::functions::type_checking::type_match::runtime_type;
use crate::evaluator::operator_registry::{
    Associativity, EmptyPropagation, OperationEvaluator, OperatorMetadata, OperatorSignature,
};
use crate::evaluator::quantity_utils;
use crate::evaluator::{EvaluationContext, EvaluationResult};

/// Equivalent operator evaluator
pub struct EquivalentOperatorEvaluator {
    metadata: OperatorMetadata,
}

impl Default for EquivalentOperatorEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl EquivalentOperatorEvaluator {
    /// Create a new equivalent operator evaluator
    pub fn new() -> Self {
        Self {
            metadata: create_equivalent_metadata(),
        }
    }

    /// Create an Arc-wrapped instance for registry registration
    pub fn create() -> Arc<dyn OperationEvaluator> {
        Arc::new(Self::new())
    }

    /// Compare a FHIR Resource (quantity) with a FHIRPath quantity
    fn compare_fhir_quantity_with_fhirpath_quantity(
        &self,
        fhir_json: &crate::core::node::FhirNode,
        type_info: &TypeInfo,
        fhirpath_value: Decimal,
        fhirpath_unit: &Option<String>,
        fhirpath_calendar_unit: &Option<crate::core::CalendarUnit>,
    ) -> Option<bool> {
        // Check if this is a FHIR Quantity resource
        if type_info.type_name == "Quantity" || type_info.name.as_deref() == Some("Quantity") {
            // Extract value and code from FHIR quantity
            let fhir_value = fhir_json.get("value")?;
            let fhir_code = fhir_json.get("code")?.as_str()?;

            // Convert FHIR value to Decimal (could be integer, float, or string)
            let fhir_decimal = if let Some(decimal) = fhir_value.as_decimal() {
                decimal
            } else {
                return Some(false); // Invalid value type
            };

            // Use quantity utilities for comparison
            match crate::evaluator::quantity_utils::are_quantities_equivalent(
                fhir_decimal,
                &Some(fhir_code.to_string()),
                &None, // FHIR quantities don't have calendar units
                fhirpath_value,
                fhirpath_unit,
                fhirpath_calendar_unit,
            ) {
                Ok(result) => Some(result),
                Err(_) => Some(false),
            }
        } else {
            // Not a quantity, not equivalent
            Some(false)
        }
    }

    /// Compare two FhirPathValues for equivalence
    fn compare_values(&self, left: &FhirPathValue, right: &FhirPathValue) -> Option<bool> {
        match (left, right) {
            // Boolean equivalence
            (FhirPathValue::Boolean(l, _, _), FhirPathValue::Boolean(r, _, _)) => Some(l == r),

            (FhirPathValue::String(l, ..), FhirPathValue::String(r, ..)) => {
                Some(text_equivalent(l, r))
            }
            (FhirPathValue::Integer(l, ..), FhirPathValue::Integer(r, ..)) => Some(l == r),
            (FhirPathValue::Decimal(l, ..), FhirPathValue::Decimal(r, ..)) => {
                Some(decimal_equivalent(*l, *r))
            }
            (FhirPathValue::Integer(i, ..), FhirPathValue::Decimal(d, ..))
            | (FhirPathValue::Decimal(d, ..), FhirPathValue::Integer(i, ..)) => {
                Some(decimal_equivalent(Decimal::from(*i), *d))
            }

            // Date equivalence (considering precision)
            (FhirPathValue::Date(l, _, _), FhirPathValue::Date(r, _, _)) => {
                // For equivalence, dates should match considering their precision
                // This is a simplified implementation - the full spec requires more complex precision handling
                Some(l == r)
            }

            // DateTime equivalence (considering precision and timezone normalization)
            (FhirPathValue::DateTime(l, _, _), FhirPathValue::DateTime(r, _, _)) => {
                // For equivalence, datetimes should match considering their precision
                // This is a simplified implementation - the full spec requires timezone normalization
                Some(l == r)
            }

            // A Date converts to a DateTime (FHIRPath's implicit conversion);
            // at different precisions they are not equivalent.
            (FhirPathValue::Date(d, _, _), FhirPathValue::DateTime(dt, _, _))
            | (FhirPathValue::DateTime(dt, _, _), FhirPathValue::Date(d, _, _)) => {
                Some(crate::core::temporal::PrecisionDateTime::from_date(d) == *dt)
            }

            // Time equivalence
            (FhirPathValue::Time(l, _, _), FhirPathValue::Time(r, _, _)) => Some(l == r),

            // A number meets a quantity as a quantity with the unit '1' (`23 ~ 23 '1'`).
            (
                FhirPathValue::Integer(..) | FhirPathValue::Decimal(..),
                FhirPathValue::Quantity { .. },
            )
            | (
                FhirPathValue::Quantity { .. },
                FhirPathValue::Integer(..) | FhirPathValue::Decimal(..),
            ) => self.compare_values(
                &quantity_utils::number_as_quantity(left),
                &quantity_utils::number_as_quantity(right),
            ),

            // Quantity equivalence (with unit normalization)
            (
                FhirPathValue::Quantity {
                    value: lv,
                    unit: lu,
                    code: lcode,
                    calendar_unit: lc,
                    ..
                },
                FhirPathValue::Quantity {
                    value: rv,
                    unit: ru,
                    code: rcode,
                    calendar_unit: rc,
                    ..
                },
            ) => {
                // Use the quantity utilities for proper unit conversion
                // Pass the code fields for UCUM-aware comparison
                match quantity_utils::are_quantities_equivalent_with_codes(
                    *lv,
                    lu,
                    lcode.as_deref(),
                    lc,
                    *rv,
                    ru,
                    rcode.as_deref(),
                    rc,
                ) {
                    Ok(result) => Some(result),
                    Err(_) => Some(false), // Conversion failed, not equivalent
                }
            }

            // FHIR Resource (Quantity) vs FHIRPath Quantity equivalence
            (
                FhirPathValue::Resource(json, type_info, _),
                FhirPathValue::Quantity {
                    value: rv,
                    unit: ru,
                    calendar_unit: rc,
                    ..
                },
            ) => self.compare_fhir_quantity_with_fhirpath_quantity(json, type_info, *rv, ru, rc),
            (
                FhirPathValue::Quantity {
                    value: lv,
                    unit: lu,
                    calendar_unit: lc,
                    ..
                },
                FhirPathValue::Resource(json, type_info, _),
            ) => self.compare_fhir_quantity_with_fhirpath_quantity(json, type_info, *lv, lu, lc),

            (FhirPathValue::Collection(l), FhirPathValue::Collection(r)) => {
                Some(self.collections_equivalent(l, r))
            }
            (FhirPathValue::Resource(a, ..), FhirPathValue::Resource(b, ..)) => {
                Some(runtime_type(left) == runtime_type(right) && nodes_equivalent(a, b))
            }

            // Different types - for equivalence, this depends on the specific types
            // Some types can be equivalent (e.g., integer and decimal), others cannot
            _ => Some(false),
        }
    }

    fn collections_equivalent(&self, left: &Collection, right: &Collection) -> bool {
        equivalent_items(left.values(), right.values(), |a, b| {
            self.compare_values(a, b) == Some(true)
        })
    }
}

// FHIRPath §1.6.1.2.3: each Unicode whitespace character counts as one
// space. Compare streams so case folding never requires a copy of either string.
fn text_equivalent(a: &str, b: &str) -> bool {
    fn normalized(text: &str) -> impl Iterator<Item = char> + '_ {
        text.chars()
            .flat_map(|c| if c.is_whitespace() { ' ' } else { c }.to_lowercase())
    }
    a.eq_ignore_ascii_case(b) || normalized(a).eq(normalized(b))
}

fn decimal_equivalent(a: Decimal, b: Decimal) -> bool {
    let precision = a.normalize().scale().min(b.normalize().scale());
    a.round_dp(precision) == b.round_dp(precision)
}

// Traverse the shared JSON nodes directly. Field names and resource types
// remain case sensitive. Primitive child values use the same rules as roots.
fn nodes_equivalent(a: &FhirNode, b: &FhirNode) -> bool {
    use FhirNode::*;
    match (a, b) {
        (Object(left), Object(right)) => {
            Arc::ptr_eq(left, right)
                || (left.len() == right.len()
                    && left.iter().all(|(key, child)| {
                        b.get(key).is_some_and(|other| {
                            if key.as_ref() == "resourceType" {
                                child == other
                            } else {
                                nodes_equivalent(child, other)
                            }
                        })
                    }))
        }
        (Array(left), Array(right)) => {
            Arc::ptr_eq(left, right) || equivalent_items(left, right, nodes_equivalent)
        }
        (Str(left), Str(right)) => text_equivalent(left, right),
        (Number(_) | Decimal(..), Number(_) | Decimal(..)) => {
            match (a.as_decimal(), b.as_decimal()) {
                (Some(l), Some(r)) => decimal_equivalent(l, r),
                _ => a == b,
            }
        }
        _ => a == b,
    }
}

/// Match items one-to-one, ignoring order but respecting multiplicity. Decimal
/// equivalence can be non-transitive (1 matches both 1.2 and 1.3). If a direct
/// match would block another item, use an augmenting path to reassign pairs.
/// Already aligned collections and singletons allocate nothing.
fn equivalent_items<T>(left: &[T], right: &[T], matches: impl Fn(&T, &T) -> bool) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let Some(first) = left.iter().zip(right).position(|(a, b)| !matches(a, b)) else {
        return true;
    };
    let n = left.len();
    if n == 1 {
        return false;
    }
    let mut owner: Vec<Option<usize>> = (0..n).map(|i| (i < first).then_some(i)).collect();
    let mut left_slot = owner.clone();
    let mut previous = vec![None; n];
    let mut queue = Vec::with_capacity(n);
    for start in first..n {
        previous.fill(None);
        queue.clear();
        queue.push(start);
        let mut head = 0;
        'search: loop {
            let Some(&i) = queue.get(head) else {
                return false;
            };
            head += 1;
            for j in 0..n {
                if previous[j].is_some() || !matches(&left[i], &right[j]) {
                    continue;
                }
                previous[j] = Some(i);
                if let Some(next) = owner[j] {
                    queue.push(next);
                    continue;
                }
                // Walk from the free right-hand item back to the new left item.
                let mut slot = j;
                loop {
                    let item = previous[slot].expect("visited right-hand item");
                    let old = left_slot[item].replace(slot);
                    owner[slot] = Some(item);
                    let Some(old) = old else {
                        break 'search;
                    };
                    slot = old;
                }
            }
        }
    }
    true
}

#[async_trait]
impl OperationEvaluator for EquivalentOperatorEvaluator {
    async fn evaluate(
        &self,
        __input: Collection,
        _context: &EvaluationContext,
        left: Collection,
        right: Collection,
    ) -> Result<EvaluationResult> {
        self.evaluate_sync(__input, _context, left, right)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(
        &self,
        __input: Collection,
        _context: &EvaluationContext,
        left: Collection,
        right: Collection,
    ) -> Result<EvaluationResult> {
        Ok(EvaluationResult {
            value: Collection::single(FhirPathValue::boolean(
                self.collections_equivalent(&left, &right),
            )),
        })
    }

    fn metadata(&self) -> &OperatorMetadata {
        &self.metadata
    }
}

/// Create metadata for the equivalent operator
fn create_equivalent_metadata() -> OperatorMetadata {
    let signature = TypeSignature::polymorphic(
        vec![FhirPathType::Any, FhirPathType::Any],
        FhirPathType::Boolean,
    );

    OperatorMetadata {
        name: "~".to_string(),
        description: "Equivalence comparison with normalization and special empty handling"
            .to_string(),
        signature: OperatorSignature {
            signature,
            overloads: vec![],
        },
        empty_propagation: EmptyPropagation::Custom, // Equivalence has special empty handling
        deterministic: true,
        precedence: 5, // FHIRPath equivalence precedence (same as equality)
        associativity: Associativity::Left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Collection;

    #[tokio::test]
    async fn test_equivalent_boolean() {
        let evaluator = EquivalentOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        let left = vec![FhirPathValue::boolean(true)];
        let right = vec![FhirPathValue::boolean(true)];

        let result = evaluator
            .evaluate(Collection::empty(), &context, left.into(), right.into())
            .await
            .unwrap();

        assert_eq!(result.value.len(), 1);
        assert_eq!(result.value.first().unwrap().as_boolean(), Some(true));
    }

    #[tokio::test]
    async fn test_equivalent_strings_case_insensitive() {
        let evaluator = EquivalentOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        let left = vec![FhirPathValue::string("Hello".to_string())];
        let right = vec![FhirPathValue::string("HELLO".to_string())];

        let result = evaluator
            .evaluate(Collection::empty(), &context, left.into(), right.into())
            .await
            .unwrap();

        assert_eq!(result.value.len(), 1);
        assert_eq!(result.value.first().unwrap().as_boolean(), Some(true));
    }

    #[tokio::test]
    async fn test_equivalent_strings_whitespace_normalized() {
        let evaluator = EquivalentOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        // Every whitespace character is equivalent to every other, but runs are not
        // collapsed and the ends are not trimmed (FHIRPath §1.6.1.2.3).
        for (left, right, expected) in [
            ("a b", "A\tB", true),
            ("a\nb", "a b", true),
            ("a     b", "a b", false),
            ("  hello  ", "hello", false),
        ] {
            let result = evaluator
                .evaluate(
                    Collection::empty(),
                    &context,
                    vec![FhirPathValue::string(left.to_string())].into(),
                    vec![FhirPathValue::string(right.to_string())].into(),
                )
                .await
                .unwrap();
            assert_eq!(
                result.value.first().unwrap().as_boolean(),
                Some(expected),
                "{left:?} ~ {right:?}"
            );
        }
    }

    #[tokio::test]
    async fn test_equivalent_both_empty() {
        let evaluator = EquivalentOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        let left = vec![];
        let right = vec![];

        let result = evaluator
            .evaluate(Collection::empty(), &context, left.into(), right.into())
            .await
            .unwrap();

        assert_eq!(result.value.len(), 1);
        assert_eq!(result.value.first().unwrap().as_boolean(), Some(true));
    }

    #[tokio::test]
    async fn test_equivalent_one_empty() {
        let evaluator = EquivalentOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        let left = vec![FhirPathValue::integer(42)];
        let right = vec![]; // Empty collection

        let result = evaluator
            .evaluate(Collection::empty(), &context, left.into(), right.into())
            .await
            .unwrap();

        assert_eq!(result.value.len(), 1);
        assert_eq!(result.value.first().unwrap().as_boolean(), Some(false));
    }
}
