use super::Rule;
use crate::lint::attributes::{attribute_name, attributes};
use crate::lint::file::File;
use crate::lint::layout::{blank_line_end, has_blank_line};
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockItemListSyntax, CodeBlockItemSyntax, ImportDeclSyntax, Keyword, SyntaxCollection,
    TokenKind,
};

pub const RULE: Rule = Rule::warning("sorted_imports", check).opt_in();

const REASON: &str = "Imports should be sorted";
const COMMAND: &str = "swiftlint:";

type Key<'a> = (bool, Vec<&'a str>, usize, String);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let by_attributes = options.choice("grouping", &["names", "attributes"]) == Some("attributes");
    for list in file.nodes::<CodeBlockItemListSyntax<'_>>() {
        let mut group: Vec<CodeBlockItemSyntax<'_>> = Vec::new();
        for item in list.iter() {
            let is_import = item.item().is::<ImportDeclSyntax<'_>>();
            if !is_import || has_blank_line(item.leading_trivia()) {
                check_group(file, &group, by_attributes, report);
                group.clear();
            }
            if is_import {
                group.push(item);
            }
        }
        check_group(file, &group, by_attributes, report);
    }
}

fn check_group(
    file: &File<'_>,
    group: &[CodeBlockItemSyntax<'_>],
    by_attributes: bool,
    report: &mut Report<'_, '_>,
) {
    let imports: Vec<_> = group
        .iter()
        .filter_map(|item| item.item().as_::<ImportDeclSyntax<'_>>())
        .collect();
    let keys: Vec<_> = imports
        .iter()
        .map(|import| key(*import, by_attributes))
        .collect();
    let mut first = None;
    for ([previous, key], import) in keys.array_windows().zip(imports.iter().skip(1)) {
        if previous > key {
            let position = import.path().start_position();
            report.at(position, REASON);
            first.get_or_insert(position);
        }
    }
    let Some(position) = first else {
        return;
    };
    if let Some(segments) = segments(file, group)
        && !names_tools_version(file, &segments)
        && let (Some((start, _)), Some((_, end))) = (segments.first(), segments.last())
    {
        let range = *start..*end;
        let mut texts: Vec<_> = segments
            .iter()
            .filter_map(|(start, end)| file.source.get(*start..*end))
            .zip(keys)
            .collect();
        texts.sort_by(|a, b| a.1.cmp(&b.1));
        let lines: Vec<_> = texts.into_iter().map(|(text, _)| text).collect();
        report.edit(position, range, lines.join("\n"));
    }
}

fn names_tools_version(file: &File<'_>, segments: &[(usize, usize)]) -> bool {
    let end = segments.last().map_or(0, |segment| segment.1);
    file.comments_between(0, end)
        .iter()
        .any(|comment| comment.text.contains("swift-tools-version"))
}

fn key(import: ImportDeclSyntax<'_>, by_attributes: bool) -> Key<'_> {
    let name = import.path().trimmed_description().to_lowercase();
    if !by_attributes {
        return (false, Vec::new(), 0, name);
    }
    let names: Vec<_> = attributes(import.attributes())
        .filter_map(attribute_name)
        .collect();
    (names.is_empty(), names, access_rank(import), name)
}

fn access_rank(import: ImportDeclSyntax<'_>) -> usize {
    const LEVELS: [Keyword; 5] = [
        Keyword::Public,
        Keyword::Package,
        Keyword::Internal,
        Keyword::Fileprivate,
        Keyword::Private,
    ];
    import
        .modifiers()
        .iter()
        .find_map(|modifier| {
            LEVELS
                .iter()
                .position(|level| modifier.name().is_keyword(*level))
        })
        .unwrap_or(LEVELS.len())
}

fn segments(file: &File<'_>, group: &[CodeBlockItemSyntax<'_>]) -> Option<Vec<(usize, usize)>> {
    let mut segments = Vec::with_capacity(group.len());
    let mut start = first_start(file, *group.first()?)?;
    for item in group {
        let end = item.end_position();
        if !ends_line(*item) {
            return None;
        }
        segments.push((start, end));
        start = end + 1;
    }
    let text = file.source.get(segments.first()?.0..segments.last()?.1)?;
    (!text.contains(COMMAND)).then_some(segments)
}

fn first_start(file: &File<'_>, item: CodeBlockItemSyntax<'_>) -> Option<usize> {
    let trivia = item.leading_trivia();
    let start = item.position();
    if let Some(end) = blank_line_end(trivia) {
        return Some(start + end);
    }
    if file.source.get(start..)?.starts_with('\n') {
        return Some(start + 1);
    }
    (start == 0).then_some(0)
}

fn ends_line(item: CodeBlockItemSyntax<'_>) -> bool {
    item.next_token().is_none_or(|next| {
        next.token_kind() == TokenKind::EndOfFile && next.leading_trivia().is_empty()
            || next
                .leading_trivia()
                .first()
                .is_some_and(|piece| piece.is_newline())
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "sorted_imports";

    #[test]
    fn a_blank_line_at_the_start_stays_there() {
        assert_eq!(
            fixed(RULE, "\nimport B\nimport A\n"),
            "\nimport A\nimport B\n"
        );
    }

    #[test]
    fn a_blank_line_starts_a_new_group() {
        assert_eq!(positions(RULE, "import B\n\nimport A"), []);
        assert_eq!(positions(RULE, "import B\n\n// a\nimport A"), []);
        assert_eq!(positions(RULE, "import B\n// a\nimport A"), [(3, 8)]);
    }

    #[test]
    fn comments_move_with_their_import() {
        assert_eq!(
            fixed(RULE, "// c\n\n// b\nimport B // b\nimport A // a\n"),
            "// c\n\nimport A // a\n// b\nimport B // b\n"
        );
    }

    #[test]
    fn a_fix_leaves_shared_lines_and_commands_alone() {
        for source in [
            "import B; import A\n",
            "import B\nimport A; let a = 1\n",
            "import B\n// swiftlint:disable a\nimport A\n",
        ] {
            assert_eq!(fixed(RULE, source), source);
        }
    }

    #[test]
    fn attributes_and_access_levels_come_first() {
        let source = "import A\npublic import B\n@testable import C\n@testable import A.B";
        assert_eq!(
            positions_with(RULE, "{grouping: attributes}", source),
            [(2, 15), (3, 18), (4, 18)]
        );
    }

    #[test]
    fn keeps_the_line_that_names_the_tools_version() {
        let source = "// swift-tools-version:5.9\nimport PackageDescription\nimport Foundation\n";
        assert_eq!(
            crate::lint::testing::fixed("sorted_imports", source),
            source
        );
    }
}
