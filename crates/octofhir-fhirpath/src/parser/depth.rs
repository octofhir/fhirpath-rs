//! Bounds for recursive grammar constructs and chains built by the Pratt parser.

use crate::ast::ExpressionNode;
use smallvec::SmallVec;

pub(super) fn message(max: usize) -> String {
    format!("Expression exceeds the configured maximum depth of {max}")
}

/// Guard the recursive calls before entering the grammar. The source has
/// already had comments removed. Quoted text includes escaped delimiters.
pub(super) fn check_source(source: &str, max: usize) -> Result<(), String> {
    if source.len() <= max {
        return Ok(());
    }
    let mut nesting: usize = 0;
    let mut prefixes = 0;
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' | '`' => {
                while let Some(next) = chars.next() {
                    if next == '\\' {
                        chars.next();
                    } else if next == c {
                        break;
                    }
                }
            }
            '(' | '[' | '{' => {
                nesting += 1;
                if nesting > max {
                    return Err(message(max));
                }
            }
            ')' | ']' | '}' => nesting = nesting.saturating_sub(1),
            c if c.is_whitespace() => continue,
            '+' | '-' => {
                prefixes += 1;
                // The first sign can be a binary operator.
                if prefixes > max.saturating_add(1) {
                    return Err(message(max));
                }
                continue;
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = chars.as_str();
                while chars
                    .clone()
                    .next()
                    .is_some_and(|next| next.is_ascii_alphanumeric() || next == '_')
                {
                    chars.next();
                }
                let word = &start[..start.len() - chars.as_str().len()];
                if c == 'n' && word == "ot" {
                    prefixes += 1;
                    if prefixes > max.saturating_add(1) {
                        return Err(message(max));
                    }
                    continue;
                }
            }
            _ => {}
        }
        prefixes = 0;
    }
    Ok(())
}

/// A sequence of binary, unary or postfix operators can produce a deep
/// tree without nested delimiters. Use the actual parsed tree so that
/// precedence, argument count and literal syntax do not distort the count.
pub(super) fn check_tree(mut root: ExpressionNode, max: usize) -> Result<ExpressionNode, String> {
    let mut stack = SmallVec::<[(&mut ExpressionNode, usize); 8]>::new();
    stack.push((&mut root, 0));
    while let Some((node, depth)) = stack.pop() {
        if depth > max {
            drop(stack);
            // A deep chain can overflow the native stack during recursive
            // Box destruction. Detach children before dropping each node.
            let mut discard = vec![root];
            while let Some(mut node) = discard.pop() {
                children(&mut node, |child| {
                    discard.push(std::mem::replace(child, ExpressionNode::identifier("")));
                });
            }
            return Err(message(max));
        }
        children(node, |child| stack.push((child, depth + 1)));
    }
    drop(stack);
    Ok(root)
}

fn children<'a>(node: &'a mut ExpressionNode, mut visit: impl FnMut(&'a mut ExpressionNode)) {
    use ExpressionNode as E;
    match node {
        E::PropertyAccess(n) => visit(&mut n.object),
        E::IndexAccess(n) => {
            visit(&mut n.object);
            visit(&mut n.index);
        }
        E::BinaryOperation(n) => {
            visit(&mut n.left);
            visit(&mut n.right);
        }
        E::UnaryOperation(n) => visit(&mut n.operand),
        E::Lambda(n) => visit(&mut n.body),
        E::Collection(n) => n.elements.iter_mut().for_each(visit),
        E::InstanceSelector(n) => n.elements.iter_mut().for_each(|(_, value)| visit(value)),
        E::FunctionCall(n) => n.arguments.iter_mut().for_each(visit),
        E::MethodCall(n) => {
            visit(&mut n.object);
            n.arguments.iter_mut().for_each(visit);
        }
        E::Parenthesized(n) => visit(n),
        E::TypeCast(n) => visit(&mut n.expression),
        E::Filter(n) => {
            visit(&mut n.base);
            visit(&mut n.condition);
        }
        E::Union(n) => {
            visit(&mut n.left);
            visit(&mut n.right);
        }
        E::TypeCheck(n) => visit(&mut n.expression),
        E::Path(n) => visit(&mut n.base),
        E::Literal(_) | E::Identifier(_) | E::Variable(_) | E::TypeInfo(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::parser::{ParserConfig, ParsingMode, parse_with_config, parse_with_mode};

    #[test]
    fn nesting_and_tree_depth_have_an_inclusive_configurable_limit() {
        for mode in [ParsingMode::Fast, ParsingMode::Analysis] {
            for (source, depth) in [
                ("(((1)))", 3),
                ("iif(true, iif(true, 1, 0), 0)", 2),
                ("Patient.name.first().family", 3),
                ("a[1][2][3]", 3),
                ("true.not().not().not()", 3),
                ("1 + 2 + 3 + 4", 3),
                ("-(-1)", 3),
                ("1 + 2 * 3 = 7", 3),
            ] {
                for max_depth in [depth - 1, depth] {
                    let result = parse_with_config(
                        source,
                        mode,
                        ParserConfig {
                            max_depth,
                            ..Default::default()
                        },
                    );
                    assert_eq!(
                        result.success,
                        max_depth == depth,
                        "{source}, {mode:?} max depth {max_depth}, {:?}",
                        result.first_error()
                    );
                    if !result.success {
                        assert!(result.has_errors());
                        assert!(result.ast.is_none());
                    }
                }
            }
        }
    }

    #[test]
    fn siblings_comments_dates_and_escaped_quotes_do_not_increase_depth() {
        let many = format!("{{{}}}", vec!["1"; 128].join(", "));
        for mode in [ParsingMode::Fast, ParsingMode::Analysis] {
            for source in [
                "/* (((((( */ '😀(((' // ))))",
                r#"'a\'b((((' "#,
                r#"`member\`((((`"#,
                "iif(true, 1, 0)",
                "@2024-03-01T12:34:56.123+01:00",
                &many,
            ] {
                let result = parse_with_config(
                    source,
                    mode,
                    ParserConfig {
                        max_depth: 1,
                        ..Default::default()
                    },
                );
                assert!(
                    result.success,
                    "{mode:?}: {source}: {:?}",
                    result.first_error()
                );
            }
        }
    }

    #[test]
    fn default_limit_can_be_increased_for_a_trusted_expression() {
        let source = format!(
            "x{}",
            ".member".repeat(ParserConfig::default().max_depth + 1)
        );
        for mode in [ParsingMode::Fast, ParsingMode::Analysis] {
            let result = parse_with_mode(&source, mode);
            assert!(!result.success);
            assert!(result.first_error().unwrap().contains("maximum depth"));
            let config = ParserConfig {
                max_depth: 110,
                ..Default::default()
            };
            assert!(parse_with_config(&source, mode, config).success);
        }
    }

    #[test]
    fn redundant_parentheses_unary_chains_and_trailing_syntax_errors_are_bounded() {
        for mode in [ParsingMode::Fast, ParsingMode::Analysis] {
            for source in [
                format!("{}1{}", "(".repeat(256), ")".repeat(256)),
                format!("{}1", "+".repeat(256)),
                format!("{}true", "not ".repeat(256)),
                format!("true{} ..", ".not()".repeat(256)),
                format!("1{}", " + 1".repeat(256)),
            ] {
                let result = parse_with_mode(&source, mode);
                assert!(result.has_errors());
                assert!(result.ast.is_none());
            }
        }
    }
}
