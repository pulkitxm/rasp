use std::ops::Range;
use std::sync::LazyLock;

use md5::Md5;
use regex::Regex;
use sha1::Sha1;
use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};

const SHORTEST: usize = 32;
const SIGNED_SOURCE: &str = "SignedSource<<";
const SIGNING_TOKEN: &str = "<<SignedSource::*O*zOeWoEQle#+L!plEphiEmie@IsG>>";

static NAMED_HASH: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?im)^[ \t]*(?://|/\*|\*|#|--|;|<!--|%|REM\b|::).*\b(?:sha-?(?:1|224|256|384|512)|md5|checksum|hash|signature|digest)\b\W+(?:sha\d+[:-])?([0-9a-f]{32,128})\b",
    )
    .ok()
});

static SIGNED_HASH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("SignedSource<<([0-9a-f]{32})>>").ok());

static CLINIC_HASH: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"end generated code: output=([0-9a-f]{16})\b").ok());

static COG_HASH: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\[\[\[end\]\]\] *\((?:checksum: ([0-9a-f]{32})|sum: ([A-Za-z0-9+/]{10}))\)").ok()
});

pub(super) fn holds_own(text: &str, has_a_mark: bool) -> bool {
    has_a_mark && holds!(text, SIGNED_SOURCE) && is_signed_source(text)
        || has_a_mark && holds!(text, "end generated code: output=") && holds_a_clinic_block(text)
        || holds_long_hex(super::start_of(text)) && names_own_hash(text, super::head(text))
}

fn holds_a_clinic_block(text: &str) -> bool {
    let unix = text.replace("\r\n", "\n");
    CLINIC_HASH.as_ref().is_some_and(|regex| {
        regex.captures_iter(&unix).any(|found| {
            let (Some(whole), Some(hash)) = (found.get(0), found.get(1)) else {
                return false;
            };
            let before = unix.get(..whole.start()).unwrap_or("");
            let output = before
                .rfind('\n')
                .and_then(|end| before.get(..=end))
                .and_then(|block| {
                    let start = block.rfind("start generated code]")?;
                    block.get(start..)?.split_once('\n')
                });
            output.is_some_and(|(_, output)| {
                !output.is_empty() && sum(40, output.as_bytes()).starts_with(hash.as_str())
            })
        })
    })
}

pub(super) fn holds_a_cog_block(text: &str) -> bool {
    use base64::Engine as _;

    if !holds!(text, "[[[end]]]") {
        return false;
    }

    let unix = text.replace("\r\n", "\n");
    COG_HASH.as_ref().is_some_and(|regex| {
        regex.captures_iter(&unix).any(|found| {
            let Some(whole) = found.get(0) else {
                return false;
            };
            let before = unix.get(..whole.start()).unwrap_or("");
            let output = before
                .rfind('\n')
                .and_then(|end| before.get(..=end))
                .and_then(|block| {
                    let start = block.rfind("]]]")?;
                    block.get(start..)?.split_once('\n')
                });
            output.is_some_and(|(_, output)| {
                if output.is_empty() {
                    return false;
                }
                if let Some(hash) = found.get(1) {
                    return sum(32, output.as_bytes()) == hash.as_str();
                }
                let digest = Md5::digest(output.as_bytes());
                let encoded = base64::engine::general_purpose::STANDARD.encode(digest);
                found
                    .get(2)
                    .is_some_and(|hash| encoded.starts_with(hash.as_str()))
            })
        })
    })
}

fn is_signed_source(text: &str) -> bool {
    let Some(regex) = SIGNED_HASH.as_ref() else {
        return false;
    };
    let mut hashes = regex
        .captures_iter(text)
        .filter_map(|found| found.get(1))
        .peekable();
    if hashes.peek().is_none() {
        return false;
    }
    let source = regex.replace_all(text, SIGNING_TOKEN);
    hashes.any(|hash| is_hash_of(hash.as_str(), &[&source]))
}

fn names_own_hash(text: &str, head: &str) -> bool {
    let Some(regex) = NAMED_HASH.as_ref() else {
        return false;
    };
    regex.captures_iter(head).any(|found| {
        let (Some(whole), Some(hash)) = (found.get(0), found.get(1)) else {
            return false;
        };
        let digest = hash.as_str().to_ascii_lowercase();
        rests(text, whole.start(), hash.range())
            .iter()
            .any(|parts| is_hash_of(&digest, parts))
    })
}

fn rests(text: &str, start: usize, hash: Range<usize>) -> Vec<[&str; 2]> {
    let part = |range: Range<usize>| text.get(range).unwrap_or("");
    let line_end = |at: usize| {
        let rest = text.as_bytes().get(at..).unwrap_or(&[]);
        memchr::memchr(b'\n', rest).map_or(text.len(), |end| at + end + 1)
    };
    let end = line_end(hash.end);
    let mark = part(start..text.len())
        .trim_start()
        .chars()
        .next()
        .unwrap_or('#');
    let is_comment = |line: &str| line.trim_start().starts_with(mark);
    let mut block_end = end;
    while block_end < text.len() && is_comment(part(block_end..line_end(block_end))) {
        block_end = line_end(block_end);
    }
    let after = part(end..text.len());
    let below = part(block_end..text.len());
    vec![
        [part(0..start), after],
        ["", after],
        ["", after.trim_start_matches(['\r', '\n'])],
        ["", below],
        ["", below.trim_start_matches(['\r', '\n'])],
        [part(0..hash.start), part(hash.end..text.len())],
    ]
}

fn is_hash_of(digest: &str, parts: &[&str]) -> bool {
    let joined = parts.concat();
    let unix = joined
        .contains("\r\n")
        .then(|| joined.replace("\r\n", "\n"));
    [Some(joined), unix].into_iter().flatten().any(|text| {
        let bare = text.trim_end_matches(['\r', '\n']);
        sum(digest.len(), text.as_bytes()) == digest
            || bare.len() < text.len() && sum(digest.len(), bare.as_bytes()) == digest
    })
}

pub(super) fn sum(length: usize, bytes: &[u8]) -> String {
    fn of<D: Digest>(bytes: &[u8]) -> String {
        crate::output::hex(D::digest(bytes).as_ref())
    }
    match length {
        32 => of::<Md5>(bytes),
        40 => of::<Sha1>(bytes),
        56 => of::<Sha224>(bytes),
        64 => of::<Sha256>(bytes),
        96 => of::<Sha384>(bytes),
        128 => of::<Sha512>(bytes),
        _ => String::new(),
    }
}

pub(super) fn holds_long_hex(text: &str) -> bool {
    let bytes = text.as_bytes();
    let is_hex = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_hexdigit);
    (SHORTEST - 1..bytes.len()).step_by(SHORTEST).any(|at| {
        let before = (0..=at).rev().take_while(|at| is_hex(*at)).count();
        let after = (at + 1..bytes.len()).take_while(|at| is_hex(*at));
        before > 0 && before + after.take(SHORTEST).count() >= SHORTEST
    })
}

#[cfg(test)]
pub(super) fn patterns_compile() -> bool {
    NAMED_HASH.is_some() && SIGNED_HASH.is_some() && CLINIC_HASH.is_some() && COG_HASH.is_some()
}
