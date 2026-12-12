//! Integer division (div) operator implementation
//!
//! Implements FHIRPath integer division for numeric types.

use async_trait::async_trait;
use rust_decimal::Decimal;
use std::sync::Arc;

use crate::core::{Collection, FhirPathType, FhirPathValue, Result, TypeSignature};
use crate::evaluator::operator_registry::{
    Associativity, EmptyPropagation, OperationEvaluator, OperatorMetadata, OperatorSignature,
};
use crate::evaluator::{EvaluationContext, EvaluationResult};

/// Integer division operator evaluator
pub struct IntegerDivideOperatorEvaluator {
    metadata: OperatorMetadata,
}

impl Default for IntegerDivideOperatorEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl IntegerDivideOperatorEvaluator {
    /// Create a new integer division operator evaluator
    pub fn new() -> Self {
        Self {
            metadata: create_integer_divide_metadata(),
        }
    }

    /// Create an Arc-wrapped instance for registry registration
    pub fn create() -> Arc<dyn OperationEvaluator> {
        Arc::new(Self::new())
    }

    /// Divide exact mantissas and discard the fractional part. Dividing the
    /// Decimals first could round a value just below an integer up to it.
    /// A Decimal mantissa has 96 bits, so the signed remainder times ten
    /// always fits in i128. There are at most 28 scale digits to account for.
    fn truncated_division(left: Decimal, right: Decimal) -> Option<FhirPathValue> {
        let divisor = right.mantissa();
        let mut quotient = left.mantissa().checked_div(divisor)?;
        if left.scale() >= right.scale() {
            quotient /= 10_i128.pow(left.scale() - right.scale());
        } else {
            let mut remainder = left.mantissa() % divisor;
            for _ in left.scale()..right.scale() {
                remainder *= 10;
                quotient = quotient.checked_mul(10)?.checked_add(remainder / divisor)?;
                remainder %= divisor;
            }
        }
        i32::try_from(quotient)
            .ok()
            .map(|n| FhirPathValue::integer(n.into()))
    }

    fn integer_divide_values(
        &self,
        left: &FhirPathValue,
        right: &FhirPathValue,
    ) -> Option<FhirPathValue> {
        match (left, right) {
            (FhirPathValue::Integer(l, _, _), FhirPathValue::Integer(r, _, _)) => l
                .checked_div(*r)
                .and_then(|v| FhirPathValue::integer_result(v, left, right)),
            (FhirPathValue::Decimal(l, _, _), FhirPathValue::Decimal(r, _, _)) => {
                Self::truncated_division(*l, *r)
            }
            (FhirPathValue::Integer(l, _, _), FhirPathValue::Decimal(r, _, _)) => {
                Self::truncated_division(Decimal::from(*l), *r)
            }
            (FhirPathValue::Decimal(l, _, _), FhirPathValue::Integer(r, _, _)) => {
                Self::truncated_division(*l, Decimal::from(*r))
            }
            _ => None,
        }
    }
}

#[async_trait]
impl OperationEvaluator for IntegerDivideOperatorEvaluator {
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
        let Some((left_value, right_value)) = super::singleton_operands("div", &left, &right)?
        else {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        };

        match self.integer_divide_values(left_value, right_value) {
            Some(result) => Ok(EvaluationResult {
                value: Collection::single(result),
            }),
            None => Ok(EvaluationResult {
                value: Collection::empty(),
            }),
        }
    }

    fn metadata(&self) -> &OperatorMetadata {
        &self.metadata
    }
}

/// Create metadata for the integer division operator
fn create_integer_divide_metadata() -> OperatorMetadata {
    let signature = TypeSignature::polymorphic(
        vec![FhirPathType::Any, FhirPathType::Any],
        FhirPathType::Integer, // Always returns Integer
    );

    OperatorMetadata {
        name: "div".to_string(),
        description: "Integer division (truncates result to integer)".to_string(),
        signature: OperatorSignature {
            signature,
            overloads: vec![
                TypeSignature::new(
                    vec![FhirPathType::Integer, FhirPathType::Integer],
                    FhirPathType::Integer,
                ),
                TypeSignature::new(
                    vec![FhirPathType::Decimal, FhirPathType::Decimal],
                    FhirPathType::Integer,
                ),
                TypeSignature::new(
                    vec![FhirPathType::Integer, FhirPathType::Decimal],
                    FhirPathType::Integer,
                ),
                TypeSignature::new(
                    vec![FhirPathType::Decimal, FhirPathType::Integer],
                    FhirPathType::Integer,
                ),
            ],
        },
        empty_propagation: EmptyPropagation::Propagate,
        deterministic: true,
        precedence: 8, // FHIRPath multiplication/division precedence
        associativity: Associativity::Left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Collection;

    #[tokio::test]
    async fn test_integer_divide() {
        let evaluator = IntegerDivideOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        let left = vec![FhirPathValue::integer(17)];
        let right = vec![FhirPathValue::integer(5)];

        let result = evaluator
            .evaluate(Collection::empty(), &context, left.into(), right.into())
            .await
            .unwrap();

        assert_eq!(result.value.len(), 1);
        assert_eq!(result.value.first().unwrap().as_integer(), Some(3));
    }

    #[tokio::test]
    async fn test_integer_divide_decimals() {
        let evaluator = IntegerDivideOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        let left = vec![FhirPathValue::decimal(Decimal::new(178, 1))];
        let right = vec![FhirPathValue::decimal(Decimal::new(52, 1))];

        let result = evaluator
            .evaluate(Collection::empty(), &context, left.into(), right.into())
            .await
            .unwrap();

        assert_eq!(result.value.len(), 1);
        assert_eq!(result.value.first().unwrap().as_integer(), Some(3)); // 17.8 / 5.2 = 3.423... truncated to 3
    }

    #[tokio::test]
    async fn test_integer_divide_by_zero() {
        let evaluator = IntegerDivideOperatorEvaluator::new();
        let context = EvaluationContext::new(
            Collection::empty(),
            std::sync::Arc::new(crate::core::types::test_utils::create_test_model_provider()),
            None,
            None,
            None,
        );

        let left = vec![FhirPathValue::integer(10)];
        let right = vec![FhirPathValue::integer(0)];

        let result = evaluator
            .evaluate(Collection::empty(), &context, left.into(), right.into())
            .await
            .unwrap();

        // Integer division by zero returns empty collection per FHIRPath spec
        assert_eq!(result.value.len(), 0);
    }
}
