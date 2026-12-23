use std::fmt;
use std::sync::LazyLock;

use encoding_rs::Encoding;
use regex::bytes::Regex;

static MAGIC_COMMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?-u)[ \t\r\n\x0b\x0c#](?:en)?coding[ \t\r\n\x0b\x0c]*[:=][ \t\r\n\x0b\x0c]*(?:(utf8-mac)|([A-Za-z0-9_-]+?)(?:-unix|-dos|-mac)|([A-Za-z0-9_-]+))",
    )
    .ok()
});

const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

const UTF_8: &[&str] = &["utf-8", "cp65001", "locale", "external", "filesystem"];
const BINARY: &[&str] = &["ascii-8bit", "binary"];
const US_ASCII: &[&str] = &["us-ascii", "ascii", "646"];
const LATIN_1: &[&str] = &["iso-8859-1", "iso8859-1"];

const CONVERTED: &[(&str, &str)] = &[
    ("euc-jp", "euc-jp"),
    ("eucjp", "euc-jp"),
    ("eucjp-ms", "euc-jp"),
    ("euc-jp-ms", "euc-jp"),
    ("cp51932", "euc-jp"),
    ("windows-31j", "shift_jis"),
    ("cp932", "shift_jis"),
    ("cswindows31j", "shift_jis"),
    ("sjis", "shift_jis"),
    ("pck", "shift_jis"),
    ("shift_jis", "shift_jis"),
    ("big5", "big5"),
    ("cp950", "big5"),
    ("big5-hkscs", "big5"),
    ("cp949", "euc-kr"),
    ("euc-kr", "euc-kr"),
    ("euckr", "euc-kr"),
    ("gb18030", "gb18030"),
    ("gbk", "gbk"),
    ("cp936", "gbk"),
    ("gb2312", "gbk"),
    ("euc-cn", "gbk"),
    ("euccn", "gbk"),
    ("koi8-r", "koi8-r"),
    ("cp878", "koi8-r"),
    ("koi8-u", "koi8-u"),
    ("ibm866", "ibm866"),
    ("cp866", "ibm866"),
    ("windows-874", "windows-874"),
    ("cp874", "windows-874"),
    ("windows-1250", "windows-1250"),
    ("cp1250", "windows-1250"),
    ("windows-1251", "windows-1251"),
    ("cp1251", "windows-1251"),
    ("windows-1252", "windows-1252"),
    ("cp1252", "windows-1252"),
    ("windows-1253", "windows-1253"),
    ("cp1253", "windows-1253"),
    ("windows-1254", "windows-1254"),
    ("cp1254", "windows-1254"),
    ("windows-1255", "windows-1255"),
    ("cp1255", "windows-1255"),
    ("windows-1256", "windows-1256"),
    ("cp1256", "windows-1256"),
    ("windows-1257", "windows-1257"),
    ("cp1257", "windows-1257"),
    ("macroman", "macintosh"),
    ("maccyrillic", "x-mac-cyrillic"),
    ("macukraine", "x-mac-cyrillic"),
];

const ISO_8859: &[(&str, &str)] = &[
    ("2", "iso-8859-2"),
    ("3", "iso-8859-3"),
    ("4", "iso-8859-4"),
    ("5", "iso-8859-5"),
    ("6", "iso-8859-6"),
    ("7", "iso-8859-7"),
    ("8", "iso-8859-8"),
    ("9", "windows-1254"),
    ("10", "iso-8859-10"),
    ("11", "windows-874"),
    ("13", "iso-8859-13"),
    ("14", "iso-8859-14"),
    ("15", "iso-8859-15"),
    ("16", "iso-8859-16"),
];

const ASCII_COMPATIBLE: &[&str] = &[
    "utf8-mac",
    "utf-8-mac",
    "utf-8-hfs",
    "big5-uao",
    "cesu-8",
    "emacs-mule",
    "euc-tw",
    "euctw",
    "ibm437",
    "cp437",
    "ibm720",
    "cp720",
    "ibm737",
    "cp737",
    "ibm775",
    "cp775",
    "cp850",
    "ibm850",
    "ibm852",
    "cp852",
    "ibm855",
    "cp855",
    "ibm857",
    "cp857",
    "ibm860",
    "cp860",
    "ibm861",
    "cp861",
    "ibm862",
    "cp862",
    "ibm863",
    "cp863",
    "ibm864",
    "cp864",
    "ibm865",
    "cp865",
    "ibm869",
    "cp869",
    "gb1988",
    "maccenteuro",
    "maccroatian",
    "macgreek",
    "maciceland",
    "macromania",
    "macthai",
    "macturkish",
    "cp951",
    "windows-1258",
    "cp1258",
    "stateless-iso-2022-jp",
    "euc-jis-2004",
    "euc-jisx0213",
    "gb12345",
    "tis-620",
    "macjapanese",
    "macjapan",
    "utf8-docomo",
    "sjis-docomo",
    "utf8-kddi",
    "sjis-kddi",
    "stateless-iso-2022-jp-kddi",
    "utf8-softbank",
    "sjis-softbank",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodingError {
    Invalid(String),
    Unknown(String),
    Unsupported(String),
}

impl fmt::Display for EncodingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(name) => write!(f, "invalid byte sequence in {name}"),
            Self::Unknown(name) => write!(f, "unknown encoding name - {name}"),
            Self::Unsupported(name) => write!(f, "unsupported encoding {name}"),
        }
    }
}

impl std::error::Error for EncodingError {}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decoded {
    Text(String),
    Binary(Vec<u8>),
}

fn declared(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(BYTE_ORDER_MARK) {
        return None;
    }
    let mut lines = bytes.split_inclusive(|&b| b == b'\n');
    let mut line = lines.next()?;
    if line.starts_with(b"#!") {
        line = lines.next().filter(|line| line.ends_with(b"\n"))?;
    }
    if !line.starts_with(b"#") {
        return None;
    }
    let found = MAGIC_COMMENT.as_ref()?.captures(line)?;
    let name = found.get(1).or(found.get(2)).or(found.get(3))?;
    Some(String::from_utf8_lossy(name.as_bytes()).into_owned())
}

pub(crate) fn is_binary(bytes: &[u8]) -> bool {
    declared(bytes).is_some_and(|name| BINARY.contains(&name.to_ascii_lowercase().as_str()))
}

pub(crate) fn decode(bytes: Vec<u8>) -> Result<Decoded, EncodingError> {
    let declared = declared(&bytes).unwrap_or_else(|| "UTF-8".to_owned());
    let name = declared.to_ascii_lowercase();
    let known = |names: &[&str]| names.contains(&name.as_str());
    if known(UTF_8) {
        return String::from_utf8(bytes)
            .map(Decoded::Text)
            .map_err(|_| EncodingError::Invalid(declared));
    }
    let iso = name
        .strip_prefix("iso-8859-")
        .or_else(|| name.strip_prefix("iso8859-"))
        .and_then(|part| lookup(ISO_8859, part));
    let converted = lookup(CONVERTED, &name);
    let latin = known(LATIN_1);
    let ascii = known(US_ASCII);
    if !(latin
        || ascii
        || iso.is_some()
        || converted.is_some()
        || known(BINARY)
        || known(ASCII_COMPATIBLE))
    {
        return Err(EncodingError::Unknown(declared));
    }
    let bytes = match String::from_utf8(bytes) {
        Ok(text) if text.is_ascii() && !known(BINARY) => return Ok(Decoded::Text(text)),
        Ok(text) => text.into_bytes(),
        Err(error) => error.into_bytes(),
    };
    if known(BINARY) {
        Ok(Decoded::Binary(bytes))
    } else if latin {
        Ok(Decoded::Text(latin_1(&bytes)))
    } else if ascii {
        Err(EncodingError::Invalid(declared))
    } else if let Some(encoding) = iso {
        single_byte(encoding, &bytes)
            .map(Decoded::Text)
            .ok_or(EncodingError::Invalid(declared))
    } else if let Some(encoding) = converted {
        encoding
            .decode_without_bom_handling_and_without_replacement(&bytes)
            .map(|text| Decoded::Text(text.into_owned()))
            .ok_or(EncodingError::Invalid(declared))
    } else {
        Err(EncodingError::Unsupported(declared))
    }
}

fn lookup(table: &[(&str, &str)], name: &str) -> Option<&'static Encoding> {
    table
        .iter()
        .find(|entry| entry.0 == name)
        .and_then(|entry| Encoding::for_label(entry.1.as_bytes()))
}

pub(crate) fn latin_1(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

pub(crate) fn from_latin_1(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|c| u8::try_from(c).ok()).collect()
}

fn single_byte(encoding: &'static Encoding, bytes: &[u8]) -> Option<String> {
    let mut text = String::with_capacity(bytes.len());
    for &byte in bytes {
        if byte < 0xa0 {
            text.push(char::from(byte));
        } else {
            text.push_str(&encoding.decode_without_bom_handling_and_without_replacement(&[byte])?);
        }
    }
    Some(text)
}

fn active_name(text: &str) -> String {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let first = lines.next().unwrap_or_default();
    let line = if first.starts_with("#!")
        && !MAGIC_COMMENT
            .as_ref()
            .is_some_and(|magic| magic.is_match(first.as_bytes()))
    {
        lines.next().unwrap_or_default()
    } else {
        first
    };
    let name = MAGIC_COMMENT
        .as_ref()
        .filter(|_| line.trim_start().starts_with('#'))
        .and_then(|magic| magic.captures(line.as_bytes()))
        .and_then(|found| found.iter().skip(1).flatten().next());
    name.map_or_else(
        || "utf-8".to_owned(),
        |name| String::from_utf8_lossy(name.as_bytes()).to_ascii_lowercase(),
    )
}

#[must_use]
pub fn changes(before: &str, after: &str) -> bool {
    let depends_on_encoding =
        !before.is_ascii() || before.contains('\\') || before.contains(".encoding");
    depends_on_encoding && active_name(before) != active_name(after)
}
