use crate::ast::{Data, LiteralKind};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation, literal};

const ESCAPE: Kind = ("SuspiciousOctalEscape", 3);
const VALUE: Kind = ("AvoidUsingOctalValues", 3);

pub(super) fn octal_values(file: &File<'_>, found: &mut Vec<Violation>) {
    octals(file, false, found);
}

pub(crate) fn all_octal_values(options: &mut Options<'_>) -> Check {
    let is_strict = options.flag("strict", false);
    Box::new(move |file, found| octals(file, is_strict, found))
}

fn octals(file: &File<'_>, is_strict: bool, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        if let Data::Literal {
            kind: LiteralKind::Int | LiteralKind::Long,
        } = node.data
            && is_octal(file.text(node.start, node.end), is_strict)
        {
            let message = "Avoid integer literals that start with zero (interpreted as octal), remove the leading 0 to get a decimal literal (or use explicit 0x, 0b prefixes)";
            report(file, found, VALUE, tree::location(file, id), message);
        }
    }
}

fn is_octal(text: &str, is_strict: bool) -> bool {
    let is_zero = || matches!(text, "0l" | "0L");
    literal::octal(text).map_or_else(|| is_strict && is_zero(), |value| is_strict || value > 7)
}

pub(super) fn octal_escapes(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Data::Literal {
            kind: LiteralKind::String | LiteralKind::TextBlock,
        } = node.data
        else {
            continue;
        };
        let text = file.text(node.start, node.end);
        for escape in suspicious(text.get(1..text.len().saturating_sub(1)).unwrap_or("")) {
            let span = tree::location(file, id);
            let message = format!(
                "Suspicious decimal characters following octal escape in string literal: {escape}"
            );
            report(file, found, ESCAPE, span, message);
        }
    }
}

fn suspicious(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('\\') {
        rest = after;
        let next = |index: usize| after.as_bytes().get(index).copied().map(char::from);
        let is_octal = |c: char| ('0'..='7').contains(&c);
        let Some(first) = next(0) else {
            break;
        };
        if first == '\\' {
            rest = after.get(1..).unwrap_or("");
            continue;
        }
        if !is_octal(first) {
            continue;
        }
        let digits: Vec<char> = (0..4)
            .map_while(|index| next(index).filter(char::is_ascii_digit))
            .collect();
        let count = digits.iter().take(3).take_while(|c| is_octal(**c)).count();
        let used = if count == 3 && first > '3' { 2 } else { count };
        if let (Some(octal), Some(decimal)) = (digits.get(..used), digits.get(used)) {
            let octal: String = octal.iter().collect();
            found.push(format!("\\{octal} + {decimal}"));
        }
    }
    found
}
