//! Negate (-) unary operator implementation
//!
//! Implements FHIRPath arithmetic negation for numeric types.

use async_trait::async_trait;
use std::sync::Arc;

use crate::core::{Collection, FhirPathType, FhirPathValue, Result, TypeSignature};
use crate::evaluator::operator_registry::{
    Associativity, EmptyPropagation, OperationEvaluator, OperatorMetadata, OperatorSignature,
};
use crate::evaluator::{EvaluationContext, EvaluationResult};

/// Negate unary operator evaluator
pub struct NegateOperatorEvaluator {
    metadata: OperatorMetadata,
    /// Unary `+`: the same operand rules, with the value unchanged.
    positive: bool,
}

impl NegateOperatorEvaluator {
    /// Create a new negate operator evaluator
    pub fn new() -> Self {
        Self {
            metadata: create_negate_metadata(),
            positive: false,
        }
    }

    /// An Arc-wrapped unary `+` for registry registration
    pub fn create_positive() -> Arc<dyn OperationEvaluator> {
        Arc::new(Self {
            metadata: create_negate_metadata(),
            positive: true,
        })
    }

    /// Create an Arc-wrapped instance for registry registration
    pub fn create() -> Arc<dyn OperationEvaluator> {
        Arc::new(Self::new())
    }
}

#[async_trait]
impl OperationEvaluator for NegateOperatorEvaluator {
    async fn evaluate(
        &self,
        __input: Collection,
        _context: &EvaluationContext,
        left: Collection,
        _right: Collection, // Empty for unary operations
    ) -> Result<EvaluationResult> {
        self.evaluate_sync(__input, _context, left, _right)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(
        &self,
        __input: Collection,
        _context: &EvaluationContext,
        left: Collection,
        _right: Collection, // Empty for unary operations
    ) -> Result<EvaluationResult> {
        if left.is_empty() {
            return Ok(EvaluationResult {
                value: Collection::empty(),
            });
        }

        if left.len() > 1 {
            return Err(crate::core::FhirPathError::evaluation_error(
                crate::core::error_code::FP0055,
                "A unary operator takes a single item",
            ));
        }

        let operand = &left[0];
        let result = match operand {
            FhirPathValue::Integer(..)
            | FhirPathValue::Decimal(..)
            | FhirPathValue::Quantity { .. }
                if self.positive =>
            {
                return Ok(EvaluationResult::new(left));
            }
            FhirPathValue::Integer(i, _, _) => i
                .checked_neg()
                .and_then(|n| FhirPathValue::integer_result(n, operand, operand)),
            FhirPathValue::Decimal(d, _, _) => Some(FhirPathValue::decimal(-*d)),
            FhirPathValue::Quantity { value, .. } => {
                crate::evaluator::quantity_utils::computed_quantity(operand, -*value)
            }
            _ => {
                return Err(crate::core::FhirPathError::evaluation_error(
                    crate::core::error_code::FP0055,
                    format!(
                        "Expected a numeric operand, received {}",
                        operand.type_name()
                    ),
                ));
            }
        };
        Ok(EvaluationResult::new(
            result.map_or_else(Collection::empty, Collection::single),
        ))
    }

    fn metadata(&self) -> &OperatorMetadata {
        &self.metadata
    }
}

/// Create metadata for the negate operator
fn create_negate_metadata() -> OperatorMetadata {
    let signature = TypeSignature::polymorphic(
        vec![FhirPathType::Any],
        FhirPathType::Any, // Return type depends on operand
    );

    OperatorMetadata {
        name: "-".to_string(),
        description: "Arithmetic negation operator".to_string(),
        signature: OperatorSignature {
            signature,
            overloads: vec![
                TypeSignature::new(vec![FhirPathType::Integer], FhirPathType::Integer),
                TypeSignature::new(vec![FhirPathType::Decimal], FhirPathType::Decimal),
                TypeSignature::new(vec![FhirPathType::Quantity], FhirPathType::Quantity),
            ],
        },
        empty_propagation: EmptyPropagation::Propagate,
        deterministic: true,
        precedence: 20, // High precedence for unary operators
        associativity: Associativity::Right,
    }
}

impl Default for NegateOperatorEvaluator {
    fn default() -> Self {
        Self::new()
    }
}
