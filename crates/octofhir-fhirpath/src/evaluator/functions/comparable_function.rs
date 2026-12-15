//! Comparable function implementation
//!
//! The comparable function checks if two quantities can be compared.
//! Syntax: value1.comparable(value2)

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};
use crate::evaluator::quantity_utils;

/// Comparable function evaluator
pub struct ComparableFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl ComparableFunctionEvaluator {
    /// Create a new comparable function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "comparable".to_string(),
                description: "Checks if two singleton quantities have comparable units".to_string(),
                signature: FunctionSignature {
                    input_type: "Any".to_string(),
                    parameters: vec![FunctionParameter {
                        name: "other".to_string(),
                        parameter_type: vec!["Any".to_string()],
                        optional: false,
                        is_expression: false,
                        description: "The value to compare with".to_string(),
                        default_value: None,
                    }],
                    return_type: "Boolean".to_string(),
                    polymorphic: false,
                    min_params: 1,
                    max_params: Some(1),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: true,
                category: FunctionCategory::Logic,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for ComparableFunctionEvaluator {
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
                format!("comparable function expects 1 argument, got {}", args.len()),
            ));
        }

        // FHIRPath comparable(other: Quantity) returns empty unless both
        // operands are singleton quantities after implicit numeric conversion.
        if input.len() != 1 || args[0].len() != 1 {
            return Ok(EvaluationResult::new(Collection::empty()));
        }
        let left = quantity_utils::number_as_quantity(&input[0]);
        let right = quantity_utils::number_as_quantity(&args[0][0]);
        let (left @ FhirPathValue::Quantity { .. }, right @ FhirPathValue::Quantity { .. }) =
            (left.as_ref(), right.as_ref())
        else {
            return Ok(EvaluationResult::new(Collection::empty()));
        };
        let comparable = quantity_utils::compare_quantity_values(left, right).is_some();
        Ok(EvaluationResult::new(Collection::single(
            FhirPathValue::boolean(comparable),
        )))
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
