use super::Rule;
use crate::lint::code_lines::{Body, CodeLines};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ClosureExprSyntax, SyntaxNode};

pub const RULE: Rule = Rule::warning("closure_body_length", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(30, Some(100));
    let lines = CodeLines::new(file);
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        Body {
            kind: "Closure",
            keyword: closure.left_brace(),
            block: closure.syntax(),
        }
        .check(file, &lines, levels, report);
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "closure_body_length";

    #[test]
    fn nested_closures_are_measured_on_their_own() {
        let inner = "    c()\n".repeat(31);
        let source = format!("a {{\n  b {{\n{inner}  }}\n}}\n");
        assert_eq!(positions(RULE, &source), [(1, 3), (2, 5)]);
    }

    #[test]
    fn comments_and_blank_lines_do_not_count() {
        let source = "a {\n  // b\n\n  c()\n  /*\n  d */\n}\n";
        assert!(positions_with(RULE, "1", source).is_empty());
        assert_eq!(positions_with(RULE, "0", source), [(1, 3)]);
    }

    #[test]
    fn functions_do_not_count() {
        let source = "func a() {\n  b()\n  c()\n}\n";
        assert!(positions_with(RULE, "1", source).is_empty());
    }
}
