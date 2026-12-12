//! htmlChecks function implementation
//!
//! The htmlChecks function validates XHTML content according to FHIR narrative rules.
//! Returns true if the XHTML passes all validation checks.
//! Syntax: xhtml.htmlChecks()

use std::sync::Arc;

use crate::core::{Collection, FhirPathError, FhirPathValue, Result};
use crate::evaluator::EvaluationResult;
use crate::evaluator::function_registry::{
    ArgumentEvaluationStrategy, EmptyPropagation, FunctionCategory, FunctionMetadata,
    FunctionSignature, NullPropagationStrategy, PureFunctionEvaluator,
};

/// Allowed HTML tags per FHIR narrative rules
const ALLOWED_TAGS: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "b",
    "big",
    "blockquote",
    "br",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "img",
    "kbd",
    "li",
    "ol",
    "p",
    "pre",
    "q",
    "samp",
    "small",
    "span",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "tt",
    "ul",
    "var",
];

/// Allowed attributes per FHIR narrative rules
const ALLOWED_ATTRS: &[&str] = &[
    "abbr",
    "align",
    "alt",
    "axis",
    "bgcolor",
    "border",
    "cellpadding",
    "cellspacing",
    "char",
    "charoff",
    "class",
    "colspan",
    "dir",
    "headers",
    "height",
    "href",
    "id",
    "lang",
    "name",
    "rowspan",
    "scope",
    "src",
    "style",
    "title",
    "valign",
    "width",
    "xml:lang",
    "xmlns",
];

/// HtmlChecks function evaluator
pub struct HtmlChecksFunctionEvaluator {
    metadata: FunctionMetadata,
}

impl HtmlChecksFunctionEvaluator {
    /// Create a new htmlChecks function evaluator
    pub fn create() -> Arc<dyn PureFunctionEvaluator> {
        Arc::new(Self {
            metadata: FunctionMetadata {
                name: "htmlChecks".to_string(),
                description: "Validates XHTML content according to FHIR narrative rules"
                    .to_string(),
                signature: FunctionSignature {
                    input_type: "String".to_string(),
                    parameters: vec![],
                    return_type: "Boolean".to_string(),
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

fn is_allowed(name: &str, allowed: &[&str]) -> bool {
    allowed.binary_search(&name).is_ok()
        || (name
            .bytes()
            .any(|b| !b.is_ascii() || b.is_ascii_uppercase())
            && allowed.binary_search(&name.to_lowercase().as_str()).is_ok())
}

/// XHTML paragraphs accept inline content, including in nested spans and links.
const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "acronym", "b", "big", "br", "cite", "code", "dfn", "em", "i", "img", "kbd", "q",
    "samp", "small", "span", "strong", "sub", "sup", "tt", "var",
];

/// Read the fragment once, borrowing names from the input. The reader checks
/// matching end tags. FHIR narratives additionally require one outer div.
fn validate_xhtml(xhtml: &str, require_root_div: bool) -> bool {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(xhtml.trim());
    reader.config_mut().check_comments = true;
    let mut depth = 0usize;
    let mut in_paragraph = false;
    let mut saw_root = false;
    loop {
        let Ok(event) = reader.read_event() else {
            return false;
        };
        match &event {
            Event::Start(tag) | Event::Empty(tag) => {
                let name = tag.name().0;
                if require_root_div && depth == 0 && (saw_root || name != "div") {
                    return false;
                }
                saw_root = true;
                if !is_allowed(
                    name,
                    if in_paragraph {
                        INLINE_TAGS
                    } else {
                        ALLOWED_TAGS
                    },
                ) {
                    return false;
                }
                for attribute in tag.attributes() {
                    let Ok(attribute) = attribute else {
                        return false;
                    };
                    let key = attribute.key.0;
                    if !is_allowed(key, ALLOWED_ATTRS) {
                        return false;
                    }
                    if key == "xmlns" && attribute.value.as_ref() != "http://www.w3.org/1999/xhtml"
                    {
                        return false;
                    }
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                    in_paragraph |= name.eq_ignore_ascii_case("p");
                }
            }
            Event::End(tag) => {
                let Some(next) = depth.checked_sub(1) else {
                    return false;
                };
                depth = next;
                if tag.name().as_ref().eq_ignore_ascii_case("p") {
                    in_paragraph = false;
                }
            }
            Event::Comment(_) => (),
            Event::Text(text) if require_root_div && depth == 0 => {
                if !text.trim_ascii().is_empty() {
                    return false;
                }
            }
            Event::CData(_) | Event::GeneralRef(_) if require_root_div && depth == 0 => {
                return false;
            }
            Event::DocType(_) | Event::Decl(_) | Event::PI(_) => return false,
            Event::Eof => return depth == 0 && (!require_root_div || saw_root),
            _ => (),
        }
    }
}

#[async_trait::async_trait]
impl PureFunctionEvaluator for HtmlChecksFunctionEvaluator {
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
                "htmlChecks function takes no arguments".to_string(),
            ));
        }

        if input.is_empty() {
            return Ok(EvaluationResult {
                value: crate::core::Collection::empty(),
            });
        }

        for item in &input {
            let (xhtml, is_narrative) = match item {
                FhirPathValue::String(s, type_info, _) => (
                    s.as_str(),
                    type_info.name.as_deref() == Some("xhtml") || type_info.type_name == "xhtml",
                ),
                // When constraints are evaluated on primitive elements (like xhtml div),
                // the value may be wrapped as Resource(JsonValue::String(...))
                FhirPathValue::Resource(json, _, _) => {
                    if let Some(s) = json.as_str() {
                        (s, true)
                    } else {
                        return Ok(EvaluationResult {
                            value: crate::core::Collection::single(FhirPathValue::boolean(false)),
                        });
                    }
                }
                // Not a string: there is no HTML to check.
                _ => {
                    return Ok(EvaluationResult {
                        value: crate::core::Collection::empty(),
                    });
                }
            };

            if !validate_xhtml(xhtml, is_narrative) {
                return Ok(EvaluationResult {
                    value: crate::core::Collection::single(FhirPathValue::boolean(false)),
                });
            }
        }

        Ok(EvaluationResult {
            value: crate::core::Collection::single(FhirPathValue::boolean(true)),
        })
    }

    fn metadata(&self) -> &FunctionMetadata {
        &self.metadata
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_preserves_allowed_names_and_skips_text() {
        assert!(INLINE_TAGS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(INLINE_TAGS.iter().all(|tag| ALLOWED_TAGS.contains(tag)));
        assert!(ALLOWED_TAGS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(ALLOWED_ATTRS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(validate_xhtml(
            "<div>текст<!-- ok --><P CLASS='body'>value</P></div>",
            true
        ));
        assert!(!validate_xhtml("<div><script></script></div>", true));
        assert!(!validate_xhtml(
            "<div><p unexpected='x'>value</p></div>",
            true
        ));
        assert!(!validate_xhtml("<div>text<!-- unclosed", true));
    }

    #[test]
    fn paragraphs_allow_only_inline_descendants() {
        for fragment in [
            "<p>text <b>bold</b> <a href='urn:link'>link</a> <br/></p>",
            "<p title='x > y'>a &amp; b</p><table><tr><td>ok</td></tr></table>",
            "<p/><p><span><!-- <div/> --><i>ok</i></span></p>",
        ] {
            assert!(validate_xhtml(fragment, false), "{fragment}");
        }
        for fragment in [
            "<p>outer<p>nested</p></p>",
            "<p><span><table/></span></p>",
            "<p><DIV/></p>",
            "<p><a href='urn:link'><ul/></a></p>",
            "<p><span></p></span>",
            "<p title='broken>",
            "<p title=oops>broken</p>",
            "<p>unclosed",
        ] {
            assert!(!validate_xhtml(fragment, false), "{fragment}");
        }
    }

    #[test]
    fn narratives_have_one_div_root_but_plain_strings_can_be_fragments() {
        for fragment in ["<b>first</b> <i>second</i>", "<div/><div/>", "<div/>extra"] {
            assert!(validate_xhtml(fragment, false));
            assert!(!validate_xhtml(fragment, true));
        }
        assert!(!validate_xhtml("<div xmlns='urn:unrelated'/>", true));
        assert!(validate_xhtml(
            "<div xmlns='http://www.w3.org/1999/xhtml'><p>ok</p></div>",
            true
        ));
    }
}
