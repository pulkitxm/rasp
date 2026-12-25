use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionDeclSyntax, TriviaPiece};

pub const RULE: Rule = Rule::warning("local_doc_comment", check).opt_in();

const REASON: &str = "Prefer regular comments over doc comments in local scopes";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut last = None;
    let documentation: Vec<_> = file
        .comments
        .iter()
        .filter(|comment| {
            matches!(
                comment.piece,
                TriviaPiece::DocBlockComment(_) | TriviaPiece::DocLineComment(_)
            )
        })
        .map(|comment| comment.start)
        .collect();
    for body in file
        .nodes::<FunctionDeclSyntax<'_>>()
        .filter_map(FunctionDeclSyntax::body)
    {
        let first = documentation.partition_point(|start| *start < body.position());
        let Some(start) = documentation.get(first) else {
            continue;
        };
        if *start < body.end_position() && last != Some(*start) {
            report.at(*start, REASON);
            last = Some(*start);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "local_doc_comment";

    #[test]
    fn the_first_one_of_every_function_is_reported() {
        assert_marked(
            RULE,
            "",
            "func a() {\n  func b() {\n    ↓/** c */\n  }\n  /// d\n}\nfunc e() {} ↓/// f\n/// g",
        );
    }

    #[test]
    fn other_bodies_may_have_them() {
        assert_marked(
            RULE,
            "",
            "init() {\n  /// a\n}\nvar b: C {\n  /// d\n  e\n}",
        );
    }
}
