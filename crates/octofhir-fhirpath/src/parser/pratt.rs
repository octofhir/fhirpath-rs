//! High-performance Chumsky-based Pratt parser for FHIRPath expressions
//!
//! This implementation provides a complete FHIRPath parser using Chumsky 0.10's
//! Pratt parsing capabilities for proper operator precedence and comprehensive
//! support for all FHIRPath constructs including method calls, property access,
//! and all operators from the original specification.
//!
//! ## Layered Parsing Architecture
//!
//! To support all 21 binary operators within Chumsky's 26-operator tuple limit,
//! this parser uses a layered approach with 4 parsing layers:
//!
//! 1. **Postfix/Prefix Layer**: Unary operators, method calls, property access, indexing
//! 2. **High Precedence Layer**: Type operators (is/as), multiplicative, additive, union
//! 3. **Medium Precedence Layer**: Relational, equality, membership, concatenation
//! 4. **Low Precedence Layer**: Logical operators (and, xor, or, implies)
//!
//! This ensures full FHIRPath specification compliance including support for
//! `xor` and `implies` operators which were previously missing due to parser limits.

use chumsky::extra;
use chumsky::pratt::{infix, left, postfix, prefix};
use chumsky::prelude::*;

use super::combinators::{
    boolean_parser, datetime_literal_parser, identifier_parser, number_parser,
    string_literal_parser, variable_parser,
};
use crate::ast::{
    BinaryOperationNode, BinaryOperator, CollectionNode, ExpressionNode, FunctionCallNode,
    IndexAccessNode, MethodCallNode, PropertyAccessNode, TypeCastNode, TypeCheckNode,
    UnaryOperationNode, UnaryOperator, UnionNode,
};
use crate::core::{FP0001, FhirPathError, SourceLocation};

/// Convert a chumsky `SimpleSpan` to a `SourceLocation`.
fn span_to_loc(span: SimpleSpan) -> SourceLocation {
    SourceLocation::new(0, 0, span.start, span.end - span.start)
}

/// Trim the expression and collapse each run of whitespace outside string literals and
/// delimited identifiers to one space; whitespace inside them is kept as written.
pub(crate) fn collapse_whitespace_outside_literals(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.trim().chars();
    let mut delimiter: Option<char> = None;
    let mut pending_space = false;
    while let Some(ch) = chars.next() {
        match delimiter {
            Some(d) => {
                out.push(ch);
                if ch == '\\' {
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                } else if ch == d {
                    delimiter = None;
                }
            }
            None if ch.is_whitespace() => pending_space = true,
            None => {
                if pending_space {
                    out.push(' ');
                    pending_space = false;
                }
                if matches!(ch, '\'' | '"' | '`') {
                    delimiter = Some(ch);
                }
                out.push(ch);
            }
        }
    }
    out
}

/// The text the parser reads, which its positions refer to.
pub(crate) fn normalized_source(input: &str) -> Result<String, FhirPathError> {
    preprocess_input(input)
}

/// Strip comments, decode HTML entities, and normalize whitespace from input
fn preprocess_input(input: &str) -> Result<String, FhirPathError> {
    let original_input = input;
    let mut result = String::new();
    let mut chars = input.chars();
    let mut in_string = false;
    let mut string_char = '\0';

    while let Some(ch) = chars.next() {
        match ch {
            '\'' | '"' | '`' if !in_string => {
                in_string = true;
                string_char = ch;
                result.push(ch);
            }
            // A `\`-escape inside a literal or delimited identifier: keep both characters, so an
            // escaped delimiter does not end the literal.
            '\\' if in_string => {
                result.push(ch);
                if let Some(next) = chars.next() {
                    result.push(next);
                }
            }
            c if in_string && c == string_char => {
                in_string = false;
                result.push(ch);
            }
            '/' if !in_string => {
                match chars.clone().next() {
                    Some('/') => {
                        // Single-line comment - skip to end of line
                        chars.next(); // consume the second /
                        result.push(' '); // Add space where comment was
                        for c in chars.by_ref() {
                            if c == '\n' || c == '\r' {
                                result.push(' '); // Replace newline with space
                                break;
                            }
                        }
                    }
                    Some('*') => {
                        // Multi-line comment - skip to */
                        chars.next(); // consume the *
                        result.push(' '); // Add space where comment started
                        let mut prev_char = '\0';
                        let mut comment_closed = false;
                        for c in chars.by_ref() {
                            if prev_char == '*' && c == '/' {
                                comment_closed = true;
                                break; // End of comment
                            }
                            prev_char = c;
                        }
                        // Check if comment was properly closed
                        if !comment_closed {
                            return Err(FhirPathError::parse_error(
                                FP0001,
                                "Unterminated multi-line comment: found '/*' but missing closing '*/'",
                                original_input,
                                None,
                            ));
                        }
                    }
                    _ => result.push(ch),
                }
            }
            '&' if !in_string => {
                // Handle HTML entities
                let remaining = chars.as_str();
                if remaining.starts_with("lt;") {
                    // Consume "lt;"
                    chars.next();
                    chars.next();
                    chars.next(); // l, t, ;
                    result.push('<');
                } else if remaining.starts_with("gt;") {
                    // Consume "gt;"
                    chars.next();
                    chars.next();
                    chars.next(); // g, t, ;
                    result.push('>');
                } else if remaining.starts_with("amp;") {
                    // Consume "amp;"
                    chars.next();
                    chars.next();
                    chars.next();
                    chars.next(); // a, m, p, ;
                    result.push('&');
                } else if remaining.starts_with("quot;") {
                    // Consume "quot;"
                    chars.next();
                    chars.next();
                    chars.next();
                    chars.next();
                    chars.next(); // q, u, o, t, ;
                    result.push('"');
                } else if remaining.starts_with("apos;") {
                    // Consume "apos;"
                    chars.next();
                    chars.next();
                    chars.next();
                    chars.next();
                    chars.next(); // a, p, o, s, ;
                    result.push('\'');
                } else {
                    result.push(ch);
                }
            }
            // Normalize newlines and tabs to spaces outside of strings
            '\n' | '\r' | '\t' if !in_string => {
                result.push(' ');
            }
            _ => result.push(ch),
        }
    }

    // Trim and collapse runs of whitespace outside literals
    let normalized = collapse_whitespace_outside_literals(&result);

    Ok(normalized)
}

/// Parse a FHIRPath expression into an AST using Chumsky Pratt parser
pub fn parse(input: &str) -> Result<ExpressionNode, FhirPathError> {
    parse_limited(input, super::ParserConfig::default().max_depth)
}

pub(super) fn parse_limited(
    input: &str,
    max_depth: usize,
) -> Result<ExpressionNode, FhirPathError> {
    let cleaned_input = preprocess_input(input)?;
    super::depth::check_source(&cleaned_input, max_depth)
        .map_err(|message| FhirPathError::parse_error(FP0001, message, input, None))?;
    let parser = fhirpath_parser(max_depth);

    let result = parser.parse(&cleaned_input).into_result();

    match result {
        Ok(ast) => Ok(ast),
        Err(errors) => {
            // Convert Rich errors to FhirPathError - fail fast, no recovery
            let error_msg = if !errors.is_empty() {
                // Take first error only (fail fast)
                format!("{}", errors[0])
            } else {
                "Parse error".to_string()
            };

            Err(FhirPathError::parse_error(FP0001, &error_msg, input, None))
        }
    }
}

/// Create a parser function
pub fn parser() -> impl Fn(&str) -> Result<ExpressionNode, FhirPathError> {
    |input: &str| parse(input)
}

/// Main FHIRPath parser using Chumsky's Pratt parsing - fail fast, no error recovery
fn fhirpath_parser<'a>(
    max_depth: usize,
) -> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    recursive(move |expr| {
        // Atom parsers - the building blocks using shared combinators
        let atom = choice((
            // All literal types (string, number, boolean, datetime)
            string_literal_parser(),
            number_parser(),
            boolean_parser(),
            datetime_literal_parser(),
            // Variable references
            // Instance selectors: `Coding { code: 'x' }`, `{ : }` (before identifiers and `{}`)
            super::combinators::instance_selector(expr.clone()),
            variable_parser(),
            // Function calls and identifiers using shared combinators
            identifier_parser()
                .then(
                    super::combinators::call_argument(expr.clone())
                        .separated_by(just(',').padded())
                        .collect::<Vec<_>>()
                        .delimited_by(just('(').padded(), just(')').padded())
                        .or_not(),
                )
                .map_with(|(identifier, args), extra| {
                    if let ExpressionNode::Identifier(id_node) = identifier {
                        if let Some(arguments) = args {
                            ExpressionNode::FunctionCall(FunctionCallNode {
                                name: id_node.name,
                                arguments,
                                location: Some(span_to_loc(extra.span())),
                            })
                        } else {
                            ExpressionNode::Identifier(id_node)
                        }
                    } else {
                        identifier // Fallback, shouldn't happen
                    }
                }),
            // Parenthesized expressions
            expr.clone()
                .delimited_by(just('(').padded(), just(')').padded())
                .map(|e| ExpressionNode::Parenthesized(Box::new(e))),
            // Collection literals
            expr.clone()
                .separated_by(just(',').padded())
                .collect::<Vec<_>>()
                .delimited_by(just('{').padded(), just('}').padded())
                .map_with(|elements, extra| {
                    ExpressionNode::Collection(CollectionNode {
                        elements,
                        location: Some(span_to_loc(extra.span())),
                    })
                }),
        ));

        // Layered Pratt parsing to support all operators within Chumsky's limits
        // We parse operators in groups to avoid the 26-operator tuple limit

        // Layer 1: Postfix and prefix operators (highest precedence)
        let with_postfix = atom.pratt((
            // Unary operators - precedence 11
            prefix(11, just('-').padded(), |_, operand, extra| {
                ExpressionNode::UnaryOperation(UnaryOperationNode {
                    operator: UnaryOperator::Negate,
                    operand: Box::new(operand),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            prefix(11, just('+').padded(), |_, operand, extra| {
                ExpressionNode::UnaryOperation(UnaryOperationNode {
                    operator: UnaryOperator::Positive,
                    operand: Box::new(operand),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            prefix(
                11,
                text::ascii::keyword("not").padded(),
                |_, operand, extra| {
                    ExpressionNode::UnaryOperation(UnaryOperationNode {
                        operator: UnaryOperator::Not,
                        operand: Box::new(operand),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            // Postfix operators - highest precedence (12)
            postfix(
                12,
                expr.clone()
                    .delimited_by(just('[').padded(), just(']').padded()),
                |expr, index, extra| {
                    ExpressionNode::IndexAccess(IndexAccessNode {
                        object: Box::new(expr),
                        index: Box::new(index),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            postfix(
                12,
                just('.').padded().ignore_then(identifier_parser()).then(
                    super::combinators::call_argument(expr.clone())
                        .separated_by(just(',').padded())
                        .collect::<Vec<_>>()
                        .delimited_by(just('(').padded(), just(')').padded())
                        .or_not(),
                ),
                |expr,
                 (identifier, args): (ExpressionNode, Option<Vec<ExpressionNode>>),
                 _extra| {
                    // Use the identifier's own span (the member-name token) as the node
                    // location so diagnostics highlight the property/method itself rather
                    // than the whole `a.b.c.member(...)` chain.
                    let (name, member_loc) = if let ExpressionNode::Identifier(id) = identifier {
                        (id.name, id.location)
                    } else {
                        ("unknown".to_string(), None) // This should not happen
                    };
                    if let Some(arguments) = args {
                        // Method call
                        let method = super::combinators::resolve_method_name(&expr, name);
                        let arguments =
                            super::combinators::resolve_method_arguments(&expr, &method, arguments);
                        ExpressionNode::MethodCall(MethodCallNode {
                            method,
                            object: Box::new(expr),
                            arguments,
                            location: member_loc,
                        })
                    } else {
                        // Property access
                        ExpressionNode::PropertyAccess(PropertyAccessNode {
                            object: Box::new(expr),
                            property: name.to_string(),
                            location: member_loc,
                        })
                    }
                },
            ),
        ));

        // Layer 2: High precedence operators (multiplicative, additive, type)
        let with_high_precedence = with_postfix.pratt((
            // Multiplicative operators - precedence 11
            infix(left(11), just('*').padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Multiply,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(11), just('/').padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Divide,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(
                left(11),
                text::ascii::keyword("div").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::IntegerDivide,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            infix(
                left(11),
                text::ascii::keyword("mod").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::Modulo,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            // Additive operators - precedence 10
            infix(left(10), just('+').padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Add,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(10), just('-').padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Subtract,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            // String concatenation - precedence 10 (same as additive, per FHIRPath spec level 5)
            infix(left(10), just('&').padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Concatenate,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            // Type operators - precedence 9, below additive and above union
            // (FHIRPath operator precedence #06): `1 > 2 is Boolean` is
            // `1 > (2 is Boolean)`, and `$this is dateTime and x` is
            // `($this is dateTime) and x`.
            infix(
                left(9),
                text::ascii::keyword("is").padded(),
                |left, _, right, extra| {
                    let loc = Some(span_to_loc(extra.span()));
                    match right {
                        ExpressionNode::Identifier(ident) => {
                            ExpressionNode::TypeCheck(TypeCheckNode {
                                expression: Box::new(left),
                                target_type: ident.name,
                                location: loc,
                            })
                        }
                        ExpressionNode::PropertyAccess(prop) => {
                            if let ExpressionNode::Identifier(base) = *prop.object {
                                let target_type = format!("{}.{}", base.name, prop.property);
                                ExpressionNode::TypeCheck(TypeCheckNode {
                                    expression: Box::new(left),
                                    target_type,
                                    location: loc,
                                })
                            } else {
                                ExpressionNode::BinaryOperation(BinaryOperationNode {
                                    left: Box::new(left),
                                    operator: BinaryOperator::Is,
                                    right: Box::new(ExpressionNode::PropertyAccess(prop)),
                                    location: loc,
                                })
                            }
                        }
                        other => ExpressionNode::BinaryOperation(BinaryOperationNode {
                            left: Box::new(left),
                            operator: BinaryOperator::Is,
                            right: Box::new(other),
                            location: loc,
                        }),
                    }
                },
            ),
            infix(
                left(9),
                text::ascii::keyword("as").padded(),
                |left, _, right, extra| {
                    let loc = Some(span_to_loc(extra.span()));
                    match right {
                        ExpressionNode::Identifier(ident) => {
                            ExpressionNode::TypeCast(TypeCastNode {
                                expression: Box::new(left),
                                target_type: ident.name,
                                location: loc,
                            })
                        }
                        ExpressionNode::PropertyAccess(prop) => {
                            if let ExpressionNode::Identifier(base) = *prop.object {
                                let target_type = format!("{}.{}", base.name, prop.property);
                                ExpressionNode::TypeCast(TypeCastNode {
                                    expression: Box::new(left),
                                    target_type,
                                    location: loc,
                                })
                            } else {
                                ExpressionNode::BinaryOperation(BinaryOperationNode {
                                    left: Box::new(left),
                                    operator: BinaryOperator::As,
                                    right: Box::new(ExpressionNode::PropertyAccess(prop)),
                                    location: loc,
                                })
                            }
                        }
                        other => ExpressionNode::BinaryOperation(BinaryOperationNode {
                            left: Box::new(left),
                            operator: BinaryOperator::As,
                            right: Box::new(other),
                            location: loc,
                        }),
                    }
                },
            ),
        ));

        // Layer 3: Medium precedence operators (union, relational, equality, membership)
        let with_medium_precedence = with_high_precedence.pratt((
            // Union operator - precedence 8 (per FHIRPath spec level 7, binds looser than &)
            infix(left(8), just('|').padded(), |left, _, right, extra| {
                ExpressionNode::Union(UnionNode {
                    left: Box::new(left),
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            // Relational operators - precedence 7
            infix(left(7), just("<=").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::LessThanOrEqual,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(7), just(">=").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::GreaterThanOrEqual,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(7), just("<").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::LessThan,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(7), just(">").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::GreaterThan,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            // Equality operators - precedence 6
            infix(left(6), just("=").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Equal,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(6), just("!=").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::NotEqual,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(6), just("~").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Equivalent,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            infix(left(6), just("!~").padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::NotEquivalent,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
            // Membership operators - precedence 5
            infix(
                left(5),
                text::ascii::keyword("in").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::In,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            infix(
                left(5),
                text::ascii::keyword("contains").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::Contains,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            // String concatenation - precedence 8 (higher than equality)
            infix(left(8), just('&').padded(), |left, _, right, extra| {
                ExpressionNode::BinaryOperation(BinaryOperationNode {
                    left: Box::new(left),
                    operator: BinaryOperator::Concatenate,
                    right: Box::new(right),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
        ));

        // Layer 4: Low precedence logical operators (and, xor, or, implies)
        let with_logical = with_medium_precedence.pratt((
            // Logical AND - precedence 4
            infix(
                left(4),
                text::ascii::keyword("and").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::And,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            // Logical XOR - precedence 2, the same level as `or` (FHIRPath
            // operator precedence #12)
            infix(
                left(2),
                text::ascii::keyword("xor").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::Xor,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            // Logical OR - precedence 2
            infix(
                left(2),
                text::ascii::keyword("or").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::Or,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
            // Logical implies - precedence 1, left-associative like every
            // binary operator in the FHIRPath grammar
            infix(
                left(1),
                text::ascii::keyword("implies").padded(),
                |left, _, right, extra| {
                    ExpressionNode::BinaryOperation(BinaryOperationNode {
                        left: Box::new(left),
                        operator: BinaryOperator::Implies,
                        right: Box::new(right),
                        location: Some(span_to_loc(extra.span())),
                    })
                },
            ),
        ));
        with_logical.try_map(move |node, span: SimpleSpan| {
            if span.end - span.start <= max_depth {
                return Ok(node);
            }
            super::depth::check_tree(node, max_depth).map_err(|message| Rich::custom(span, message))
        })
    })
    .padded() // Use padded to handle trailing whitespace
    .then_ignore(end())
}

// String literal parser is now provided by shared combinators module

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_identifier() {
        let result = parse("Patient").unwrap();
        assert!(matches!(result, ExpressionNode::Identifier(_)));
    }

    #[test]
    fn test_property_access() {
        let result = parse("Patient.name").unwrap();
        assert!(matches!(result, ExpressionNode::PropertyAccess(_)));

        if let ExpressionNode::PropertyAccess(node) = result {
            assert!(matches!(*node.object, ExpressionNode::Identifier(_)));
            assert_eq!(node.property, "name");
        }
    }

    #[test]
    fn test_method_call() {
        let result = parse("Patient.name.first()").unwrap();
        assert!(matches!(result, ExpressionNode::MethodCall(_)));

        if let ExpressionNode::MethodCall(node) = result {
            assert_eq!(node.method, "first");
            assert!(node.arguments.is_empty());
            assert!(matches!(*node.object, ExpressionNode::PropertyAccess(_)));
        }
    }

    #[test]
    fn test_chained_method_calls() {
        let result = parse("Patient.name.where(use = 'official').given.first()").unwrap();
        // This should parse as a chain of method calls and property accesses
        assert!(matches!(result, ExpressionNode::MethodCall(_)));
    }

    #[test]
    fn test_binary_operations() {
        let result = parse("age > 18").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));

        if let ExpressionNode::BinaryOperation(node) = result {
            assert_eq!(node.operator, BinaryOperator::GreaterThan);
        }
    }

    #[test]
    fn test_all_logical_operators() {
        // Test AND
        let result = parse("true and false").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));
        if let ExpressionNode::BinaryOperation(node) = result {
            assert_eq!(node.operator, BinaryOperator::And);
        }

        // Test OR
        let result = parse("true or false").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));
        if let ExpressionNode::BinaryOperation(node) = result {
            assert_eq!(node.operator, BinaryOperator::Or);
        }

        // Test XOR - this should now work!
        let result = parse("true xor false").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));
        if let ExpressionNode::BinaryOperation(node) = result {
            assert_eq!(node.operator, BinaryOperator::Xor);
        }

        // Test IMPLIES - this should now work!
        let result = parse("true implies false").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));
        if let ExpressionNode::BinaryOperation(node) = result {
            assert_eq!(node.operator, BinaryOperator::Implies);
        }
    }

    #[test]
    fn test_logical_operator_precedence() {
        // Test: implies < or = xor < and
        let result = parse("a and b or c xor d implies e").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));

        // Should parse as: ((a and b) or c) xor d) implies e
        if let ExpressionNode::BinaryOperation(node) = result {
            assert_eq!(node.operator, BinaryOperator::Implies);
        }
    }

    #[test]
    fn test_xor_and_or_share_a_level() {
        // `xor` and `or` are one level (FHIRPath operator precedence #12),
        // left-associative: `(true or true) xor true`, which is false.
        let result = parse("true or true xor true").unwrap();
        let ExpressionNode::BinaryOperation(node) = result else {
            panic!("Expected `xor`, got {result:?}");
        };
        assert_eq!(node.operator, BinaryOperator::Xor);
        let ExpressionNode::BinaryOperation(left) = *node.left else {
            panic!("Expected `or` on the left");
        };
        assert_eq!(left.operator, BinaryOperator::Or);

        // ... and the other way round: `(a xor b) or c`.
        let result = parse("a xor b or c").unwrap();
        let ExpressionNode::BinaryOperation(node) = result else {
            panic!("Expected `or`, got {result:?}");
        };
        assert_eq!(node.operator, BinaryOperator::Or);
        let ExpressionNode::BinaryOperation(left) = *node.left else {
            panic!("Expected `xor` on the left");
        };
        assert_eq!(left.operator, BinaryOperator::Xor);
    }

    #[test]
    fn test_implies_is_left_associative() {
        // The grammar has no right-associative rule:
        // `(false implies true) implies false`, which is false.
        let result = parse("false implies true implies false").unwrap();
        let ExpressionNode::BinaryOperation(node) = result else {
            panic!("Expected `implies`, got {result:?}");
        };
        assert_eq!(node.operator, BinaryOperator::Implies);
        assert!(matches!(*node.right, ExpressionNode::Literal(_)));
        let ExpressionNode::BinaryOperation(left) = *node.left else {
            panic!("Expected `implies` on the left");
        };
        assert_eq!(left.operator, BinaryOperator::Implies);
    }

    #[test]
    fn test_operator_precedence() {
        let result = parse("1 + 2 * 3").unwrap();
        // Should parse as 1 + (2 * 3) due to precedence
        if let ExpressionNode::BinaryOperation(node) = result {
            assert_eq!(node.operator, BinaryOperator::Add);
            if let ExpressionNode::BinaryOperation(right) = *node.right {
                assert_eq!(right.operator, BinaryOperator::Multiply);
            } else {
                panic!("Expected multiplication on right side");
            }
        } else {
            panic!("Expected addition");
        }
    }

    #[test]
    fn test_function_calls() {
        let result = parse("count()").unwrap();
        assert!(matches!(result, ExpressionNode::FunctionCall(_)));

        let result = parse("substring(1, 3)").unwrap();
        assert!(matches!(result, ExpressionNode::FunctionCall(_)));

        if let ExpressionNode::FunctionCall(node) = result {
            assert_eq!(node.name, "substring");
            assert_eq!(node.arguments.len(), 2);
        }
    }

    #[test]
    fn test_variables() {
        let result = parse("$this").unwrap();
        assert!(matches!(result, ExpressionNode::Variable(_)));

        if let ExpressionNode::Variable(node) = result {
            assert_eq!(node.name, "this");
        }
    }

    #[test]
    fn test_literals() {
        use crate::ast::literal::LiteralValue;

        // Single quote strings
        let result = parse("'hello world'").unwrap();
        assert!(matches!(result, ExpressionNode::Literal(_)));
        if let ExpressionNode::Literal(node) = result {
            assert!(matches!(node.value, LiteralValue::String(ref s) if s == "hello world"));
        }

        // Double quote strings
        let result = parse("\"hello world\"").unwrap();
        assert!(matches!(result, ExpressionNode::Literal(_)));
        if let ExpressionNode::Literal(node) = result {
            assert!(matches!(node.value, LiteralValue::String(ref s) if s == "hello world"));
        }

        // Numbers
        let result = parse("42").unwrap();
        assert!(matches!(result, ExpressionNode::Literal(_)));
        if let ExpressionNode::Literal(node) = result {
            assert!(matches!(node.value, LiteralValue::Integer(42)));
        }

        let result = parse("3.14").unwrap();
        assert!(matches!(result, ExpressionNode::Literal(_)));

        // Booleans
        let result = parse("true").unwrap();
        assert!(matches!(result, ExpressionNode::Literal(_)));
        if let ExpressionNode::Literal(node) = result {
            assert!(matches!(node.value, LiteralValue::Boolean(true)));
        }
    }

    #[test]
    fn test_both_quote_types() {
        // Test single quotes
        let result = parse("name = 'test'").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));

        // Test double quotes
        let result = parse("name = \"test\"").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));

        // Test mixed quotes in complex expressions
        let result = parse("name = 'John' and status = \"active\"").unwrap();
        assert!(matches!(result, ExpressionNode::BinaryOperation(_)));
    }

    #[test]
    fn test_indexing() {
        let result = parse("name[0]").unwrap();
        assert!(matches!(result, ExpressionNode::IndexAccess(_)));

        if let ExpressionNode::IndexAccess(node) = result {
            assert!(matches!(*node.object, ExpressionNode::Identifier(_)));
            assert!(matches!(*node.index, ExpressionNode::Literal(_)));
        }
    }

    #[test]
    fn test_type_operations() {
        let result = parse("value is string").unwrap();
        assert!(matches!(result, ExpressionNode::TypeCheck(_)));

        let result = parse("value as string").unwrap();
        assert!(matches!(result, ExpressionNode::TypeCast(_)));
    }

    #[test]
    fn test_type_operator_precedence() {
        // `is` and `as` bind tighter than comparison (FHIRPath operator
        // precedence #06 and #08): `1 > (2 is Boolean)`.
        let result = parse("1 > 2 is Boolean").unwrap();
        let ExpressionNode::BinaryOperation(node) = result else {
            panic!("Expected a comparison, got {result:?}");
        };
        assert_eq!(node.operator, BinaryOperator::GreaterThan);
        assert!(matches!(*node.right, ExpressionNode::TypeCheck(_)));

        // ... and tighter than union (#07): `1 | (1 is Integer)`.
        let result = parse("1 | 1 is Integer").unwrap();
        let ExpressionNode::Union(node) = result else {
            panic!("Expected a union, got {result:?}");
        };
        assert!(matches!(*node.right, ExpressionNode::TypeCheck(_)));

        // ... and than `and` (#11): `($this is dateTime) and x`.
        let result = parse("$this is dateTime and $this.exists()").unwrap();
        let ExpressionNode::BinaryOperation(node) = result else {
            panic!("Expected `and`, got {result:?}");
        };
        assert_eq!(node.operator, BinaryOperator::And);
        assert!(matches!(*node.left, ExpressionNode::TypeCheck(_)));

        let result = parse("(Observation.value as Quantity).unit").unwrap();
        assert!(matches!(result, ExpressionNode::PropertyAccess(_)));
    }

    #[test]
    fn test_all_binary_operators() {
        // Test all 21 binary operators are supported
        let test_cases = [
            ("1 + 2", BinaryOperator::Add),
            ("1 - 2", BinaryOperator::Subtract),
            ("1 * 2", BinaryOperator::Multiply),
            ("1 / 2", BinaryOperator::Divide),
            ("1 mod 2", BinaryOperator::Modulo),
            ("1 div 2", BinaryOperator::IntegerDivide),
            ("1 = 2", BinaryOperator::Equal),
            ("1 != 2", BinaryOperator::NotEqual),
            ("1 ~ 2", BinaryOperator::Equivalent),
            ("1 !~ 2", BinaryOperator::NotEquivalent),
            ("1 < 2", BinaryOperator::LessThan),
            ("1 <= 2", BinaryOperator::LessThanOrEqual),
            ("1 > 2", BinaryOperator::GreaterThan),
            ("1 >= 2", BinaryOperator::GreaterThanOrEqual),
            ("true and false", BinaryOperator::And),
            ("true or false", BinaryOperator::Or),
            ("true xor false", BinaryOperator::Xor), // Now supported!
            ("true implies false", BinaryOperator::Implies), // Now supported!
            ("'a' & 'b'", BinaryOperator::Concatenate),
            ("a | b", BinaryOperator::Union), // Union is handled specially
            ("1 in collection", BinaryOperator::In),
            ("collection contains 1", BinaryOperator::Contains),
        ];

        for (expression, expected_op) in test_cases {
            let result = parse(expression);
            assert!(result.is_ok(), "Failed to parse: {}", expression);

            match result.unwrap() {
                ExpressionNode::BinaryOperation(node) => {
                    assert_eq!(
                        node.operator, expected_op,
                        "Wrong operator for: {}",
                        expression
                    );
                }
                ExpressionNode::Union(_) if expected_op == BinaryOperator::Union => {
                    // Union is handled specially with its own node type
                }
                other => panic!(
                    "Expected binary operation for '{}', got: {:?}",
                    expression, other
                ),
            }
        }
    }

    #[test]
    fn test_union_vs_concatenation_precedence() {
        // Per FHIRPath spec:
        // - Level 5: +, -, & (concatenation) - binds tighter
        // - Level 7: | (union) - binds looser
        // Expression: 'A' & 'B' | 'C' & 'D'
        // Should parse as: ('A' & 'B') | ('C' & 'D')
        // NOT as: 'A' & ('B' | 'C') & 'D'
        let result = parse("'A' & 'B' | 'C' & 'D'").unwrap();

        // Top level should be Union, not Concatenation
        if let ExpressionNode::Union(union_node) = result {
            // Left side should be 'A' & 'B'
            if let ExpressionNode::BinaryOperation(left_concat) = *union_node.left {
                assert_eq!(
                    left_concat.operator,
                    BinaryOperator::Concatenate,
                    "Left side should be concatenation"
                );
            } else {
                panic!("Left side should be a binary operation (concatenation)");
            }

            // Right side should be 'C' & 'D'
            if let ExpressionNode::BinaryOperation(right_concat) = *union_node.right {
                assert_eq!(
                    right_concat.operator,
                    BinaryOperator::Concatenate,
                    "Right side should be concatenation"
                );
            } else {
                panic!("Right side should be a binary operation (concatenation)");
            }
        } else {
            panic!("Top level should be Union, got: {:?}", result);
        }
    }
}
