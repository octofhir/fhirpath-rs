//! Validate the whole document once with serde_json, then build the shared tree
//! from the validated text. Re-parsing each container as nested RawValues would
//! scan every byte once per ancestor and allocate intermediate container trees.

use super::{FhirNode, ObjectKeys};
use indexmap::IndexMap;
use serde::de::Error as _;
use serde_json::{Error, Result, value::RawValue};
use std::borrow::Cow;
use std::sync::Arc;

pub(super) fn parse(input: &str) -> Result<FhirNode> {
    // RawValue validates grammar without requiring numbers to fit in f64.
    let raw: &RawValue = serde_json::from_str(input)?;
    let mut reader = Reader {
        remaining: raw.get(),
        keys: ObjectKeys::default(),
    };
    let node = reader.read(0)?;
    if !reader.remaining.trim_ascii_start().is_empty() {
        return Err(Error::custom("Trailing JSON input"));
    }
    Ok(node)
}

struct Reader<'a> {
    remaining: &'a str,
    keys: ObjectKeys<'a>,
}

impl<'a> Reader<'a> {
    fn consume(&mut self, token: &str) -> bool {
        self.remaining = self.remaining.trim_ascii_start();
        if let Some(rest) = self.remaining.strip_prefix(token) {
            self.remaining = rest;
            true
        } else {
            false
        }
    }

    fn read(&mut self, depth: usize) -> Result<FhirNode> {
        if depth > 128 {
            return Err(Error::custom("JSON nesting exceeds 128"));
        }
        self.remaining = self.remaining.trim_ascii_start();
        match self.remaining.as_bytes().first() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => Ok(FhirNode::Str(self.string(false)?)),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ if self.consume("true") => Ok(FhirNode::Bool(true)),
            _ if self.consume("false") => Ok(FhirNode::Bool(false)),
            _ if self.consume("null") => Ok(FhirNode::Null),
            _ => Err(Error::custom("Expected JSON value")),
        }
    }

    fn object(&mut self, depth: usize) -> Result<FhirNode> {
        self.remaining = &self.remaining[1..];
        // As with serde_json maps, the last occurrence of a key wins.
        let mut fields = IndexMap::new();
        while !self.consume("}") {
            if !fields.is_empty() && !self.consume(",") {
                return Err(Error::custom("Expected comma in JSON object"));
            }
            let key = self.string(true)?;
            if !self.consume(":") {
                return Err(Error::custom("Expected colon after JSON key"));
            }
            fields.insert(key, self.read(depth + 1)?);
        }
        Ok(FhirNode::Object(fields.into_iter().collect()))
    }

    fn array(&mut self, depth: usize) -> Result<FhirNode> {
        self.remaining = &self.remaining[1..];
        let mut items = Vec::new();
        while !self.consume("]") {
            if !items.is_empty() && !self.consume(",") {
                return Err(Error::custom("Expected comma in JSON array"));
            }
            if self.keys.0.is_none() && matches!(items.last(), Some(FhirNode::Object(_))) {
                self.keys.0 = Some(Default::default());
            }
            items.push(self.read(depth + 1)?);
        }
        Ok(FhirNode::Array(items.into()))
    }

    // Delegate all escaping, surrogate handling and control character checks
    // to serde_json. Unescaped strings borrow the original text.
    fn string(&mut self, key: bool) -> Result<Arc<str>> {
        #[derive(serde::Deserialize)]
        struct Text<'s>(#[serde(borrow)] Cow<'s, str>);

        let mut stream = serde_json::Deserializer::from_str(self.remaining).into_iter::<Text<'a>>();
        let Text(text) = stream
            .next()
            .ok_or_else(|| Error::custom("Expected JSON string"))??;
        self.remaining = &self.remaining[stream.byte_offset()..];
        Ok(match text {
            Cow::Borrowed(s) if key => self.keys.intern(s),
            _ => Arc::from(text.as_ref()),
        })
    }

    fn number(&mut self) -> Result<FhirNode> {
        let end = self
            .remaining
            .bytes()
            .take_while(|b| matches!(b, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'))
            .count();
        let (token, rest) = self.remaining.split_at(end);
        self.remaining = rest;
        if !token.contains(['.', 'e', 'E']) {
            if let Ok(n) = token.parse::<i64>() {
                return Ok(FhirNode::Number(n.into()));
            }
            if let Ok(n) = token.parse::<u64>() {
                return Ok(FhirNode::Number(n.into()));
            }
        }
        let decimal = crate::core::value::utils::decimal_from_text(token)
            .ok_or_else(|| Error::custom("JSON decimal exceeds supported precision"))?;
        Ok(FhirNode::Decimal(decimal, Arc::from(token)))
    }
}
