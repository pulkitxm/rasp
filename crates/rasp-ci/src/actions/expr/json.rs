use std::collections::BTreeMap;

use super::types::{ObjectTy, Ty};
use crate::actions::go::quote;

const MAX_DEPTH: usize = 200;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum JsonFault {
    Syntax { message: String, offset: usize },
    Unusable,
    TooDeep,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    depth: usize,
    overflow: bool,
}

pub(super) fn type_of(source: &str) -> Result<Ty, JsonFault> {
    let mut reader = Reader {
        bytes: source.as_bytes(),
        at: 0,
        depth: 0,
        overflow: false,
    };
    let ty = reader.value()?;
    reader.skip_space();
    if reader.peek().is_some() {
        return Err(reader.invalid("after top-level value"));
    }
    if reader.overflow {
        return Err(JsonFault::Unusable);
    }
    Ok(ty)
}

fn quoted(byte: u8) -> String {
    match byte {
        b'\'' => "'\\''".to_owned(),
        b'"' => "'\"'".to_owned(),
        _ => {
            let quoted = quote(&char::from(byte).to_string());
            format!("'{}'", quoted.trim_matches('"'))
        }
    }
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    fn invalid(&self, context: &str) -> JsonFault {
        let refuses_blanks = context != "in string literal"
            && ["in ", "after decimal point"]
                .iter()
                .any(|start| context.starts_with(start));
        let (byte, offset) = match self.peek() {
            Some(byte) => (byte, self.at + 1),
            None if refuses_blanks => (b' ', self.bytes.len()),
            None => {
                return JsonFault::Syntax {
                    message: "unexpected end of JSON input".to_owned(),
                    offset: self.bytes.len(),
                };
            }
        };
        JsonFault::Syntax {
            message: format!("invalid character {} {context}", quoted(byte)),
            offset,
        }
    }

    fn value(&mut self) -> Result<Ty, JsonFault> {
        if self.depth > MAX_DEPTH {
            return Err(JsonFault::TooDeep);
        }
        self.skip_space();
        match self.peek() {
            Some(b'{') => self.nested(Self::object),
            Some(b'[') => self.nested(Self::array),
            Some(b'"') => self.string().map(|_| Ty::String),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b't') => self.literal("true", Ty::Bool),
            Some(b'f') => self.literal("false", Ty::Bool),
            Some(b'n') => self.literal("null", Ty::Null),
            _ => Err(self.invalid("looking for beginning of value")),
        }
    }

    fn nested(
        &mut self,
        parse: impl Fn(&mut Self) -> Result<Ty, JsonFault>,
    ) -> Result<Ty, JsonFault> {
        self.at += 1;
        self.depth += 1;
        let parsed = parse(self);
        self.depth -= 1;
        parsed
    }

    fn literal(&mut self, word: &str, ty: Ty) -> Result<Ty, JsonFault> {
        for (index, expected) in word.bytes().enumerate() {
            if self.peek() != Some(expected) {
                let place = format!(
                    "in literal {word} (expecting {})",
                    quoted(word.as_bytes().get(index).copied().unwrap_or_default())
                );
                return Err(self.invalid(&place));
            }
            self.at += 1;
        }
        Ok(ty)
    }

    fn digits(&mut self) {
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.at += 1;
        }
    }

    fn number(&mut self) -> Result<Ty, JsonFault> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek() {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => self.digits(),
            _ => return Err(self.invalid("in numeric literal")),
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
                return Err(self.invalid("after decimal point in numeric literal"));
            }
            self.digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !self.peek().is_some_and(|b| b.is_ascii_digit()) {
                return Err(self.invalid("in exponent of numeric literal"));
            }
            self.digits();
        }
        self.overflow |= self
            .bytes
            .get(start..self.at)
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| digits.parse::<f64>().ok())
            .is_some_and(f64::is_infinite);
        Ok(Ty::Number)
    }

    fn string(&mut self) -> Result<String, JsonFault> {
        self.at += 1;
        let mut out = Vec::new();
        loop {
            match self.peek() {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(String::from_utf8_lossy(&out).into_owned());
                }
                Some(b'\\') => {
                    self.at += 1;
                    self.escape(&mut out)?;
                }
                Some(byte) if byte >= 0x20 => {
                    out.push(byte);
                    self.at += 1;
                }
                _ => return Err(self.invalid("in string literal")),
            }
        }
    }

    fn escape(&mut self, out: &mut Vec<u8>) -> Result<(), JsonFault> {
        let plain = match self.peek() {
            Some(byte @ (b'"' | b'\\' | b'/')) => byte,
            Some(b'b') => 8,
            Some(b'f') => 12,
            Some(b'n') => b'\n',
            Some(b'r') => b'\r',
            Some(b't') => b'\t',
            Some(b'u') => {
                self.at += 1;
                let mut code = 0;
                for _ in 0..4 {
                    let digit = self
                        .peek()
                        .and_then(|b| char::from(b).to_digit(16))
                        .ok_or_else(|| self.invalid("in \\u hexadecimal character escape"))?;
                    code = code * 16 + digit;
                    self.at += 1;
                }
                let decoded = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
                out.extend_from_slice(decoded.to_string().as_bytes());
                return Ok(());
            }
            _ => return Err(self.invalid("in string escape code")),
        };
        out.push(plain);
        self.at += 1;
        Ok(())
    }

    fn object(&mut self) -> Result<Ty, JsonFault> {
        let mut props = BTreeMap::new();
        self.skip_space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Ty::object(ObjectTy {
                props,
                mapped: None,
            }));
        }
        loop {
            self.skip_space();
            if self.peek() != Some(b'"') {
                return Err(self.invalid("looking for beginning of object key string"));
            }
            let key = self.string()?;
            self.skip_space();
            if self.peek() != Some(b':') {
                return Err(self.invalid("after object key"));
            }
            self.at += 1;
            let value = self.value()?;
            _ = props.insert(key, value);
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Ty::object(ObjectTy {
                        props,
                        mapped: None,
                    }));
                }
                _ => return Err(self.invalid("after object key:value pair")),
            }
        }
    }

    fn array(&mut self) -> Result<Ty, JsonFault> {
        self.skip_space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Ty::array(Ty::Any, false));
        }
        let mut elem: Option<Ty> = None;
        loop {
            let ty = self.value()?;
            match &mut elem {
                Some(merged) => merged.absorb(&ty),
                None => elem = Some(ty),
            }
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Ty::array(elem.unwrap_or(Ty::Any), false));
                }
                _ => return Err(self.invalid("after array element")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_and_faults() {
        let ty = type_of(r#"{"a": [1, "x"], "b": {"c": null}}"#).unwrap();
        assert_eq!(ty.to_string(), "{a: array<string>; b: {c: null}}");
        let fault = type_of("{'a': 1}").unwrap_err();
        assert_eq!(
            fault,
            JsonFault::Syntax {
                message: "invalid character '\\'' looking for beginning of object key string"
                    .to_owned(),
                offset: 2
            }
        );
        for (source, context) in [
            ("tru", "in literal true (expecting 'e')"),
            ("-", "in numeric literal"),
            ("[1.", "after decimal point in numeric literal"),
            ("1e", "in exponent of numeric literal"),
            (r#""a\"#, "in string escape code"),
            (r#""\u12"#, "in \\u hexadecimal character escape"),
        ] {
            let message = format!("invalid character ' ' {context}");
            let offset = source.len();
            assert_eq!(
                type_of(source).unwrap_err(),
                JsonFault::Syntax { message, offset }
            );
        }
        assert_eq!(
            type_of("").unwrap_err(),
            JsonFault::Syntax {
                message: "unexpected end of JSON input".to_owned(),
                offset: 0
            }
        );
    }
}
