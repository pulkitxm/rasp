use std::path::Path;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::super::fixed::Setup;
use super::syntax;

pub(super) fn is_of_a_database(tree: &ErasedSegment) -> bool {
    !has_a_slip(tree) && is_standard(&without_extensions(tree))
}

fn is_standard(text: &str) -> bool {
    let ansi = Setup::plain(DialectKind::Ansi, false);
    ansi.is_some_and(|ansi| ansi.reads(Path::new("standard.sql"), text))
}

fn without_extensions(tree: &ErasedSegment) -> String {
    let mut rest = String::new();
    for part in statements(tree) {
        if part.is_type(SyntaxKind::ExecuteFileStatement) {
            continue;
        }
        let raw = part.raw();
        if is_statement(part) && syntax::is_extended(raw) {
            rest.push_str("SELECT 1");
            if raw.trim_end().ends_with(';') {
                rest.push(';');
            }
        } else {
            rest.push_str(raw);
        }
    }
    rest
}

fn statements(tree: &ErasedSegment) -> Vec<&ErasedSegment> {
    let mut parts = Vec::new();
    for part in tree.segments() {
        if !is_statement(part) && part.segments().iter().any(is_statement) {
            parts.extend(part.segments());
        } else {
            parts.push(part);
        }
    }
    parts
}

fn is_statement(part: &ErasedSegment) -> bool {
    part.is_type(SyntaxKind::Statement)
}

fn has_a_slip(tree: &ErasedSegment) -> bool {
    let mut words = tree.get_raw_segments();
    words.retain(|word| !word.raw().is_empty());
    let hides_code = |word: &ErasedSegment| {
        let hides = ["\\", "//"]
            .iter()
            .any(|start| word.raw().starts_with(start));
        word.is_comment() && hides
    };
    if words.iter().any(hides_code) || starts_another_statement(&words) {
        return true;
    }
    words.retain(ErasedSegment::is_code);
    words.windows(2).any(is_a_slip)
}

fn starts_another_statement(words: &[ErasedSegment]) -> bool {
    let mut is_inside = false;
    let mut starts_a_line = false;
    words.iter().any(|word| {
        let raw = word.raw();
        if !word.is_code() {
            starts_a_line |= raw.contains('\n');
            return false;
        }
        let starts = ["CREATE", "INSERT", "UPDATE", "GRANT"]
            .iter()
            .any(|start| raw.eq_ignore_ascii_case(start));
        let starts_another = is_inside && starts_a_line && starts;
        starts_a_line = false;
        is_inside = raw != ";" && raw != "/";
        starts_another
    })
}

fn is_a_slip(pair: &[ErasedSegment]) -> bool {
    let [first, next] = pair else {
        return false;
    };
    let is_a_value = |word: &ErasedSegment| {
        let values = [SyntaxKind::NumericLiteral, SyntaxKind::QuotedLiteral];
        values.iter().any(|kind| word.is_type(*kind))
    };
    let is_a_number = |word: &ErasedSegment| word.is_type(SyntaxKind::NumericLiteral);
    let ends_a_list = first.raw() == "," && matches!(next.raw().as_str(), ")" | "," | ";");
    let lacks_a_comma = is_a_value(first)
        && is_a_value(next)
        && (is_a_number(first) || is_a_number(next))
        && !next.raw().starts_with(['+', '-']);
    ends_a_list || lacks_a_comma
}
