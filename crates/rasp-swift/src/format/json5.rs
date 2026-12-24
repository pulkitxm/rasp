use rustc_hash::FxHashMap;

const MAXIMUM_DEPTH: usize = 512;

pub type JsonResult<T> = Result<T, String>;

pub type JsonObject<'a> = FxHashMap<String, JsonValue<'a>>;

#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue<'a> {
    Null,
    Bool(bool),
    Number(&'a str),
    String(&'a str),
    Array(Vec<Self>),
    Object(Vec<(JsonKey<'a>, Self)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonKey<'a> {
    Quoted(&'a str),
    Bare(&'a str),
}

pub fn parse_json5(text: &str) -> JsonResult<JsonValue<'_>> {
    let mut scanner = Json5Scanner {
        text,
        position: 0,
        depth: 0,
    };
    let value = scanner.scan_value()?;
    match scanner.consume_whitespace()? {
        None => Ok(value),
        Some(_) => scanner.unexpected("after the top-level value"),
    }
}

impl<'a> JsonValue<'a> {
    pub fn as_bool(&self) -> JsonResult<bool> {
        match self {
            Self::Bool(value) => Ok(*value),
            _ => self.mismatch("true or false"),
        }
    }

    pub fn as_integer(&self) -> JsonResult<i64> {
        match self {
            Self::Number(text) => integer_value(text)
                .ok_or_else(|| format!("the number {text} is not an integer that can be used")),
            _ => self.mismatch("a number"),
        }
    }

    pub fn as_string(&self) -> JsonResult<String> {
        match self {
            Self::String(raw) => string_value(raw),
            _ => self.mismatch("a string"),
        }
    }

    pub fn as_array(&self) -> JsonResult<&[Self]> {
        match self {
            Self::Array(values) => Ok(values),
            _ => self.mismatch("an array"),
        }
    }

    pub fn as_object(&self) -> JsonResult<JsonObject<'a>> {
        let Self::Object(members) = self else {
            return self.mismatch("an object");
        };
        let mut object = JsonObject::default();
        for (key, value) in members {
            let key = match key {
                JsonKey::Bare(text) => (*text).to_owned(),
                JsonKey::Quoted(raw) => string_value(raw)?,
            };
            object.entry(key).or_insert_with(|| value.clone());
        }
        Ok(object)
    }

    fn mismatch<T>(&self, expected: &str) -> JsonResult<T> {
        let found = match self {
            Self::Null => "null",
            Self::Bool(_) => "a boolean",
            Self::Number(_) => "a number",
            Self::String(_) => "a string",
            Self::Array(_) => "an array",
            Self::Object(_) => "an object",
        };
        Err(format!("expected {expected} but found {found}"))
    }
}

struct Json5Scanner<'a> {
    text: &'a str,
    position: usize,
    depth: usize,
}

impl<'a> Json5Scanner<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.position).copied()
    }

    fn rest(&self) -> &'a str {
        self.text.get(self.position..).unwrap_or_default()
    }

    fn unexpected<T>(&self, place: &str) -> JsonResult<T> {
        let preceding = self.text.bytes().take(self.position);
        let line = preceding.filter(|byte| *byte == b'\n').count() + 1;
        match self.rest().chars().next() {
            Some(c) => Err(format!("unexpected character {c:?} {place} on line {line}")),
            None => Err("unexpected end of file".to_owned()),
        }
    }

    fn consume_whitespace(&mut self) -> JsonResult<Option<u8>> {
        while let Some(byte) = self.peek() {
            match byte {
                b' ' | b'\t'..=b'\r' => self.position += 1,
                b'/' if self.rest().starts_with("//") => {
                    self.position += self
                        .rest()
                        .find(['\n', '\r'])
                        .map_or(self.rest().len(), |end| end + 1);
                }
                b'/' if let Some(comment) = self.rest().strip_prefix("/*") => {
                    match comment.find("*/") {
                        Some(length) => self.position += length + 4,
                        None => return Err("unterminated block comment".to_owned()),
                    }
                }
                _ => return Ok(Some(byte)),
            }
        }
        Ok(None)
    }

    fn require_token(&mut self) -> JsonResult<u8> {
        self.consume_whitespace()?
            .ok_or_else(|| "unexpected end of file".to_owned())
    }

    fn scan_value(&mut self) -> JsonResult<JsonValue<'a>> {
        match self.require_token()? {
            quote @ (b'"' | b'\'') => self.scan_string(quote).map(JsonValue::String),
            b'{' => self.nested(Self::scan_object),
            b'[' => self.nested(Self::scan_array),
            b'f' => self.scan_literal("false", JsonValue::Bool(false)),
            b't' => self.scan_literal("true", JsonValue::Bool(true)),
            b'n' => self.scan_literal("null", JsonValue::Null),
            b'-' | b'+' | b'.' | b'N' | b'I' | b'0'..=b'9' => {
                let is_end = |c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '+' | '-');
                let number = self.rest().split(is_end).next().unwrap_or_default();
                self.position += number.len();
                Ok(JsonValue::Number(number))
            }
            _ => self.unexpected("around a value"),
        }
    }

    fn scan_literal(&mut self, text: &str, value: JsonValue<'a>) -> JsonResult<JsonValue<'a>> {
        if !self.rest().starts_with(text) {
            return self.unexpected("around a value");
        }
        self.position += text.len();
        Ok(value)
    }

    fn nested(
        &mut self,
        scan: impl FnOnce(&mut Self) -> JsonResult<JsonValue<'a>>,
    ) -> JsonResult<JsonValue<'a>> {
        if self.depth >= MAXIMUM_DEPTH {
            return Err("too many nested arrays or objects".to_owned());
        }
        self.position += 1;
        self.depth += 1;
        let value = scan(self)?;
        self.depth -= 1;
        Ok(value)
    }

    fn scan_array(&mut self) -> JsonResult<JsonValue<'a>> {
        let mut values = Vec::new();
        while self.require_token()? != b']' {
            values.push(self.scan_value()?);
            if !self.consume_separator(b']')? {
                break;
            }
        }
        self.position += 1;
        Ok(JsonValue::Array(values))
    }

    fn scan_object(&mut self) -> JsonResult<JsonValue<'a>> {
        let mut members = Vec::new();
        while self.require_token()? != b'}' {
            let key = self.scan_key()?;
            if self.require_token()? != b':' {
                return self.unexpected("after an object key");
            }
            self.position += 1;
            members.push((key, self.scan_value()?));
            if !self.consume_separator(b'}')? {
                break;
            }
        }
        self.position += 1;
        Ok(JsonValue::Object(members))
    }

    fn consume_separator(&mut self, close: u8) -> JsonResult<bool> {
        match self.require_token()? {
            b',' => {
                self.position += 1;
                Ok(true)
            }
            byte if byte == close => Ok(false),
            _ => self.unexpected("after a value"),
        }
    }

    fn scan_key(&mut self) -> JsonResult<JsonKey<'a>> {
        if let Some(quote @ (b'"' | b'\'')) = self.peek() {
            return self.scan_string(quote).map(JsonKey::Quoted);
        }
        let start = self.position;
        loop {
            let Some(c) = self.rest().chars().next() else {
                return self.unexpected("in an object key");
            };
            let (c, length) = if c == '\\' {
                self.scan_key_escape()?
            } else {
                (c, c.len_utf8())
            };
            let is_first = self.position == start;
            let is_key_character = c.is_alphabetic()
                || matches!(c, '$' | '_' | '\\')
                || (!is_first && (c.is_numeric() || matches!(c, '\u{200c}' | '\u{200d}')));
            if !is_key_character {
                break;
            }
            self.position += length;
        }
        match self.text.get(start..self.position) {
            Some(key) if !key.is_empty() => Ok(JsonKey::Bare(key)),
            _ => self.unexpected("at the start of an object key"),
        }
    }

    fn scan_key_escape(&self) -> JsonResult<(char, usize)> {
        let digit_count = match self.rest().as_bytes().get(1) {
            Some(b'u') => 4,
            Some(b'x') => 2,
            _ => return self.unexpected("in an object key"),
        };
        let digits = self.rest().get(2..).unwrap_or_default();
        let code = hexadecimal_digits(digits, digit_count)?;
        let c = char::from_u32(code).ok_or_else(|| invalid_escape(self.rest()))?;
        Ok((c, digit_count + 2))
    }

    fn scan_string(&mut self, quote: u8) -> JsonResult<&'a str> {
        self.position += 1;
        let start = self.position;
        while let Some(byte) = self.peek() {
            if byte == quote
                && let Some(text) = self.text.get(start..self.position)
            {
                self.position += 1;
                return Ok(text);
            }
            self.position += 1;
            if byte == b'\\' {
                self.skip_escape(quote)?;
            }
        }
        self.unexpected("in a string")
    }

    fn skip_escape(&mut self, quote: u8) -> JsonResult<()> {
        let digit_count = match self.peek() {
            Some(b'u') => 4,
            Some(b'x') => 2,
            _ => 0,
        };
        let digits = self.position + 1..self.position + 1 + digit_count;
        match self.text.as_bytes().get(digits.clone()) {
            Some(bytes) if !bytes.contains(&quote) => {
                self.position = digits.end;
                Ok(())
            }
            _ => Err(invalid_escape(self.rest())),
        }
    }
}

fn invalid_escape(text: &str) -> String {
    let shown: String = text.chars().take(6).collect();
    format!("invalid escape sequence {shown:?}")
}

fn hexadecimal_digits(text: &str, count: usize) -> JsonResult<u32> {
    let code = text
        .get(..count)
        .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .and_then(|digits| u32::from_str_radix(digits, 16).ok());
    match code {
        Some(code) if code != 0 => Ok(code),
        _ => Err(invalid_escape(text)),
    }
}

fn string_value(raw: &str) -> JsonResult<String> {
    let mut out = String::with_capacity(raw.len());
    let mut characters = raw.chars();
    while let Some(c) = characters.next() {
        match c {
            '\\' => {
                let text = characters.as_str();
                let (unescaped, length) = escape_sequence(text)?;
                out.push(unescaped);
                let rest = text.get(length..).ok_or_else(|| invalid_escape(text))?;
                characters = rest.chars();
            }
            '\0'..='\u{1f}' => {
                return Err(format!("control character {c:?} in a string"));
            }
            _ => out.push(c),
        }
    }
    Ok(out)
}

fn escape_sequence(text: &str) -> JsonResult<(char, usize)> {
    let c = match text.as_bytes().first() {
        Some(byte @ (b'"' | b'\'' | b'\\' | b'/' | b'\n' | b'\r')) => char::from(*byte),
        Some(b'b') => '\u{8}',
        Some(b'f') => '\u{c}',
        Some(b'n') => '\n',
        Some(b'r') => '\r',
        Some(b't') => '\t',
        Some(b'u') => return unicode_sequence(text.get(1..).unwrap_or_default()),
        Some(b'x') => {
            let code = hexadecimal_digits(text.get(1..).unwrap_or_default(), 2)?;
            return Ok((char::from_u32(code).unwrap_or_default(), 3));
        }
        _ => return Err(invalid_escape(text)),
    };
    Ok((c, 1))
}

fn unicode_sequence(text: &str) -> JsonResult<(char, usize)> {
    let code = hexadecimal_digits(text, 4)?;
    if let Some(c) = char::from_u32(code) {
        return Ok((c, 5));
    }
    let low_surrogate = text
        .get(4..)
        .and_then(|rest| rest.strip_prefix("\\u"))
        .and_then(|digits| hexadecimal_digits(digits, 4).ok())
        .filter(|low| (0xD800..0xDC00).contains(&code) && (0xDC00..0xE000).contains(low));
    low_surrogate
        .and_then(|low| char::from_u32(0x1_0000 + ((code - 0xD800) << 10) + (low - 0xDC00)))
        .map(|c| (c, 11))
        .ok_or_else(|| invalid_escape(text))
}

fn integer_value(text: &str) -> Option<i64> {
    let (is_negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let magnitude = match digits.as_bytes() {
        [b'0', b'x' | b'X', first, ..] if first.is_ascii_hexdigit() => {
            i64::from_str_radix(digits.get(2..)?, 16).ok()?
        }
        [b'0', b'x' | b'X' | b'0'..=b'9', ..] | [b'.'] => return None,
        [b'0'..=b'9' | b'.', ..] => digits
            .parse()
            .ok()
            .or_else(|| integral_floating_point_value(digits))?,
        _ => return None,
    };
    Some(if is_negative { -magnitude } else { magnitude })
}

fn integral_floating_point_value(digits: &str) -> Option<i64> {
    let value: f64 = digits.parse().ok()?;
    (value.fract() == 0.0)
        .then(|| format!("{value:.0}"))?
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn integer(text: &str) -> Option<i64> {
        parse_json5(text).and_then(|value| value.as_integer()).ok()
    }

    fn string(text: &str) -> Option<String> {
        parse_json5(text).and_then(|value| value.as_string()).ok()
    }

    #[test]
    fn integers_have_many_spellings() {
        for text in [
            "100", "+100", "100.0", "100.", "1e2", "1E+2", "0x64", "1000e-1",
        ] {
            assert_eq!(integer(text), Some(100), "{text}");
        }
        assert_eq!(integer("-0"), Some(0));
        for text in [
            "1.5", "01", "1e", "0x", "NaN", "Infinity", "-", ".", "1x", "0b1", ".5", "1e400",
        ] {
            assert_eq!(integer(text), None, "{text}");
        }
    }

    #[test]
    fn strings_are_unescaped() {
        assert_eq!(string(r#""a\u0041\x42\'""#).as_deref(), Some("aAB'"));
        assert_eq!(string(r"'\ud83d\ude00'").as_deref(), Some("\u{1f600}"));
        for text in [
            r#""\ud83d""#,
            r#""\q""#,
            r#""\u0000""#,
            "\"a\nb\"",
            "\"a",
            r#""\u12""#,
        ] {
            assert_eq!(string(text), None, "{text}");
        }
    }

    #[test]
    fn comments_bare_keys_and_trailing_commas_are_allowed() {
        let text = "// a\n{ a: [1, 2,], /* b */ 'c': true, \"d\\u0065\": null, $_1: 1, } // e";
        let object = parse_json5(text).and_then(|v| v.as_object()).unwrap();
        assert_eq!(object.len(), 4);
        assert_eq!(object["a"].as_array().unwrap().len(), 2);
        assert_eq!(object["de"], JsonValue::Null);
        assert_eq!(object["$_1"], JsonValue::Number("1"));
    }

    #[test]
    fn malformed_documents_are_rejected() {
        for text in [
            "", "{", "{a}", "{a:}", "{a:1", "{,}", "[,]", "[1 2]", "{1a:2}", "{} x", "nul", "/* a",
            "/", "{a:1}}",
        ] {
            assert!(parse_json5(text).is_err(), "{text}");
        }
        assert!(parse_json5(&("[".repeat(513) + &"]".repeat(513))).is_err());
        assert!(parse_json5(&("[".repeat(512) + &"]".repeat(512))).is_ok());
    }

    #[test]
    fn the_first_of_two_equal_keys_is_used() {
        let object = parse_json5("{a: 1, a: 2}").and_then(|v| v.as_object());
        assert_eq!(object.unwrap()["a"], JsonValue::Number("1"));
    }
}
