//! A bounded JSON parser which cannot erase duplicate names or numeric spelling.

use super::report::Issue;
use serde_json::{Map, Value};

pub struct Parsed {
    pub value: Value,
}

pub fn parse(bytes: &[u8]) -> Result<Parsed, Issue> {
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(Issue::error("JSON-010", "", "Manifest exceeds 16 MiB."));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Issue::error("JSON-001", "", "Manifest must be UTF-8."))?;
    if text.starts_with('\u{feff}') {
        return Err(Issue::error(
            "JSON-002",
            "",
            "A UTF-8 byte order mark is forbidden.",
        ));
    }
    let mut parser = Parser {
        bytes,
        pos: 0,
        count: 0,
    };
    let value = parser.value("", 0)?;
    parser.space();
    if parser.pos != bytes.len() {
        return Err(parser.error("JSON-003", "", "Trailing data."));
    }
    Ok(Parsed { value })
}

pub fn child(parent: &str, key: &str) -> String {
    format!("{parent}/{}", key.replace('~', "~0").replace('/', "~1"))
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    count: usize,
}

impl Parser<'_> {
    fn error(&self, code: &str, pointer: &str, message: &str) -> Issue {
        Issue::error(code, pointer, format!("{message} At byte {}.", self.pos))
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }
    fn take(&mut self, byte: u8) -> bool {
        self.space();
        if self.peek() == Some(byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn value(&mut self, pointer: &str, depth: usize) -> Result<Value, Issue> {
        self.space();
        self.count += 1;
        if self.count > 1_000_000 {
            return Err(self.error("JSON-009", pointer, "Too many JSON values."));
        }
        match self.peek() {
            Some(b'{' | b'[') if depth == 32 => {
                Err(self.error("JSON-006", pointer, "Nesting exceeds 32 containers."))
            }
            Some(b'{') => {
                self.pos += 1;
                let mut object = Map::new();
                if self.take(b'}') {
                    return Ok(Value::Object(object));
                }
                loop {
                    self.space();
                    let key = self.string(pointer)?;
                    let at = child(pointer, &key);
                    if object.contains_key(&key) {
                        return Err(self.error("JSON-004", &at, "Duplicate object member."));
                    }
                    if !self.take(b':') {
                        return Err(self.error("JSON-003", &at, "Expected colon."));
                    }
                    object.insert(key, self.value(&at, depth + 1)?);
                    if self.take(b'}') {
                        break;
                    }
                    if !self.take(b',') {
                        return Err(self.error(
                            "JSON-003",
                            pointer,
                            "Expected comma or object end.",
                        ));
                    }
                }
                Ok(Value::Object(object))
            }
            Some(b'[') => {
                self.pos += 1;
                let mut array = Vec::new();
                if self.take(b']') {
                    return Ok(Value::Array(array));
                }
                loop {
                    if array.len() == 100_000 {
                        return Err(self.error(
                            "JSON-011",
                            pointer,
                            "Array exceeds 100,000 items.",
                        ));
                    }
                    array.push(self.value(&child(pointer, &array.len().to_string()), depth + 1)?);
                    if self.take(b']') {
                        break;
                    }
                    if !self.take(b',') {
                        return Err(self.error(
                            "JSON-003",
                            pointer,
                            "Expected comma or array end.",
                        ));
                    }
                }
                Ok(Value::Array(array))
            }
            Some(b'"') => self.string(pointer).map(Value::String),
            Some(b'-' | b'0'..=b'9') => self.number(pointer),
            Some(b't') => self.literal(b"true", Value::Bool(true), pointer),
            Some(b'f') => self.literal(b"false", Value::Bool(false), pointer),
            Some(b'n') => self.literal(b"null", Value::Null, pointer),
            _ => Err(self.error("JSON-003", pointer, "Expected a JSON value.")),
        }
    }
    fn literal(&mut self, token: &[u8], value: Value, pointer: &str) -> Result<Value, Issue> {
        if self.bytes.get(self.pos..self.pos + token.len()) != Some(token) {
            return Err(self.error("JSON-003", pointer, "Invalid literal."));
        }
        self.pos += token.len();
        Ok(value)
    }
    fn string(&mut self, pointer: &str) -> Result<String, Issue> {
        let start = self.pos;
        if self.peek() != Some(b'"') {
            return Err(self.error("JSON-003", pointer, "Expected string."));
        }
        self.pos += 1;
        loop {
            match self.peek() {
                Some(b'"') => {
                    self.pos += 1;
                    break;
                }
                Some(b'\\') => {
                    self.pos += 1;
                    match self.peek() {
                        Some(b'u') => {
                            self.pos += 1;
                            let unit = self.hex4(pointer)?;
                            if (0xd800..=0xdbff).contains(&unit) {
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return Err(self.error(
                                        "JSON-005",
                                        pointer,
                                        "Unpaired high surrogate.",
                                    ));
                                }
                                self.pos += 2;
                                let low = self.hex4(pointer)?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err(self.error(
                                        "JSON-005",
                                        pointer,
                                        "Invalid surrogate pair.",
                                    ));
                                }
                            } else if (0xdc00..=0xdfff).contains(&unit) {
                                return Err(self.error(
                                    "JSON-005",
                                    pointer,
                                    "Unpaired low surrogate.",
                                ));
                            }
                        }
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                            self.pos += 1
                        }
                        _ => return Err(self.error("JSON-003", pointer, "Invalid string escape.")),
                    }
                }
                None | Some(0..=31) => {
                    return Err(self.error(
                        "JSON-003",
                        pointer,
                        "Unterminated string or unescaped control.",
                    ));
                }
                Some(_) => self.pos += 1,
            }
        }
        let value: String = serde_json::from_slice(&self.bytes[start..self.pos])
            .map_err(|_| self.error("JSON-003", pointer, "Invalid string."))?;
        if value.len() > 65_536 {
            return Err(self.error("JSON-008", pointer, "String exceeds 65,536 UTF-8 bytes."));
        }
        Ok(value)
    }
    fn hex4(&mut self, pointer: &str) -> Result<u16, Issue> {
        let mut result = 0;
        for _ in 0..4 {
            let digit = self
                .peek()
                .and_then(|b| char::from(b).to_digit(16))
                .ok_or_else(|| {
                    self.error("JSON-003", pointer, "Expected four hexadecimal digits.")
                })?;
            self.pos += 1;
            result = result * 16 + digit as u16;
        }
        Ok(result)
    }
    fn number(&mut self, pointer: &str) -> Result<Value, Issue> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.error("JSON-003", pointer, "Invalid number.")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            self.digits(pointer)?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            self.digits(pointer)?;
        }
        let token = std::str::from_utf8(&self.bytes[start..self.pos]).expect("ASCII number");
        let number = super::number::admit(token, pointer)?;
        Ok(Value::Number(number))
    }
    fn digits(&mut self, pointer: &str) -> Result<(), Issue> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if start == self.pos {
            return Err(self.error("JSON-003", pointer, "Expected decimal digits."));
        }
        Ok(())
    }
}
