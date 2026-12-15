//! Combine function implementation
//!
//! The combine function merges two collections without deduplication.
//! Syntax: collection1.combine(collection2[, preserveOrder])

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Combine function evaluator - simple concatenation of two collections
pub struct CombineFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl CombineFunctionEvaluator {
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "combine".to_string(),
                description: "Merges two collections without deduplication".to_string(),
                signature: FunctionSignature {
                    input_type: "Any".to_string(),
                    parameters: vec![
                        FunctionParameter {
                            name: "other".to_string(),
                            parameter_type: vec!["Any".to_string()],
                            optional: false,
                            is_expression: false,
                            description: "The collection to combine with".to_string(),
                            default_value: None,
                        },
                        FunctionParameter {
                            name: "preserveOrder".to_string(),
                            parameter_type: vec!["Boolean".to_string()],
                            optional: true,
                            is_expression: false,
                            description: "Preserve the order of both collections".to_string(),
                            default_value: None,
                        },
                    ],
                    return_type: "Any".to_string(),
                    polymorphic: true,
                    min_params: 1,
                    max_params: Some(2),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::None,
                empty_propagation: EmptyPropagation::NoPropagation,
                deterministic: true,
                category: FunctionCategory::Combining,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for CombineFunctionEvaluator {
    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }

    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        // Appending is also allowed when order is unspecified.
        if !(1..=2).contains(&args.len())
            || args
                .get(1)
                .is_some_and(|flag| !matches!(flag.values(), [FhirPathValue::Boolean(..)]))
        {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "combine requires a collection and an optional single Boolean preserveOrder",
            ));
        }
        let other = args.into_iter().next().expect("checked argument count");
        let mut combined = input.into_vec();
        other.append_to(&mut combined);
        Ok(EvaluationResult::new(Collection::from(combined)))
    }
}
