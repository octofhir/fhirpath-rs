//! Repeat function implementation
//!
//! The repeat function applies an expression repeatedly to a collection until no new items are added.
//! Syntax: collection.repeat(expression)

use std::sync::Arc;

use crate::ast::ExpressionNode;
use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionParameter, FunctionSignature, LazyFunctionEvaluator, NullPropagationStrategy,
};
use crate::evaluator::value_set::ValueSet;
use crate::evaluator::{AsyncNodeEvaluator, EvaluationContext, EvaluationResult};

/// Repeat function evaluator
pub struct RepeatFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl RepeatFunctionEvaluator {
    /// Create a new repeat function evaluator
    pub fn create() -> Arc<dyn LazyFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "repeat".to_string(),
                description: "Applies an expression repeatedly until no new items are added"
                    .to_string(),
                signature: FunctionSignature {
                    input_type: "Any".to_string(),
                    parameters: vec![FunctionParameter {
                        name: "expression".to_string(),
                        parameter_type: vec!["Expression".to_string()],
                        optional: false,
                        is_expression: true,
                        description: "The expression to apply repeatedly".to_string(),
                        default_value: None,
                    }],
                    return_type: "Any".to_string(),
                    polymorphic: true,
                    min_params: 1,
                    max_params: Some(1),
                },
                argument_evaluation: ArgumentEvaluationStrategy::Current,
                null_propagation: NullPropagationStrategy::Focus,
                empty_propagation: EmptyPropagation::Propagate,
                deterministic: true,
                category: FunctionCategory::Aggregate,
                requires_terminology: false,
                requires_model: false,
            },
        })
    }
}

#[async_trait::async_trait]
impl LazyFunctionEvaluator for RepeatFunctionEvaluator {
    async fn evaluate(
        &self,
        input: Collection,
        context: &EvaluationContext,
        args: Vec<ExpressionNode>,
        evaluator: AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        self.evaluate_borrowed(input, context, &args, evaluator)
            .await
    }

    async fn evaluate_borrowed(
        &self,
        input: Collection,
        context: &EvaluationContext,
        args: &[ExpressionNode],
        evaluator: AsyncNodeEvaluator<'_>,
    ) -> Result<EvaluationResult> {
        if args.len() != 1 {
            return Err(FhirPathError::evaluation_error(
                crate::core::error_code::FP0053,
                format!("repeat function expects 1 argument, got {}", args.len()),
            ));
        }

        let repeat_expr = &args[0];

        let context = crate::evaluator::lambda_hoisting::hoist_into(
            context,
            std::slice::from_ref(repeat_expr),
            usize::MAX,
            &evaluator,
        )
        .await?;
        let context = &context;

        // Safety: detect simple arithmetic on non-numeric $this that would silently yield empty
        if self.is_simple_arithmetic_on_this(repeat_expr) {
            let has_non_numeric_seed = input.iter().any(|v| {
                !matches!(
                    v,
                    FhirPathValue::Integer(_, _, _)
                        | FhirPathValue::Decimal(_, _, _)
                        | FhirPathValue::Quantity { .. }
                        | FhirPathValue::Date(_, _, _)
                        | FhirPathValue::DateTime(_, _, _)
                        | FhirPathValue::Time(_, _, _)
                )
            });
            if has_non_numeric_seed {
                return Err(FhirPathError::evaluation_error(
                    crate::core::error_code::FP0061,
                    "repeat function projection uses arithmetic on non-numeric input type",
                ));
            }
        }

        const MAX_ITERATIONS: usize = 1000;
        const MAX_ITEMS: usize = 10000;

        // The input is the initial work list. Only projected values enter the output set.
        let limit = context.collection_limit();
        let mut current_items = input;
        let mut output = ValueSet::default();
        for _ in 0..MAX_ITERATIONS {
            let mut new_items = Vec::new();
            for item in &current_items {
                let item_context = context.create_child_context(Collection::single(item.clone()));
                item_context.set_this(item.clone());

                let item_result = evaluator.evaluate(repeat_expr, &item_context).await?;
                for new_item in item_result.value {
                    if output.insert(new_item.clone()) {
                        limit.check(output.len())?;
                        if output.len() > MAX_ITEMS {
                            return Err(FhirPathError::evaluation_error(
                                crate::core::error_code::FP0061,
                                format!("repeat function exceeded maximum items ({MAX_ITEMS})"),
                            ));
                        }
                        new_items.push(new_item);
                    }
                }
            }

            if new_items.is_empty() {
                return Ok(EvaluationResult {
                    value: Collection::from_values(output.into_values()),
                });
            }

            current_items = Collection::from_values(new_items);
        }

        Err(FhirPathError::evaluation_error(
            crate::core::error_code::FP0061,
            format!(
                "repeat function exceeded maximum iterations ({MAX_ITERATIONS}) - potential infinite loop"
            ),
        ))
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}

impl RepeatFunctionEvaluator {
    /// Simple pattern check: expression is a direct arithmetic op on $this
    fn is_simple_arithmetic_on_this(&self, expr: &ExpressionNode) -> bool {
        use crate::ast::operator::BinaryOperator;
        use ExpressionNode as EN;
        match expr {
            EN::BinaryOperation(bin) => {
                let is_arith = matches!(
                    bin.operator,
                    BinaryOperator::Add
                        | BinaryOperator::Subtract
                        | BinaryOperator::Multiply
                        | BinaryOperator::Divide
                        | BinaryOperator::IntegerDivide
                        | BinaryOperator::Modulo
                );
                if !is_arith {
                    return false;
                }
                // $this on one side and the other side does not reference $this
                let left_is_this =
                    matches!(*bin.left.clone(), EN::Variable(ref v) if v.name == "this");
                let right_is_this =
                    matches!(*bin.right.clone(), EN::Variable(ref v) if v.name == "this");
                if left_is_this ^ right_is_this {
                    // Additionally require the other side to be a literal to avoid flagging complex expressions
                    let other_is_literal = if left_is_this {
                        matches!(*bin.right.clone(), EN::Literal(_))
                    } else {
                        matches!(*bin.left.clone(), EN::Literal(_))
                    };
                    return other_is_literal;
                }
                false
            }
            _ => false,
        }
    }
}
