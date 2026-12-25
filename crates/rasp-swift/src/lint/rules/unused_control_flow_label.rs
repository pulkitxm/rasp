use rustc_hash::FxHashMap;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{BreakStmtSyntax, ContinueStmtSyntax, LabeledStmtSyntax, TokenSyntax};

pub const RULE: Rule = Rule::warning("unused_control_flow_label", check);

const REASON: &str = "Unused control flow label should be removed";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let jumps = jumps_by_label(file);
    for labeled in file.nodes::<LabeledStmtSyntax<'_>>() {
        let label = labeled.label();
        let is_used = jumps.get(label.text()).is_some_and(|positions| {
            let next = positions.partition_point(|position| *position < labeled.position());
            positions
                .get(next)
                .is_some_and(|position| *position < labeled.end_position())
        });
        if is_used {
            continue;
        }
        let range = label.start_position()..labeled.statement().start_position();
        report.at(range.start, REASON);
        if file.comments_between(range.start, range.end).is_empty() {
            report.edit(range.start, range, "");
        }
    }
}

fn jumps_by_label<'a>(file: &File<'a>) -> FxHashMap<&'a str, Vec<usize>> {
    let breaks = file
        .nodes::<BreakStmtSyntax<'_>>()
        .filter_map(BreakStmtSyntax::label);
    let continues = file
        .nodes::<ContinueStmtSyntax<'_>>()
        .filter_map(ContinueStmtSyntax::label);
    let mut jumps: FxHashMap<&str, Vec<usize>> = FxHashMap::default();
    for label in breaks.chain(continues) {
        jumps
            .entry(TokenSyntax::text(label))
            .or_default()
            .push(label.position());
    }
    for positions in jumps.values_mut() {
        positions.sort_unstable();
    }
    jumps
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions};

    const RULE: &str = "unused_control_flow_label";

    #[test]
    fn looks_only_inside_the_statement() {
        let source = "a: while x {}\nb: while x { a: while y { continue a }; break a }\nbreak b\n";
        assert_eq!(positions(RULE, source), [(1, 1), (2, 1)]);
    }

    #[test]
    fn fixes_nested_labels() {
        let source = "a:\n  while x { b: do {} }\n";
        assert_eq!(fixed(RULE, source), "while x { do {} }\n");
    }

    #[test]
    fn fix_keeps_comments_behind_the_label() {
        let source = "a: // why\nwhile x {}\n";
        assert_eq!(positions(RULE, source), [(1, 1)]);
        assert_eq!(fixed(RULE, source), source);
    }
}
