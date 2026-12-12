//! Type function implementation
//!
//! The type function returns type information about a value.
//! Syntax: value.type()

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};
use serde_json::json;

/// Type function evaluator
pub struct TypeFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl TypeFunctionEvaluator {
    /// Create a new type function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "type".to_string(),
                description: "Returns type information about the input value".to_string(),
                signature: FunctionSignature {
                    input_type: "Any".to_string(),
                    parameters: vec![],
                    return_type: "TypeInfo".to_string(),
                    polymorphic: false,
                    min_params: 0,
                    max_params: Some(0),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: true,
                category: FunctionCategory::Utility,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for TypeFunctionEvaluator {
    async fn evaluate(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        self.evaluate_sync(input, args)
    }

    fn supports_sync(&self) -> bool {
        true
    }

    fn evaluate_sync(&self, input: Collection, args: Vec<Collection>) -> Result<EvaluationResult> {
        if !args.is_empty() {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                "type function takes no arguments".to_string(),
            ));
        }

        let mut results = Vec::new();

        for value in input {
            let (namespace, name) = super::type_match::runtime_type(&value);

            // Create a JSON object representing the type information
            let type_info = json!({
                "namespace": namespace,
                "name": name
            });

            // Convert to FhirPathValue::Resource to represent the type object
            let default_type_info = Arc::new(crate::core::model_provider::TypeInfo {
                type_name: "TypeInfo".to_string(),
                singleton: Some(true),
                namespace: Some("System".to_string()),
                name: Some("TypeInfo".to_string()),
                is_empty: Some(false),
            });

            results.push(FhirPathValue::Resource(
                crate::core::node::FhirNode::from_json(&type_info),
                default_type_info,
                None, // No primitive element
            ));
        }

        Ok(EvaluationResult {
            value: crate::core::Collection::from(results),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
