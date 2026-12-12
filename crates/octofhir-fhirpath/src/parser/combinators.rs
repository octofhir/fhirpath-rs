//! Shared parser combinators for FHIRPath tokenization and parsing
//!
//! This module provides reusable Chumsky parser combinators that can be shared
//! between production and analysis parsers. This avoids duplication and ensures
//! consistent tokenization behavior.

use chumsky::extra;
use chumsky::prelude::*;
use rust_decimal::Decimal;

use crate::ast::{
    ExpressionNode, IdentifierNode, LiteralNode, LiteralValue, UnaryOperationNode, UnaryOperator,
    VariableNode,
};
use crate::core::SourceLocation;
use crate::core::temporal::{PrecisionDate, PrecisionDateTime, PrecisionTime};

/// Convert a chumsky `SimpleSpan` to a `SourceLocation`.
/// Line/column are set to 0 since computing them requires the full source text;
/// `offset` and `length` are the byte range — sufficient for semantic tokens and diagnostics.
fn span_to_loc(span: SimpleSpan) -> SourceLocation {
    SourceLocation::new(0, 0, span.start, span.end - span.start)
}

/// Resolve FHIRPath `\`-escapes in the raw body of a string literal or delimited identifier
/// (FHIRPath §1.4.1.2).
///
/// `\'`, `\"`, `` \` ``, `\r`, `\n`, `\t`, `\f`, `\\` and `\uXXXX` are escapes; `\uXXXX`
/// is a UTF-16 code unit, and a surrogate must pair with its partner. A `\` before any other
/// character is dropped (`'\p'` is `'p'`). A `\u` without four hex digits is an error.
pub fn unescape_fhirpath(raw: &str) -> std::result::Result<String, String> {
    fn hex4(chars: &[char], at: usize) -> Option<u32> {
        let digits = chars.get(at..at + 4)?;
        if !digits.iter().all(char::is_ascii_hexdigit) {
            return None;
        }
        u32::from_str_radix(&digits.iter().collect::<String>(), 16).ok()
    }

    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c != '\\' {
            out.push(c);
            i += 1;
            continue;
        }
        let Some(&next) = chars.get(i + 1) else {
            // A trailing `\` is ignored.
            break;
        };
        i += 2;
        match next {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'f' => out.push('\x0C'),
            'u' => match hex4(&chars, i) {
                Some(unit) => {
                    i += 4;
                    if (0xD800..0xDC00).contains(&unit) {
                        let low = (chars.get(i) == Some(&'\\') && chars.get(i + 1) == Some(&'u'))
                            .then(|| hex4(&chars, i + 2))
                            .flatten()
                            .filter(|low| (0xDC00..0xE000).contains(low))
                            .ok_or_else(|| format!("Unpaired surrogate escape \\u{unit:04X}"))?;
                        i += 6;
                        let scalar = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                        out.push(char::from_u32(scalar).ok_or("Invalid surrogate pair")?);
                    } else {
                        out.push(
                            char::from_u32(unit).ok_or_else(|| {
                                format!("Unpaired surrogate escape \\u{unit:04X}")
                            })?,
                        );
                    }
                }
                // The official suite treats a malformed `\u` escape as a syntax error
                // (testLiteralUnicodeInvalid), although the spec text drops the `\`.
                None => {
                    return Err(
                        "Invalid unicode escape: \\u must be followed by four hex digits".into(),
                    );
                }
            },
            // `\\`, `\'`, `\"`, `` \` `` and every unrecognised sequence keep the character.
            other => out.push(other),
        }
    }
    Ok(out)
}

/// Raw body of a literal delimited by `quote`: any character but the quote or `\`, or `\`
/// followed by any character (kept verbatim for [`unescape_fhirpath`]).
fn delimited_body<'a>(
    quote: char,
    extra_stops: &'static [char],
) -> impl Parser<'a, &'a str, String, extra::Err<Rich<'a, char>>> + Clone {
    any()
        .filter(move |c: &char| *c != quote && *c != '\\' && !extra_stops.contains(c))
        .map(|c: char| {
            let mut s = String::new();
            s.push(c);
            s
        })
        .or(just('\\').then(any()).map(|(b, c): (char, char)| {
            let mut s = String::new();
            s.push(b);
            s.push(c);
            s
        }))
        .repeated()
        .collect::<Vec<String>>()
        .map(|parts| parts.concat())
}

/// A function argument, optionally followed by a sort direction (`asc` or `desc`, as in
/// `sort(family desc, given.first())`). `expr desc` is read as `-(expr)`, the descending
/// form `sort()` already understands; `expr asc` is `expr`.
pub fn call_argument<'a, P>(
    expr: P,
) -> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone
where
    P: Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone,
{
    let direction = text::ident()
        .padded()
        .try_map(|word: &str, span| match word {
            "asc" => Ok(false),
            "desc" => Ok(true),
            _ => Err(Rich::custom(span, "expected asc or desc")),
        });
    expr.then(direction.or_not())
        .map_with(|(argument, descending), extra| match descending {
            Some(true) => ExpressionNode::UnaryOperation(UnaryOperationNode {
                operator: UnaryOperator::Negate,
                operand: Box::new(argument),
                location: Some(span_to_loc(extra.span())),
            }),
            _ => argument,
        })
}

/// Instance selector (FHIRPath §1.5.2.3): `[type] { element: value, ... }`, with `{ : }` for
/// an object with no elements. The type is optional and may be qualified (`FHIR.Coding`).
/// `{ }` without a `:` stays the empty collection.
pub fn instance_selector<'a, P>(
    expr: P,
) -> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone
where
    P: Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone + 'a,
{
    let name = || {
        identifier_parser().try_map(|node, span| match node {
            ExpressionNode::Identifier(identifier) => Ok(identifier.name),
            _ => Err(Rich::custom(span, "expected an identifier")),
        })
    };
    let type_name = name()
        .then(just('.').ignore_then(name()).or_not())
        .map(|(first, second)| match second {
            Some(second) => format!("{first}.{second}"),
            None => first,
        });
    let element = name()
        .then_ignore(just(':').padded())
        .then(expr)
        .map(|(name, value)| (name, value));
    let body = choice((
        just(':').padded().to(Vec::new()),
        element
            .separated_by(just(',').padded())
            .at_least(1)
            .collect::<Vec<_>>(),
    ))
    .delimited_by(just('{').padded(), just('}').padded());
    type_name
        .then_ignore(text::whitespace())
        .or_not()
        .then(body)
        .map_with(|(type_name, elements), extra| {
            ExpressionNode::InstanceSelector(crate::ast::InstanceSelectorNode {
                type_name,
                elements,
                location: Some(span_to_loc(extra.span())),
            })
        })
}

/// The arguments of a method called on `object`: `%factory.create(Patient)` takes a type
/// specifier, which is passed on as the type's name (`%factory.create('Patient')`), since
/// the factory functions receive evaluated arguments.
pub fn resolve_method_arguments(
    object: &ExpressionNode,
    method: &str,
    mut arguments: Vec<ExpressionNode>,
) -> Vec<ExpressionNode> {
    let is_factory = matches!(object, ExpressionNode::Variable(v) if v.name == "factory");
    if is_factory && method == "create" && arguments.len() == 1 {
        let type_name = match &arguments[0] {
            ExpressionNode::Identifier(identifier) => Some(identifier.name.clone()),
            ExpressionNode::PropertyAccess(access) => match access.object.as_ref() {
                ExpressionNode::Identifier(namespace) if namespace.name == "FHIR" => {
                    Some(access.property.clone())
                }
                _ => None,
            },
            ExpressionNode::TypeInfo(type_info) => Some(type_info.name.clone()),
            _ => None,
        };
        if let Some(type_name) = type_name {
            let location = arguments[0].location().cloned();
            arguments[0] = ExpressionNode::Literal(LiteralNode {
                value: LiteralValue::String(type_name),
                location,
            });
        }
    }
    arguments
}

/// The registry name of a method called on `object`.
///
/// `%server` operations share names with other functions (`create` is also `%factory.create`),
/// so they are registered as `serverCreate`, `serverSearch`, ...; a call such as
/// `%server.create(r)` or `%server.at(url).search(...)` is resolved to that name here.
pub fn resolve_method_name(object: &ExpressionNode, method: String) -> String {
    fn is_server(mut expr: &ExpressionNode) -> bool {
        while let ExpressionNode::MethodCall(call) = expr {
            if call.method != "at" {
                return false;
            }
            expr = &call.object;
        }
        matches!(expr, ExpressionNode::Variable(v) if v.name == "server")
    }
    const SERVER_METHODS: [(&str, &str); 6] = [
        ("create", "serverCreate"),
        ("update", "serverUpdate"),
        ("delete", "serverDelete"),
        ("patch", "serverPatch"),
        ("search", "serverSearch"),
        ("validate", "serverValidate"),
    ];
    if let Some((_, registered)) = SERVER_METHODS.iter().find(|(name, _)| *name == method)
        && is_server(object)
    {
        return (*registered).to_string();
    }
    method
}

/// Parser for string literals with single quotes (supports multi-line and escapes)
pub fn string_literal_parser_single<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    just('\'')
        .ignore_then(delimited_body('\'', &[]))
        .then_ignore(just('\''))
        .try_map_with(|raw: String, extra| {
            let value = unescape_fhirpath(&raw).map_err(|msg| Rich::custom(extra.span(), msg))?;
            Ok(ExpressionNode::Literal(LiteralNode {
                value: LiteralValue::String(value),
                location: Some(span_to_loc(extra.span())),
            }))
        })
}

/// Parser for string literals with double quotes (supports multi-line and escapes)
pub fn string_literal_parser_double<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    just('"')
        .ignore_then(delimited_body('"', &[]))
        .then_ignore(just('"'))
        .try_map_with(|raw: String, extra| {
            let value = unescape_fhirpath(&raw).map_err(|msg| Rich::custom(extra.span(), msg))?;
            Ok(ExpressionNode::Literal(LiteralNode {
                value: LiteralValue::String(value),
                location: Some(span_to_loc(extra.span())),
            }))
        })
}

/// Combined string literal parser (single or double quotes)
pub fn string_literal_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    choice((
        string_literal_parser_single(),
        string_literal_parser_double(),
    ))
}

/// Parser for integer and decimal numbers (with optional units for quantities)
pub fn number_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    // Handle both regular integers and leading-zero decimals properly
    let base_number = choice((
        // Handle decimals with leading zeros like 0.0034
        just("0.")
            .ignore_then(
                one_of("0123456789")
                    .repeated()
                    .at_least(1)
                    .collect::<String>(),
            )
            .map(|frac_part| format!("0.{frac_part}")),
        // Handle regular integers and decimals
        one_of("0123456789")
            .repeated()
            .at_least(1)
            .collect::<String>()
            .then(
                just('.')
                    .ignore_then(
                        one_of("0123456789")
                            .repeated()
                            .at_least(1)
                            .collect::<String>(),
                    )
                    .or_not(),
            )
            .map(|(int_part, frac_part)| {
                if let Some(frac) = frac_part {
                    format!("{int_part}.{frac}")
                } else {
                    int_part
                }
            }),
    ));

    // Allow optional leading '+' or '-' for polarity
    let signed_number = choice((
        just('+').ignore_then(base_number),
        just('-')
            .ignore_then(base_number)
            .map(|num| format!("-{num}")),
        base_number,
    ));

    // Check for 'L' suffix (Long literal - FHIRPath v3.0.0-ballot STU)
    signed_number
        .then(just('L').or_not())
        .then(
            // Enhanced unit specification - supports both quoted ('mg') and unquoted units (days, hours, etc.)
            // Note: Units are NOT allowed after Long literals (42L 'mg' is invalid)
            just(' ')
                .repeated()
                .at_least(0)
                .ignore_then(choice((
                    // Quoted units like 'mg', 'kg'
                    just('\'')
                        .ignore_then(none_of(['\'']).repeated().collect::<String>())
                        .then_ignore(just('\'')),
                    // Unquoted units like days, hours, weeks, months, years, milliseconds
                    choice((
                        just("milliseconds").to("milliseconds".to_string()),
                        just("millisecond").to("millisecond".to_string()),
                        just("days").to("days".to_string()),
                        just("day").to("day".to_string()),
                        just("hours").to("hours".to_string()),
                        just("hour").to("hour".to_string()),
                        just("minutes").to("minutes".to_string()),
                        just("minute").to("minute".to_string()),
                        just("seconds").to("seconds".to_string()),
                        just("second").to("second".to_string()),
                        just("weeks").to("weeks".to_string()),
                        just("week").to("week".to_string()),
                        just("months").to("months".to_string()),
                        just("month").to("month".to_string()),
                        just("years").to("years".to_string()),
                        just("year").to("year".to_string()),
                    )),
                )))
                .or_not(),
        )
        .map_with(
            |((number_str, is_long), unit): ((String, Option<char>), Option<String>), extra| {
                let loc = Some(span_to_loc(extra.span()));
                // Handle Long literal (with 'L' suffix)
                if is_long.is_some() {
                    return match number_str.parse::<i64>() {
                        Ok(num) => ExpressionNode::Literal(LiteralNode {
                            value: LiteralValue::Long(num),
                            location: loc,
                        }),
                        Err(_) => ExpressionNode::Literal(LiteralNode {
                            value: LiteralValue::String(format!("{number_str}L")),
                            location: loc,
                        }),
                    };
                }

                // Try to parse as decimal first (handles both integers and decimals)
                match number_str.parse::<Decimal>() {
                    Ok(decimal) => {
                        if let Some(unit_str) = unit {
                            ExpressionNode::Literal(LiteralNode {
                                value: LiteralValue::Quantity {
                                    value: decimal,
                                    unit: Some(unit_str),
                                },
                                location: loc,
                            })
                        } else if number_str.contains('.') {
                            ExpressionNode::Literal(LiteralNode {
                                value: LiteralValue::Decimal(decimal),
                                location: loc,
                            })
                        } else {
                            match number_str.parse::<i64>() {
                                Ok(num) => ExpressionNode::Literal(LiteralNode {
                                    value: LiteralValue::Integer(num),
                                    location: loc,
                                }),
                                Err(_) => ExpressionNode::Literal(LiteralNode {
                                    value: LiteralValue::Decimal(decimal),
                                    location: loc,
                                }),
                            }
                        }
                    }
                    Err(_) => ExpressionNode::Literal(LiteralNode {
                        value: LiteralValue::String(number_str),
                        location: loc,
                    }),
                }
            },
        )
}

/// Parser for boolean literals
pub fn boolean_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    choice((
        text::ascii::keyword("true").map_with(|_, extra| {
            ExpressionNode::Literal(LiteralNode {
                value: LiteralValue::Boolean(true),
                location: Some(span_to_loc(extra.span())),
            })
        }),
        text::ascii::keyword("false").map_with(|_, extra| {
            ExpressionNode::Literal(LiteralNode {
                value: LiteralValue::Boolean(false),
                location: Some(span_to_loc(extra.span())),
            })
        }),
    ))
}

/// Parser for DateTime literals (@2021-01-01, @T15:30:00, @2021-01-01T15:30:00Z, @2015-02-04T14:34:28.123)
pub fn datetime_literal_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    just('@')
        .ignore_then(choice((
            // Time only: @T15:30:00
            time_only_parser(),
            // Unified date/datetime parser (also handles date-only)
            datetime_date_or_full_parser(),
        )))
        .map_with(|mut node, extra| {
            // Attach the span of the entire @... literal (including the '@' prefix)
            if let ExpressionNode::Literal(lit) = &mut node {
                lit.location = Some(span_to_loc(extra.span()));
            }
            node
        })
}

/// Parse date format string (YYYY-MM-DD, YYYY-MM, or YYYY)
fn date_format_str<'a>() -> impl Parser<'a, &'a str, String, extra::Err<Rich<'a, char>>> + Clone {
    // Parse exactly 4 digits for year (YYYY)
    one_of("0123456789")
        .repeated()
        .exactly(4)
        .collect::<String>()
        .then(
            just('-')
                .ignore_then(
                    // Parse exactly 2 digits for month (MM)
                    one_of("0123456789")
                        .repeated()
                        .exactly(2)
                        .collect::<String>(),
                )
                .or_not(),
        )
        .then(
            just('-')
                .ignore_then(
                    // Parse exactly 2 digits for day (DD)
                    one_of("0123456789")
                        .repeated()
                        .exactly(2)
                        .collect::<String>(),
                )
                .or_not(),
        )
        .map(|((year, month), day)| {
            if let Some(day) = day {
                format!("{}-{}-{}", year, month.unwrap(), day)
            } else if let Some(month) = month {
                format!("{year}-{month}")
            } else {
                year.to_string()
            }
        })
}

/// Parse time format string (HH:MM:SS.sss, HH:MM:SS, HH:MM, or HH)
fn time_format_str<'a>() -> impl Parser<'a, &'a str, String, extra::Err<Rich<'a, char>>> + Clone {
    // Parse exactly 2 digits for hour (HH)
    one_of("0123456789")
        .repeated()
        .exactly(2)
        .collect::<String>()
        .then(
            just(':')
                .ignore_then(
                    // Parse exactly 2 digits for minute (MM)
                    one_of("0123456789")
                        .repeated()
                        .exactly(2)
                        .collect::<String>(),
                )
                .or_not(),
        )
        .then(
            just(':')
                .ignore_then(
                    // Parse exactly 2 digits for second (SS)
                    one_of("0123456789")
                        .repeated()
                        .exactly(2)
                        .collect::<String>(),
                )
                .or_not(),
        )
        .then(
            // Only consume '.' if it is followed by 1-3 digits, otherwise leave it for method/property access
            just('.')
                .then(
                    one_of("0123456789").then(
                        one_of("0123456789")
                            .repeated()
                            .at_most(2)
                            .collect::<String>(),
                    ),
                )
                .map(|(_, (first, rest_str))| {
                    let mut s = String::new();
                    s.push(first);
                    for c in rest_str.chars() {
                        s.push(c);
                    }
                    s
                })
                .or_not(),
        )
        .map(|(((hour, minute), second), millis)| {
            let mut time_str = hour.to_string();
            if let Some(min) = minute {
                time_str.push_str(&format!(":{min}"));
                if let Some(sec) = second {
                    time_str.push_str(&format!(":{sec}"));
                    if let Some(ms) = millis {
                        // Pad milliseconds to 3 digits if needed
                        time_str.push_str(&format!(".{ms:0<3}"));
                    }
                }
            }
            time_str
        })
}

/// Parse timezone format string (Z, +HH:MM, -HH:MM)
fn timezone_format_str<'a>() -> impl Parser<'a, &'a str, String, extra::Err<Rich<'a, char>>> + Clone
{
    choice((
        just('Z').to("Z".to_string()),
        just('+')
            .or(just('-'))
            .then(
                // Parse exactly 2 digits for timezone hour (HH)
                one_of("0123456789")
                    .repeated()
                    .exactly(2)
                    .collect::<String>(),
            )
            .then_ignore(just(':'))
            .then(
                // Parse exactly 2 digits for timezone minute (MM)
                one_of("0123456789")
                    .repeated()
                    .exactly(2)
                    .collect::<String>(),
            )
            .map(|((sign, hours), mins)| format!("{sign}{hours}:{mins}")),
    ))
}

/// Parse full datetime format: 2021-01-01T15:30:00Z
#[allow(dead_code)]
fn datetime_full_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    // Parse date, then require 'T' immediately followed by a valid time
    date_format_str()
        .then(just('T').ignore_then(time_format_str()))
        .then(timezone_format_str().or_not())
        .try_map(|((date_str, time_str), tz_opt), span| {
            let full_str = if let Some(tz) = tz_opt {
                format!("{date_str}T{time_str}{tz}")
            } else {
                format!("{date_str}T{time_str}")
            };

            // Use temporal module for precision-aware parsing
            PrecisionDateTime::parse(&full_str)
                .ok_or_else(|| Rich::custom(span, format!("Invalid datetime format: {full_str}")))
                .map(|precision_dt| {
                    ExpressionNode::Literal(LiteralNode {
                        value: LiteralValue::DateTime(precision_dt),
                        location: None,
                    })
                })
        })
}

/// Parse a date-only value marked as DateTime using trailing 'T': 2021-01-01T, 2021-01T, or 2021T
#[allow(dead_code)]
fn datetime_date_shorthand_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    date_format_str()
        .then_ignore(just('T'))
        // Ensure no time component follows (prevent ambiguity with full datetime)
        .then_ignore(one_of("0123456789").not())
        .try_map(|date_str, span| {
            // Parse as date and then lift to DateTime at midnight with corresponding precision
            if let Some(pdate) = PrecisionDate::parse(&date_str) {
                use chrono::{DateTime, FixedOffset, NaiveTime};
                let ndt = pdate
                    .date
                    .and_time(NaiveTime::from_hms_opt(0, 0, 0).unwrap());
                let offset =
                    FixedOffset::east_opt(0).ok_or_else(|| Rich::custom(span, "Invalid offset"))?;
                let dt: DateTime<FixedOffset> = DateTime::from_naive_utc_and_offset(ndt, offset);
                let precision = match pdate.precision {
                    crate::core::temporal::TemporalPrecision::Year => {
                        crate::core::temporal::TemporalPrecision::Year
                    }
                    crate::core::temporal::TemporalPrecision::Month => {
                        crate::core::temporal::TemporalPrecision::Month
                    }
                    _ => crate::core::temporal::TemporalPrecision::Day,
                };
                Ok(ExpressionNode::Literal(LiteralNode {
                    value: LiteralValue::DateTime(PrecisionDateTime::new(dt, precision)),
                    location: None,
                }))
            } else {
                Err(Rich::custom(
                    span,
                    format!("Invalid date format: {date_str}"),
                ))
            }
        })
}

/// Combined parser: parses a date followed by either a full time (DateTime) or a shorthand trailing 'T'
fn datetime_date_or_full_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    use chumsky::prelude::empty;
    date_format_str()
        .then(
            // Optionally parse 'T' followed by either a time(+tz) or nothing (shorthand)
            just('T')
                .ignore_then(
                    // Prefer a real time if present
                    time_format_str()
                        .then(timezone_format_str().or_not())
                        .map(|(time_str, tz_opt)| Some((time_str, tz_opt)))
                        .or(empty().to(None)),
                )
                .or_not(),
        )
        .try_map(|(date_str, t_opt), span| {
            match t_opt {
                None => {
                    // No 'T' – this is a pure Date literal
                    if let Some(pdate) = PrecisionDate::parse(&date_str) {
                        Ok(ExpressionNode::Literal(LiteralNode {
                            value: LiteralValue::Date(pdate),
                            location: None,
                        }))
                    } else {
                        Err(Rich::custom(
                            span,
                            format!("Invalid date format: {date_str}"),
                        ))
                    }
                }
                Some(None) => {
                    // Shorthand: date with trailing 'T'
                    if let Some(pdate) = PrecisionDate::parse(&date_str) {
                        use chrono::{DateTime, FixedOffset, NaiveTime};
                        let ndt = pdate
                            .date
                            .and_time(NaiveTime::from_hms_opt(0, 0, 0).unwrap());
                        let offset = FixedOffset::east_opt(0)
                            .ok_or_else(|| Rich::custom(span, "Invalid offset"))?;
                        let dt: DateTime<FixedOffset> =
                            DateTime::from_naive_utc_and_offset(ndt, offset);
                        let precision = match pdate.precision {
                            crate::core::temporal::TemporalPrecision::Year => {
                                crate::core::temporal::TemporalPrecision::Year
                            }
                            crate::core::temporal::TemporalPrecision::Month => {
                                crate::core::temporal::TemporalPrecision::Month
                            }
                            _ => crate::core::temporal::TemporalPrecision::Day,
                        };
                        Ok(ExpressionNode::Literal(LiteralNode {
                            value: LiteralValue::DateTime(PrecisionDateTime::new_with_tz(
                                dt, precision, false,
                            )),
                            location: None,
                        }))
                    } else {
                        Err(Rich::custom(
                            span,
                            format!("Invalid date format: {date_str}"),
                        ))
                    }
                }
                Some(Some((time_str, tz_opt))) => {
                    // Full datetime (with or without timezone)
                    if let Some(tz) = tz_opt {
                        // Delegate to precision parser for timezone cases
                        let full_str = format!("{date_str}T{time_str}{tz}");
                        PrecisionDateTime::parse(&full_str)
                            .ok_or_else(|| {
                                Rich::custom(span, format!("Invalid datetime format: {full_str}"))
                            })
                            .map(|precision_dt| {
                                ExpressionNode::Literal(LiteralNode {
                                    value: LiteralValue::DateTime(precision_dt),
                                    location: None,
                                })
                            })
                    } else {
                        // No timezone: construct from date + time manually to better control precision
                        use chrono::{DateTime, FixedOffset, NaiveTime};
                        // Parse date
                        let pdate = PrecisionDate::parse(&date_str).ok_or_else(|| {
                            Rich::custom(span, format!("Invalid date format: {date_str}"))
                        })?;

                        // Determine time precision and parse
                        let (ntime, precision) = if time_str.len() == 2 {
                            // HH
                            let hour: u32 = time_str.parse().map_err(|_| {
                                Rich::custom(span, format!("Invalid hour: {time_str}"))
                            })?;
                            let t = NaiveTime::from_hms_opt(hour, 0, 0).ok_or_else(|| {
                                Rich::custom(span, format!("Invalid hour value: {time_str}"))
                            })?;
                            (t, crate::core::temporal::TemporalPrecision::Hour)
                        } else if time_str.len() == 5 && time_str.chars().nth(2) == Some(':') {
                            // HH:MM
                            let t =
                                NaiveTime::parse_from_str(&time_str, "%H:%M").map_err(|_| {
                                    Rich::custom(
                                        span,
                                        format!("Invalid time (minute) format: {time_str}"),
                                    )
                                })?;
                            (t, crate::core::temporal::TemporalPrecision::Minute)
                        } else if time_str.len() == 8 {
                            // HH:MM:SS
                            let t =
                                NaiveTime::parse_from_str(&time_str, "%H:%M:%S").map_err(|_| {
                                    Rich::custom(
                                        span,
                                        format!("Invalid time (second) format: {time_str}"),
                                    )
                                })?;
                            (t, crate::core::temporal::TemporalPrecision::Second)
                        } else if time_str.len() == 12 && time_str.chars().nth(8) == Some('.') {
                            // HH:MM:SS.sss
                            let t = NaiveTime::parse_from_str(&time_str, "%H:%M:%S%.3f").map_err(
                                |_| {
                                    Rich::custom(
                                        span,
                                        format!("Invalid time (millisecond) format: {time_str}"),
                                    )
                                },
                            )?;
                            (t, crate::core::temporal::TemporalPrecision::Millisecond)
                        } else {
                            return Err(Rich::custom(
                                span,
                                format!("Unrecognized time format: {time_str}"),
                            ));
                        };

                        // Build fixed-offset datetime (UTC)
                        let ndt = pdate.date.and_time(ntime);
                        let offset = FixedOffset::east_opt(0)
                            .ok_or_else(|| Rich::custom(span, "Invalid offset"))?;
                        let dt: DateTime<FixedOffset> =
                            DateTime::from_naive_utc_and_offset(ndt, offset);
                        Ok(ExpressionNode::Literal(LiteralNode {
                            value: LiteralValue::DateTime(PrecisionDateTime::new_with_tz(
                                dt, precision, false,
                            )),
                            location: None,
                        }))
                    }
                }
            }
        })
}

/// Parse date only format: 2021-01-01, 2021-01, or 2021 (only if not followed by T)
#[allow(dead_code)]
fn date_only_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    // Kept for potential future use, but not referenced anymore since
    // `datetime_date_or_full_parser` handles date-only as well.
    date_format_str().try_map(|date_str, span| {
        PrecisionDate::parse(&date_str)
            .ok_or_else(|| Rich::custom(span, format!("Invalid date format: {date_str}")))
            .map(|precision_date| {
                ExpressionNode::Literal(LiteralNode {
                    value: LiteralValue::Date(precision_date),
                    location: None,
                })
            })
    })
}

/// Parse time only format: T15:30:00
fn time_only_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    just('T')
        .ignore_then(time_format_str())
        .try_map(|time_str, span| {
            // Use temporal module for precision-aware parsing
            PrecisionTime::parse(&time_str)
                .ok_or_else(|| Rich::custom(span, format!("Invalid time format: {time_str}")))
                .map(|precision_time| {
                    ExpressionNode::Literal(LiteralNode {
                        value: LiteralValue::Time(precision_time),
                        location: None,
                    })
                })
        })
}

/// Parser for backtick-delimited identifiers (`identifier`), which take the same escapes as
/// string literals.
pub fn backtick_identifier_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    just('`')
        .ignore_then(delimited_body('`', &['\n', '\r']))
        .then_ignore(just('`'))
        .try_map_with(|raw: String, extra| {
            let name = unescape_fhirpath(&raw).map_err(|msg| Rich::custom(extra.span(), msg))?;
            if name.is_empty() {
                return Err(Rich::custom(extra.span(), "Empty delimited identifier"));
            }
            Ok(ExpressionNode::Identifier(IdentifierNode {
                name,
                location: Some(span_to_loc(extra.span())),
            }))
        })
}

/// Parser for identifiers (including keywords and backtick-delimited)
pub fn identifier_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    choice((
        backtick_identifier_parser(),
        text::ident().map_with(|name: &str, extra| {
            ExpressionNode::Identifier(IdentifierNode {
                name: name.to_string(),
                location: Some(span_to_loc(extra.span())),
            })
        }),
    ))
}

/// Parser for variable references ($variable or %variable)
pub fn variable_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    choice((
        // Standard $variable syntax
        just('$')
            .ignore_then(text::ident())
            .map_with(|name: &str, extra| {
                ExpressionNode::Variable(VariableNode {
                    name: name.to_string(),
                    location: Some(span_to_loc(extra.span())),
                })
            }),
        // FHIRPath %variable syntax (context variables)
        just('%')
            .ignore_then(choice((
                // Support backtick-quoted variable names %`ext-patient-birthTime`
                just('`')
                    .ignore_then(
                        none_of(['`', '\n', '\r'])
                            .repeated()
                            .at_least(1)
                            .collect::<String>(),
                    )
                    .then_ignore(just('`')),
                // Standard identifier variable names
                text::ident().map(|s: &str| s.to_string()),
            )))
            .map_with(|name: String, extra| {
                ExpressionNode::Variable(VariableNode {
                    name,
                    location: Some(span_to_loc(extra.span())),
                })
            }),
    ))
}

/// Parser for all literal types (combined)
pub fn literal_parser<'a>()
-> impl Parser<'a, &'a str, ExpressionNode, extra::Err<Rich<'a, char>>> + Clone {
    choice((
        string_literal_parser(),
        datetime_literal_parser(),
        number_parser(),
        boolean_parser(),
    ))
}

/// Parser for operators - equality
pub fn equals_parser<'a>() -> impl Parser<'a, &'a str, &'a str, extra::Err<Rich<'a, char>>> + Clone
{
    choice((
        just("==").to("="), // Accept == as = (common mistake)
        just("="),
    ))
}

/// Parser for operators - not equals
pub fn not_equals_parser<'a>()
-> impl Parser<'a, &'a str, &'a str, extra::Err<Rich<'a, char>>> + Clone {
    choice((
        just("!=").to("!="),
        just("<>").to("!="), // SQL style, normalized to !=
    ))
}

/// Parser for operators - less than or equal
pub fn less_equal_parser<'a>()
-> impl Parser<'a, &'a str, &'a str, extra::Err<Rich<'a, char>>> + Clone {
    just("<=")
}

/// Parser for operators - greater than or equal  
pub fn greater_equal_parser<'a>()
-> impl Parser<'a, &'a str, &'a str, extra::Err<Rich<'a, char>>> + Clone {
    just(">=")
}

/// Parser for single character operators
pub fn single_char_operators<'a>()
-> impl Parser<'a, &'a str, char, extra::Err<Rich<'a, char>>> + Clone {
    one_of("<>~+-*/|()[].,;")
}

/// Parser for FHIRPath keywords
pub fn keyword_parser<'a>() -> impl Parser<'a, &'a str, &'a str, extra::Err<Rich<'a, char>>> + Clone
{
    choice((
        just("and"),
        just("or"),
        just("xor"),     // Added XOR operator
        just("implies"), // Added IMPLIES operator
        just("not"),
        just("in"),
        just("contains"),
        just("div"),
        just("mod"),
        just("is"), // Added type operators
        just("as"),
    ))
}

/// Parser for whitespace and comments (for analysis mode)
pub fn whitespace_parser<'a>()
-> impl Parser<'a, &'a str, String, extra::Err<Rich<'a, char>>> + Clone {
    one_of(" \t\n\r").repeated().at_least(1).collect::<String>()
}

/// Parser for line comments (single-line and multi-line)
pub fn comment_parser<'a>() -> impl Parser<'a, &'a str, String, extra::Err<Rich<'a, char>>> + Clone
{
    choice((
        // Single-line comment: // comment
        just("//")
            .ignore_then(none_of("\n\r").repeated().collect::<String>())
            .map(|comment| comment.trim().to_string()),
        // Multi-line comment: /* comment */
        just("/*")
            .ignore_then(
                // Match any character until we find */
                none_of("*")
                    .or(just('*').then(none_of("/")).to('*'))
                    .repeated()
                    .collect::<String>(),
            )
            .then_ignore(just("*/"))
            .map(|comment| comment.trim().to_string()),
    ))
}

/// Parser that consumes comments and whitespace (for filtering)
pub fn comment_or_whitespace<'a>()
-> impl Parser<'a, &'a str, (), extra::Err<Rich<'a, char>>> + Clone {
    choice((comment_parser().ignored(), whitespace_parser().ignored()))
}

/// Parser for HTML entities (commonly found in test data)
pub fn html_entity_parser<'a>()
-> impl Parser<'a, &'a str, &'a str, extra::Err<Rich<'a, char>>> + Clone {
    choice((
        just("&lt;").to("<"),
        just("&gt;").to(">"),
        just("&amp;").to("&"),
        just("&quot;").to("\""),
        just("&apos;").to("'"),
    ))
}

// The atom_parser is not needed as each parser can directly use the individual combinators

/// Enhanced error recovery parser that tries to continue parsing after errors
pub fn error_recovery_parser<'a>()
-> impl Parser<'a, &'a str, (), extra::Err<Rich<'a, char>>> + Clone {
    // Skip invalid characters until we find something we can parse
    none_of(" \t\n\r()[]{},.;").repeated().ignored()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string_value(expression: &str) -> String {
        match crate::parser::pratt::parse(expression).unwrap() {
            ExpressionNode::Literal(LiteralNode {
                value: LiteralValue::String(s),
                ..
            }) => s,
            other => panic!("expected a string literal, got {other:?}"),
        }
    }

    #[test]
    fn string_escapes_follow_the_spec_table() {
        assert_eq!(string_value(r"'\p'"), "p");
        assert_eq!(string_value(r"'\\p'"), "\\p");
        assert_eq!(string_value(r"'\3'"), "3");
        assert_eq!(string_value(r"'a\'b'"), "a'b");
        assert_eq!(string_value(r"'\uD83D\uDE00'"), "\u{1F600}");
        assert_eq!(string_value(r"'P\u0065ter'"), "Peter");
        assert!(crate::parser::pratt::parse(r"'\u+041'").is_err());
        assert!(crate::parser::pratt::parse(r"'\uD83D'").is_err());
    }

    #[test]
    fn whitespace_inside_literals_is_kept() {
        assert_eq!(string_value("'a     b'"), "a     b");
        assert_eq!(string_value("'a\n\t b'"), "a\n\t b");
        assert_eq!(
            string_value("  'x // not a comment'  "),
            "x // not a comment"
        );
    }

    #[test]
    fn server_operations_resolve_to_their_registered_names() {
        let method = |expression: &str| match crate::parser::pratt::parse(expression).unwrap() {
            ExpressionNode::MethodCall(call) => call.method,
            other => panic!("expected a method call, got {other:?}"),
        };
        assert_eq!(method("%server.create(%resource)"), "serverCreate");
        assert_eq!(
            method("%server.at('http://x').search(true, {})"),
            "serverSearch"
        );
        assert_eq!(method("%factory.create('Patient')"), "create");
        assert_eq!(method("Patient.name.validate()"), "validate");
        let argument = |expression: &str| match crate::parser::pratt::parse(expression).unwrap() {
            ExpressionNode::MethodCall(call) => call.arguments[0].clone(),
            other => panic!("expected a method call, got {other:?}"),
        };
        for expression in ["%factory.create(Patient)", "%factory.create(FHIR.Patient)"] {
            assert!(matches!(
                argument(expression),
                ExpressionNode::Literal(LiteralNode { value: LiteralValue::String(ref s), .. })
                    if s == "Patient"
            ));
        }
    }

    #[test]
    fn test_string_literal_single_quotes() {
        let parser = string_literal_parser_single();
        let result = parser.parse("'hello'").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            if let LiteralValue::String(s) = lit.value {
                assert_eq!(s, "hello");
            } else {
                panic!("Expected string literal");
            }
        }
    }

    #[test]
    fn test_string_literal_escaped_quotes() {
        let parser = string_literal_parser_single();
        let result = parser.parse(r"'can\'t'").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            if let LiteralValue::String(s) = lit.value {
                assert_eq!(s, "can't");
            } else {
                panic!("Expected string literal with escaped quote");
            }
        }
    }

    #[test]
    fn test_number_parser_integer() {
        let parser = number_parser();
        let result = parser.parse("42").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            if let LiteralValue::Integer(n) = lit.value {
                assert_eq!(n, 42);
            } else {
                panic!("Expected integer literal");
            }
        }
    }

    #[test]
    fn test_number_parser_decimal() {
        let parser = number_parser();
        let result = parser.parse("3.14").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            matches!(lit.value, LiteralValue::Decimal(_));
        }
    }

    #[test]
    fn test_number_parser_long() {
        let parser = number_parser();

        // Test basic long literal
        let result = parser.parse("42L").into_result();
        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            if let LiteralValue::Long(n) = lit.value {
                assert_eq!(n, 42);
            } else {
                panic!("Expected Long literal, got {:?}", lit.value);
            }
        }

        // Test zero long
        let result = parser.parse("0L").into_result();
        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            if let LiteralValue::Long(n) = lit.value {
                assert_eq!(n, 0);
            } else {
                panic!("Expected Long literal, got {:?}", lit.value);
            }
        }

        // Test negative long
        let result = parser.parse("-5L").into_result();
        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            if let LiteralValue::Long(n) = lit.value {
                assert_eq!(n, -5);
            } else {
                panic!("Expected Long literal, got {:?}", lit.value);
            }
        }
    }

    #[test]
    fn test_boolean_parser() {
        let parser = boolean_parser();

        let true_result = parser.parse("true").into_result();
        assert!(true_result.is_ok());

        let false_result = parser.parse("false").into_result();
        assert!(false_result.is_ok());
    }

    #[test]
    fn test_datetime_literal_parser() {
        let parser = datetime_literal_parser();
        let result = parser.parse("@2021-01-01").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Literal(lit)) = result {
            match lit.value {
                LiteralValue::Date(_) => {
                    // Success - we got a date literal
                }
                LiteralValue::DateTime(_) => {
                    // Success - we got a datetime literal
                }
                _ => panic!("Expected datetime literal"),
            }
        }
    }

    #[test]
    fn test_identifier_parser() {
        let parser = identifier_parser();
        let result = parser.parse("Patient").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Identifier(id)) = result {
            assert_eq!(id.name, "Patient");
        }
    }

    #[test]
    fn test_backtick_identifier_parser() {
        let parser = backtick_identifier_parser();
        let result = parser.parse("`given`").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Identifier(id)) = result {
            assert_eq!(id.name, "given");
        }
    }

    #[test]
    fn test_backtick_identifier_with_special_chars() {
        let parser = backtick_identifier_parser();
        let result = parser.parse("`PID-1`").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Identifier(id)) = result {
            assert_eq!(id.name, "PID-1");
        }
    }

    #[test]
    fn test_identifier_parser_choice() {
        let parser = identifier_parser();

        // Test regular identifier
        let result1 = parser.parse("Patient").into_result();
        assert!(result1.is_ok());
        if let Ok(ExpressionNode::Identifier(id)) = result1 {
            assert_eq!(id.name, "Patient");
        }

        // Test backtick identifier
        let result2 = parser.parse("`given`").into_result();
        assert!(result2.is_ok());
        if let Ok(ExpressionNode::Identifier(id)) = result2 {
            assert_eq!(id.name, "given");
        }
    }

    #[test]
    fn test_variable_parser() {
        let parser = variable_parser();
        let result = parser.parse("$this").into_result();

        assert!(result.is_ok());
        if let Ok(ExpressionNode::Variable(var)) = result {
            assert_eq!(var.name, "this");
        }
    }

    #[test]
    fn test_equals_parser_variations() {
        let parser = equals_parser();

        assert_eq!(parser.parse("=").into_result(), Ok("="));
        assert_eq!(parser.parse("==").into_result(), Ok("="));
    }

    #[test]
    fn test_not_equals_parser_variations() {
        let parser = not_equals_parser();

        assert_eq!(parser.parse("!=").into_result(), Ok("!="));
        assert_eq!(parser.parse("<>").into_result(), Ok("!="));
    }

    #[test]
    fn test_keyword_parser() {
        let parser = keyword_parser();

        assert_eq!(parser.parse("and").into_result(), Ok("and"));
        assert_eq!(parser.parse("or").into_result(), Ok("or"));
        assert_eq!(parser.parse("not").into_result(), Ok("not"));
        assert_eq!(parser.parse("in").into_result(), Ok("in"));
        assert_eq!(parser.parse("contains").into_result(), Ok("contains"));
        assert_eq!(parser.parse("div").into_result(), Ok("div"));
        assert_eq!(parser.parse("mod").into_result(), Ok("mod"));
    }

    #[test]
    fn test_comment_parser() {
        let parser = comment_parser();
        let result = parser.parse("// this is a comment").into_result();

        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "this is a comment");
    }
}
