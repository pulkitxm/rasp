use super::number;
use crate::ast::{Data, Id, LiteralKind};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree;

const RULE: Kind = ("UseUnderscoresInNumericLiterals", 3);

pub(super) fn underscores(options: &mut Options<'_>) -> Check {
    let longest = number(options, "acceptableDecimalLength", 4, 3..=1000);
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            let is_integral = match node.data {
                Data::Literal {
                    kind: LiteralKind::Int | LiteralKind::Long,
                } => true,
                Data::Literal {
                    kind: LiteralKind::Float | LiteralKind::Double,
                } => false,
                _ => continue,
            };
            let (start, end) = literal_span(file, id);
            let text = file.text(file.ast[id].start.max(unsigned(file, id)), node.end);
            if is_decimal(text, is_integral)
                && !text
                    .split(|c: char| "dDfFlLeE+-".contains(c))
                    .all(|digits| is_readable(digits, longest))
                && !is_serial_version(file, id)
            {
                let message =
                    format!("Number {text} should separate every third digit with an underscore");
                report(file, found, RULE, (start, end), message);
            }
        }
    })
}

fn unsigned(file: &File<'_>, id: Id) -> u32 {
    let start = file.ast[id].start;
    if file.source.as_bytes().get(start as usize) == Some(&b'-') {
        return file.next(start + 1).map_or(start, |token| token.start);
    }
    start
}

fn literal_span(file: &File<'_>, id: Id) -> Span {
    let start = unsigned(file, id);
    if start > file.ast[id].start {
        (start, file.ast[id].end)
    } else {
        tree::location(file, id)
    }
}

const fn is_decimal(text: &str, is_integral: bool) -> bool {
    match text.as_bytes() {
        [b'0', b'x' | b'X' | b'b' | b'B', ..] => false,
        [b'0', _, ..] => !is_integral,
        _ => true,
    }
}

fn is_readable(digits: &str, longest: usize) -> bool {
    let (whole, fraction) = match digits.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (digits, None),
    };
    let is_short = digits.len() <= longest
        || fraction.is_some_and(|fraction| whole.len() <= longest && fraction.len() <= longest);
    is_short && !digits.contains('_')
        || has_groups(whole.split('_'))
            && fraction.is_none_or(|fraction| has_groups(fraction.rsplit('_')))
}

fn has_groups<'t>(mut groups: impl Iterator<Item = &'t str>) -> bool {
    groups
        .next()
        .is_some_and(|loose| (1..=3).contains(&loose.len()))
        && groups.all(|group| group.len() == 3)
}

fn is_serial_version(file: &File<'_>, id: Id) -> bool {
    let mut child = id;
    for above in file.ancestors(id) {
        if let Some(variable) = tree::variable(file, above)
            && variable.init == Some(child)
            && !variable.enum_constant
        {
            return variable.name == "serialVersionUID";
        }
        child = above;
    }
    false
}
