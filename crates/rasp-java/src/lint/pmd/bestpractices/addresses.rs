use crate::ast::{Data, LiteralKind};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation, literal};

const ADDRESS: Kind = ("AvoidUsingHardCodedIP", 3);

pub(super) fn hard_coded_ip(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Literal {
            kind: LiteralKind::String | LiteralKind::TextBlock,
        } = node.data
        else {
            continue;
        };
        let text = file.text(node.start, node.end);
        if !text.contains(['.', ':', '\\']) {
            continue;
        }
        let value = literal::string(text);
        if is_v4(&value) || is_v6(&value) {
            let message = format!("Do not hard code the IP address '{value}'");
            let span = tree::location(file, id);
            report(file, found, ADDRESS, span, message);
        }
    }
}

fn v4_parts(text: &str) -> Option<Vec<u16>> {
    let parts = text.split('.').map(|part| {
        let is_number =
            (1..=3).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit());
        if is_number { part.parse().ok() } else { None }
    });
    let parts: Vec<u16> = parts.collect::<Option<_>>()?;
    (parts.len() == 4).then_some(parts)
}

fn is_v4(text: &str) -> bool {
    v4_parts(text).is_some_and(|parts| parts.iter().all(|part| *part <= 255))
}

fn is_hex(text: &str) -> bool {
    text.len() <= 4 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_v6(text: &str) -> bool {
    if text.len() < 3 || text.bytes().filter(|byte| *byte == b':').count() < 2 {
        return false;
    }
    let Some((head, tail)) = text.rsplit_once(':') else {
        return false;
    };
    if !head.split(':').all(is_hex) || !is_hex(tail) && v4_parts(tail).is_none() {
        return false;
    }
    let (rest, mut is_shortened) = text.strip_prefix("::").map_or_else(
        || {
            text.strip_suffix("::")
                .map_or((text, false), |rest| (rest, true))
        },
        |rest| (rest, true),
    );
    if rest.starts_with(':') || rest.ends_with(':') {
        return false;
    }
    let parts: Vec<&str> = rest.split(':').collect();
    let mut count = 0;
    let mut is_mapped = false;
    for (index, part) in parts.iter().enumerate() {
        if part.is_empty() {
            if is_shortened {
                return false;
            }
            is_shortened = true;
            continue;
        }
        count += 1;
        if !is_hex(part) {
            if index + 1 != parts.len() || !is_v4(part) {
                return false;
            }
            is_mapped = true;
        }
    }
    match (is_shortened, is_mapped) {
        (true, true) => (1..=6).contains(&count),
        (true, false) => (1..=7).contains(&count),
        (false, true) => count == 7,
        (false, false) => count == 8,
    }
}
