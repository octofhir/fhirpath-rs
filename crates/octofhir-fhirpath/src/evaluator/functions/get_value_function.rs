//! getValue function implementation
//!
//! The getValue function returns the system value of a FHIR primitive,
//! stripping extensions and returning just the underlying value.
//! Syntax: element.getValue()

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// GetValue function evaluator
pub struct GetValueFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl GetValueFunctionEvaluator {
    /// Create a new getValue function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "getValue".to_string(),
                description: "Returns the system value of a FHIR primitive, excluding extensions"
                    .to_string(),
                signature: FunctionSignature {
                    input_type: "Any".to_string(),
                    parameters: vec![],
                    return_type: "Any".to_string(),
                    polymorphic: true,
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
impl PureFunctionEvaluator for GetValueFunctionEvaluator {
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
                "getValue function takes no arguments".to_string(),
            ));
        }

        // getValue() operates on a single primitive. In particular, it
        // doesn't project over a collection or unwrap a complex Quantity.
        if input.len() != 1 {
            return Ok(EvaluationResult::new(Collection::empty()));
        }
        // Construct System values so FHIR type metadata, ids and extensions
        // cannot leak through the result (e.g. code becomes System.String).
        let value = match input.into_iter().next().unwrap() {
            FhirPathValue::Boolean(v, ..) => FhirPathValue::boolean(v),
            FhirPathValue::Integer(v, ti, _) if ti.type_name == "Long" => FhirPathValue::long(v),
            FhirPathValue::Integer(v, ..) => FhirPathValue::integer(v),
            FhirPathValue::Decimal(v, ..) => FhirPathValue::decimal(v),
            FhirPathValue::String(v, ..) => FhirPathValue::string(v),
            FhirPathValue::Date(v, ..) => FhirPathValue::date(v),
            FhirPathValue::DateTime(v, ..) => FhirPathValue::datetime(v),
            FhirPathValue::Time(v, ..) => FhirPathValue::time(v),
            _ => return Ok(EvaluationResult::new(Collection::empty())),
        };
        Ok(EvaluationResult::new(Collection::single(value)))
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}
