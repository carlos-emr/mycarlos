//! The bytes level of `mycarlos-send/1` (#282): a strict JSON reader, the canonical form (RFC 8785
//! over I-JSON) and canonical base64url. Its own reader, not serde_json: the contract needs to tell
//! a float from an integer, an integer above 2^53-1 or below 0 (`bad_number`) from text that is not
//! JSON (`not_json`), keep a key given twice the way the reference does, and refuse nesting of
//! any depth without running out of stack.
//!
//! Every answer matches `tests/send_contract_reference.py` in carlos-portal (`check_payload_bytes`,
//! `b64url_decode`, `canonical`); the fixture's `compact_cases` are the proof.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

/// The largest integer every language holds exactly (I-JSON, RFC 7493).
pub(crate) const MAX_SAFE_INT: u64 = (1 << 53) - 1;
/// Objects and arrays nest at most this deep (the outermost object is depth 1).
pub(crate) const DEPTH_MAX: usize = 8;
/// Past this the reader stops (as Python's own reader does near its recursion limit): the answer
/// is `not_json` either way, since anything deeper than `DEPTH_MAX` is.
const READ_DEPTH_MAX: usize = 1000;

/// A JSON value as read. Integers keep their sign and size so `bad_number` can be told apart; a
/// float is kept only as its text (the contract has none; the fixture's cases use `1.0`). It can
/// hold the patient's own words and file names, so a release build prints only its type name.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq)]
pub(crate) enum Value {
    Null,
    Bool(bool),
    /// Any integer that fits i128; `Big` holds the rest by their decimal text.
    Int(i128),
    Big(String),
    Float(String),
    Str(String),
    Arr(Vec<Value>),
    /// Keys in first-seen order. A key given twice keeps its first place and its last value, as
    /// Python's dict does, so the same input gives the same refusal.
    Obj(Vec<(String, Value)>),
}
redact_debug!(Value);

impl Value {
    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// An integer in 0..2^53-1: never a bool, never a float such as 1.0 (the reference's
    /// `is_int`).
    pub(crate) fn as_int(&self) -> Option<u64> {
        match self {
            Value::Int(n) if (0..=MAX_SAFE_INT as i128).contains(n) => Some(*n as u64),
            _ => None,
        }
    }

    pub(crate) fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    pub(crate) fn keys(&self) -> Option<Vec<&str>> {
        match self {
            Value::Obj(fields) => Some(fields.iter().map(|(k, _)| k.as_str()).collect()),
            _ => None,
        }
    }

    /// Builds an object from its fields (tests and builders): later keys replace earlier ones.
    pub(crate) fn object(fields: impl IntoIterator<Item = (impl Into<String>, Value)>) -> Self {
        let mut result = Value::Obj(Vec::new());
        for (key, value) in fields {
            result.set(key.into(), value);
        }
        result
    }

    pub(crate) fn set(&mut self, key: String, value: Value) {
        if let Value::Obj(fields) = self {
            match fields.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => fields.push((key, value)),
            }
        }
    }

    pub(crate) fn remove(&mut self, key: &str) {
        if let Value::Obj(fields) = self {
            fields.retain(|(k, _)| k != key);
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::Str(text.to_owned())
    }
}

impl From<u64> for Value {
    fn from(n: u64) -> Self {
        Value::Int(n.into())
    }
}

/// Why bytes are not an object of this contract, at the bytes level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BytesProblem {
    NotBase64url,
    NotJson,
    BadNumber,
    NotCanonical,
}

impl BytesProblem {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            BytesProblem::NotBase64url => "not_base64url",
            BytesProblem::NotJson => "not_json",
            BytesProblem::BadNumber => "bad_number",
            BytesProblem::NotCanonical => "not_canonical",
        }
    }
}

pub(crate) fn b64u(raw: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(raw)
}

/// Unpadded AND canonical base64url: re-encoding the bytes gives the same text, so the unused low
/// bits of the last character are zero and an object has exactly one text (check order, step 1).
pub(crate) fn b64url_decode(text: &str) -> Option<Vec<u8>> {
    if text.is_empty()
        || !text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || text.len() % 4 == 1
    {
        return None;
    }
    let raw = URL_SAFE_NO_PAD.decode(text).ok()?;
    (b64u(&raw) == text).then_some(raw)
}

/// Steps 3 and 4 of the check order, on bytes whose signature has already verified: I-JSON, and
/// the bytes are already their own canonical form.
pub(crate) fn check_payload_bytes(raw: &[u8]) -> Result<Value, BytesProblem> {
    let text = std::str::from_utf8(raw).map_err(|_| BytesProblem::NotJson)?;
    let value = parse(text).ok_or(BytesProblem::NotJson)?;
    if let Some(problem) = i_json_problem(&value, 1) {
        return Err(problem);
    }
    if canonical(&value) != raw {
        return Err(BytesProblem::NotCanonical);
    }
    Ok(value)
}

/// Step 1 then steps 3 and 4 for the payload half of a compact form (the fixture's cases; a
/// verifier checks the signature in between).
pub(crate) fn check_compact_payload(payload_b64: &str) -> Result<Value, BytesProblem> {
    let raw = b64url_decode(payload_b64).ok_or(BytesProblem::NotBase64url)?;
    check_payload_bytes(&raw)
}

/// The I-JSON rules on a value read: no float, integers in 0..2^53-1, no lone surrogate (Rust
/// strings cannot hold one: the reader refuses it), nesting at most `DEPTH_MAX`. The first
/// problem in reading order, as the reference walks it.
fn i_json_problem(value: &Value, depth: usize) -> Option<BytesProblem> {
    match value {
        Value::Obj(_) | Value::Arr(_) if depth > DEPTH_MAX => Some(BytesProblem::NotJson),
        Value::Obj(fields) => fields
            .iter()
            .find_map(|(_, item)| i_json_problem(item, depth + 1)),
        Value::Arr(items) => items
            .iter()
            .find_map(|item| i_json_problem(item, depth + 1)),
        Value::Null | Value::Bool(_) | Value::Str(_) => None,
        Value::Int(n) if (0..=MAX_SAFE_INT as i128).contains(n) => None,
        Value::Int(_) | Value::Big(_) => Some(BytesProblem::BadNumber),
        Value::Float(_) => Some(BytesProblem::NotJson),
    }
}

/// RFC 8785 for the contract's values: keys sorted by UTF-16 code unit, no spaces, UTF-8, only
/// `"`, `\` and the controls below U+0020 escaped (short forms where JSON has them, else `\u00xx`
/// lower case).
pub(crate) fn canonical(value: &Value) -> Vec<u8> {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out.into_bytes()
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(n) => out.push_str(&n.to_string()),
        Value::Big(text) | Value::Float(text) => out.push_str(text),
        Value::Str(text) => write_string(text, out),
        Value::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Obj(fields) => {
            let mut sorted: Vec<&(String, Value)> = fields.iter().collect();
            sorted.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            out.push('{');
            for (i, (key, item)) in sorted.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_canonical(item, out);
            }
            out.push('}');
        }
    }
}

fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Reads one JSON text (RFC 8259, with the white space around it that any reader allows), or
/// None. Strict: no trailing data, no control characters in strings, no lone surrogate escapes,
/// no NaN or Infinity, depth bounded.
pub(crate) fn parse(text: &str) -> Option<Value> {
    let mut reader = Reader {
        bytes: text.as_bytes(),
        at: 0,
    };
    reader.space();
    let value = reader.value(1)?;
    reader.space();
    (reader.at == reader.bytes.len()).then_some(value)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, literal: &[u8]) -> Option<()> {
        self.bytes[self.at..].starts_with(literal).then(|| {
            self.at += literal.len();
        })
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        match self.peek()? {
            b'{' | b'[' if depth > READ_DEPTH_MAX => None,
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'"' => self.string().map(Value::Str),
            b't' => self.eat(b"true").map(|()| Value::Bool(true)),
            b'f' => self.eat(b"false").map(|()| Value::Bool(false)),
            b'n' => self.eat(b"null").map(|()| Value::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn object(&mut self, depth: usize) -> Option<Value> {
        self.at += 1;
        let mut result = Value::Obj(Vec::new());
        self.space();
        if self.peek()? == b'}' {
            self.at += 1;
            return Some(result);
        }
        loop {
            self.space();
            if self.peek()? != b'"' {
                return None;
            }
            let key = self.string()?;
            self.space();
            self.eat(b":")?;
            self.space();
            let item = self.value(depth + 1)?;
            result.set(key, item);
            self.space();
            match self.peek()? {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Some(result);
                }
                _ => return None,
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<Value> {
        self.at += 1;
        let mut items = Vec::new();
        self.space();
        if self.peek()? == b']' {
            self.at += 1;
            return Some(Value::Arr(items));
        }
        loop {
            self.space();
            items.push(self.value(depth + 1)?);
            self.space();
            match self.peek()? {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Some(Value::Arr(items));
                }
                _ => return None,
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let digits = self.bytes.get(self.at..self.at + 4)?;
        let text = std::str::from_utf8(digits).ok()?;
        if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        self.at += 4;
        u32::from_str_radix(text, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        self.at += 1;
        let mut out = String::new();
        loop {
            let start = self.at;
            while let Some(b) = self.peek() {
                if b == b'"' || b == b'\\' || b < 0x20 {
                    break;
                }
                self.at += 1;
            }
            // The input is a &str, and these bounds sit on ASCII bytes, so the slice is UTF-8.
            out.push_str(std::str::from_utf8(&self.bytes[start..self.at]).ok()?);
            match self.peek()? {
                b'"' => {
                    self.at += 1;
                    return Some(out);
                }
                b'\\' => {
                    self.at += 1;
                    let escape = self.peek()?;
                    self.at += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let first = self.hex4()?;
                            let code = match first {
                                0xD800..=0xDBFF => {
                                    // Only a high surrogate followed by a low one is a character.
                                    self.eat(b"\\u")?;
                                    let second = self.hex4()?;
                                    if !(0xDC00..=0xDFFF).contains(&second) {
                                        return None;
                                    }
                                    0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                                }
                                0xDC00..=0xDFFF => return None,
                                other => other,
                            };
                            out.push(char::from_u32(code)?);
                        }
                        _ => return None,
                    }
                }
                _ => return None, // a control character
            }
        }
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek()? {
            b'0' => self.at += 1,
            b'1'..=b'9' => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.at += 1;
                }
            }
            _ => return None,
        }
        let mut float = false;
        if self.peek() == Some(b'.') {
            float = true;
            self.at += 1;
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
            if self.at == digits {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            float = true;
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
            if self.at == digits {
                return None;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).ok()?;
        if float {
            return Some(Value::Float(text.to_owned()));
        }
        Some(match text.parse::<i128>() {
            Ok(n) => Value::Int(n),
            Err(_) => Value::Big(text.to_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_sort_by_utf16_code_unit_not_by_code_point() {
        // U+10000 is D800 DC00 in UTF-16, so it sorts BEFORE U+E000 (RFC 8785 section 3.2.3).
        let value = Value::object([("\u{e000}", Value::Null), ("\u{10000}", Value::Null)]);
        assert_eq!(
            String::from_utf8(canonical(&value)).unwrap(),
            "{\"\u{10000}\":null,\"\u{e000}\":null}"
        );
    }

    #[test]
    fn escapes_only_quote_backslash_and_controls() {
        let value = Value::Str("<&'>\"\\\n\u{1}\u{7f}é".into());
        assert_eq!(
            String::from_utf8(canonical(&value)).unwrap(),
            "\"<&'>\\\"\\\\\\n\\u0001\u{7f}é\""
        );
    }

    #[test]
    fn a_key_given_twice_keeps_its_first_place_and_last_value() {
        let value = parse(r#"{"a":1,"b":2,"a":-1}"#).unwrap();
        assert_eq!(value.keys().unwrap(), ["a", "b"]);
        assert_eq!(
            check_payload_bytes(br#"{"a":-1,"a":1}"#),
            Err(BytesProblem::NotCanonical)
        );
        assert_eq!(
            check_payload_bytes(br#"{"a":1,"a":-1}"#),
            Err(BytesProblem::BadNumber)
        );
    }

    #[test]
    fn deep_nesting_is_not_json_without_overflowing_the_stack() {
        let deep = "[".repeat(100_000) + &"]".repeat(100_000);
        assert_eq!(
            check_payload_bytes(deep.as_bytes()),
            Err(BytesProblem::NotJson)
        );
    }

    #[test]
    fn strings_refuse_lone_surrogates_and_raw_controls() {
        for text in [r#""\ud800""#, r#""\udc00x""#, r#""\ud800A""#, "\"a\u{1}\""] {
            assert_eq!(parse(text), None, "{text}");
        }
        assert_eq!(parse(r#""😀""#), Some(Value::Str("😀".into())));
    }

    #[test]
    fn base64url_is_unpadded_and_canonical() {
        assert_eq!(b64url_decode("AQ"), Some(vec![1]));
        for text in ["AQ==", "AR", "A", "", "A+", "AQ\n"] {
            assert_eq!(b64url_decode(text), None, "{text:?}");
        }
    }
}
