//! StartsWith function implementation
//!
//! The startsWith function returns true if the string starts with the given prefix.
//! Syntax: string.startsWith(prefix)

use std::sync::Arc;

use crate::core::{Collection, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// StartsWith function evaluator
pub struct StartsWithFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl StartsWithFunctionEvaluator {
    /// Create a new startsWith function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "startsWith".to_string(),
                description: "Returns true if the string starts with the given prefix".to_string(),
                signature: FunctionSignature {
                    input_type: "String".to_string(),
                    parameters: vec![FunctionParameter {
                        name: "prefix".to_string(),
                        parameter_type: vec!["String".to_string()],
                        optional: false,
                        is_expression: false,
                        description: "The prefix to check for".to_string(),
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
                category: FunctionCategory::StringManipulation,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for StartsWithFunctionEvaluator {
    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync_borrowed(input, &args)
    }

    fn evaluate_sync_borrowed(
        &self,
        input: Collection,
        args: &[Collection],
    ) -> Result<EvaluationResult> {
        super::string_search::predicate("startsWith", &input, args, |text, pattern| {
            text.starts_with(pattern)
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
