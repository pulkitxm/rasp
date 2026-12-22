use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, CodeBlockItemListSyntax, CodeBlockSyntax, Syntax, SyntaxCollection,
    SyntaxKind, TokenSyntax,
};

pub const RULE: Rule = Rule::warning("no_empty_block", check).opt_in();

const REASON: &str = "Code blocks should contain at least one statement or comment";
const CLOSURES: &str = "closure_blocks";
const FUNCTIONS: &str = "function_bodies";
const INITIALIZERS: &str = "initializer_bodies";
const STATEMENTS: &str = "statement_blocks";

struct Block<'a> {
    kind: &'static str,
    left: TokenSyntax<'a>,
    signature_end: Option<TokenSyntax<'a>>,
    statements: CodeBlockItemListSyntax<'a>,
    right: TokenSyntax<'a>,
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allows_compact = options.bool("allow_compact_empty_blocks", false);
    let disabled = options
        .strings("disabled_block_types")
        .filter(|names| names.iter().all(|name| is_known(name)))
        .unwrap_or_default();
    let closures = file.nodes::<ClosureExprSyntax<'_>>().map(|closure| Block {
        kind: CLOSURES,
        left: closure.left_brace(),
        signature_end: closure.signature().map(|signature| signature.in_keyword()),
        statements: closure.statements(),
        right: closure.right_brace(),
    });
    let code = file.nodes::<CodeBlockSyntax<'_>>().filter_map(|block| {
        Some(Block {
            kind: kind(block.parent()?)?,
            left: block.left_brace(),
            signature_end: None,
            statements: block.statements(),
            right: block.right_brace(),
        })
    });
    for block in closures.chain(code) {
        if block.is_empty()
            && !(allows_compact && block.is_compact())
            && !disabled.iter().any(|name| name == block.kind)
        {
            report.at(block.left.start_position(), REASON);
        }
    }
}

fn is_known(name: &str) -> bool {
    [CLOSURES, FUNCTIONS, INITIALIZERS, STATEMENTS].contains(&name)
}

fn kind(owner: Syntax<'_>) -> Option<&'static str> {
    match owner.kind() {
        SyntaxKind::AccessorDecl | SyntaxKind::FunctionDecl => Some(FUNCTIONS),
        SyntaxKind::DeinitializerDecl | SyntaxKind::InitializerDecl => Some(INITIALIZERS),
        SyntaxKind::GuardStmt => None,
        _ => Some(STATEMENTS),
    }
}

impl Block<'_> {
    fn is_empty(&self) -> bool {
        let gaps = [
            self.left.trailing_trivia(),
            self.signature_end
                .map_or(&[][..], |token| token.trailing_trivia()),
            self.right.leading_trivia(),
        ];
        self.statements.is_empty()
            && !gaps
                .iter()
                .any(|gap| gap.iter().any(|piece| piece.is_comment()))
    }

    fn is_compact(&self) -> bool {
        self.left.trailing_trivia().is_empty()
            && self
                .signature_end
                .is_none_or(|token| token.trailing_trivia().is_empty())
            && self.right.leading_trivia().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "no_empty_block";

    #[test]
    fn a_comment_counts_beside_the_braces_and_after_the_signature() {
        assert_marked(
            RULE,
            "",
            "a { /* b */ c in }\na { c in // d\n}\na ↓{ c /* b */ in }\nfunc e() ↓{} // f",
        );
    }

    #[test]
    fn a_guard_is_left_alone() {
        assert_marked(RULE, "", "guard a else {}\nif a ↓{} else ↓{ }");
    }

    #[test]
    fn compact_means_no_space_at_all() {
        let options = "{allow_compact_empty_blocks: true}";
        assert_marked(RULE, options, "a {}\na {b in}\na ↓{ }\nfunc c() ↓{\n}");
    }

    #[test]
    fn an_unknown_block_type_disables_nothing() {
        let source = "var a: B { get ↓{} }";
        let options = "{disabled_block_types: [function_bodies, functions]}";
        assert_marked(RULE, options, source);
        let options = "{disabled_block_types: [function_bodies]}";
        assert_marked(RULE, options, &source.replace('↓', ""));
    }
}
