use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::TriviaPiece;

pub const RULE: Rule = Rule::warning("comment_spacing", check);

const REASON: &str = "Prefer at least one space after slashes for comments";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for comment in &file.comments {
        if !matches!(
            comment.piece,
            TriviaPiece::LineComment(_) | TriviaPiece::DocLineComment(_)
        ) {
            continue;
        }
        if let Some(length) = marker_without_space(comment.text) {
            let position = comment.start + length;
            report.at(position, REASON);
            report.edit(position, position..position, " ");
        }
    }
}

fn marker_without_space(comment: &str) -> Option<usize> {
    let body = comment.trim_start_matches('/');
    let is_playground = body.starts_with(':');
    let next = body.chars().nth(usize::from(is_playground))?;
    let is_attached = !next.is_whitespace() && !(is_playground && next == '#');
    is_attached.then(|| comment.len() - body.len() + usize::from(is_playground))
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    #[test]
    fn a_space_follows_the_whole_marker() {
        let source = "//\n//:\n////a\n///:b\n//:#c\n/*d*/\nlet s = \"//e\" //f\n";
        assert_eq!(
            positions("comment_spacing", "", source),
            [(3, Some(5)), (4, Some(5)), (7, Some(17))]
        );
        assert_eq!(
            fixed("comment_spacing", "", source),
            "//\n//:\n//// a\n///: b\n//:#c\n/*d*/\nlet s = \"//e\" // f\n"
        );
    }
}
