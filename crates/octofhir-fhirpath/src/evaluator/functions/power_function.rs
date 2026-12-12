//! Power function implementation
//!
//! The power function returns the input raised to the specified power.
//! Syntax: number.power(exponent)

use rust_decimal::prelude::*;
use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Power function evaluator
pub struct PowerFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl PowerFunctionEvaluator {
    /// Create a new power function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "power".to_string(),
                description: "Returns the input raised to the specified power".to_string(),
                signature: FunctionSignature {
                    input_type: "Number".to_string(),
                    parameters: vec![FunctionParameter {
                        name: "exponent".to_string(),
                        parameter_type: vec!["Number".to_string()],
                        optional: false,
                        is_expression: false,
                        description: "The exponent to raise the input to".to_string(),
                        default_value: None,
                    }],
                    return_type: "Decimal".to_string(),
                    polymorphic: false,
                    min_params: 1,
                    max_params: Some(1),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: true,
                category: FunctionCategory::Math,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for PowerFunctionEvaluator {
    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        if args.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "power function requires exactly one argument (exponent)".to_string(),
            ));
        }

        // Handle empty input - propagate empty collections
        if input.is_empty() {
            return Ok(EvaluationResult {
                value: crate::core::Collection::empty(),
            });
        }

        if input.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0054,
                "power function can only be called on a single numeric value".to_string(),
            ));
        }

        let base = number(&input[0]).ok_or_else(|| {
            FhirPathError::evaluation_error(
                crate::core::error_code::FP0055,
                "power function can only be called on numeric values (Integer or Decimal)"
                    .to_string(),
            )
        })?;

        // Get the pre-evaluated exponent argument
        // Handle empty exponent parameter - propagate empty collections
        if args[0].is_empty() {
            return Ok(EvaluationResult {
                value: crate::core::Collection::empty(),
            });
        }

        if args[0].len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0056,
                "power function exponent argument must be a single value".to_string(),
            ));
        }

        let exponent = number(&args[0][0]).ok_or_else(|| {
            FhirPathError::evaluation_error(
                crate::core::error_code::FP0057,
                "power function exponent argument must be a numeric value".to_string(),
            )
        })?;

        let Some(result) = checked_power(base, exponent) else {
            return Ok(EvaluationResult::new(Collection::empty()));
        };
        Ok(EvaluationResult::from_values(vec![FhirPathValue::decimal(
            result,
        )]))
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}

fn number(value: &FhirPathValue) -> Option<Decimal> {
    match value {
        FhirPathValue::Integer(i, _, _) => Some(Decimal::from(*i)),
        FhirPathValue::Decimal(d, _, _) => Some(*d),
        _ => None,
    }
}

/// Integer powers retain decimal precision. Squaring needs at most one iteration
/// per exponent bit, even for the largest representable exponent.
fn checked_power(base: Decimal, exponent: Decimal) -> Option<Decimal> {
    if exponent.is_zero() {
        return Some(Decimal::ONE);
    }
    if base.is_zero() {
        return exponent.is_sign_positive().then_some(Decimal::ZERO);
    }

    let result = if exponent.fract().is_zero() {
        let mut power = exponent.to_i128()?.unsigned_abs();
        // Invert the smaller magnitude first to avoid rounding intermediate
        // denominators near the minimum decimal scale.
        let invert_base = exponent.is_sign_negative() && base.abs() < Decimal::ONE;
        let mut factor = if invert_base {
            Decimal::ONE.checked_div(base)?
        } else {
            base
        };
        let mut result = Decimal::ONE;
        while power != 0 {
            if power & 1 != 0 {
                result = result.checked_mul(factor)?;
            }
            power >>= 1;
            if power != 0 {
                factor = factor.checked_mul(factor)?;
            }
        }
        if exponent.is_sign_negative() && !invert_base {
            Decimal::ONE.checked_div(result)?
        } else {
            result
        }
    } else {
        if base.is_sign_negative() {
            return None;
        }
        Decimal::from_f64(base.to_f64()?.powf(exponent.to_f64()?))?
    };

    // A nonzero base has no exact zero power. Report underflow as empty.
    (!result.is_zero()).then_some(result)
}
