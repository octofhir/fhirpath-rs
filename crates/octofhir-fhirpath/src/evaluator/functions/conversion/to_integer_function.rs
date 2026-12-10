//! ToInteger function implementation
//!
//! The toInteger function converts a value to an integer.
//! Syntax: value.toInteger()

use rust_decimal::prelude::ToPrimitive;
use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Convert a single value within the FHIRPath Integer range.
pub(super) fn to_integer(value: &FhirPathValue) -> Option<i32> {
    match value {
        FhirPathValue::Integer(value, _, _) => i32::try_from(*value).ok(),
        FhirPathValue::Boolean(value, _, _) => Some(i32::from(*value)),
        FhirPathValue::String(value, _, _) => value.parse().ok(),
        FhirPathValue::Decimal(value, _, _) if value.fract().is_zero() => value.to_i32(),
        _ => None,
    }
}

/// ToInteger function evaluator
pub struct ToIntegerFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl ToIntegerFunctionEvaluator {
    /// Create a new toInteger function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "toInteger".to_string(),
                description: "Converts a value to an integer".to_string(),
                signature: FunctionSignature {
                    input_type: "Any".to_string(),
                    parameters: vec![],
                    return_type: "Integer".to_string(),
                    polymorphic: false,
                    min_params: 0,
                    max_params: Some(0),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: true,
                category: FunctionCategory::Conversion,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for ToIntegerFunctionEvaluator {
    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        super::require_single("toInteger", &input)?;
        if !args.is_empty() {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "toInteger function takes no arguments".to_string(),
            ));
        }

        let value = input
            .first()
            .and_then(to_integer)
            .map(|value| Collection::single(FhirPathValue::integer(i64::from(value))))
            .unwrap_or_else(Collection::empty);
        Ok(EvaluationResult { value })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
