use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::FallThroughStmtSyntax;

pub const RULE: Rule = Rule::warning("fallthrough", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for statement in file.nodes::<FallThroughStmtSyntax<'_>>() {
        report.at(statement.start_position(), "Fallthrough should be avoided");
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn reports_each_statement() {
        assert_marked(
            "fallthrough",
            "",
            "switch a {\ncase 1: ↓fallthrough\ncase 2: ↓fallthrough\ndefault: break\n}",
        );
    }
}
