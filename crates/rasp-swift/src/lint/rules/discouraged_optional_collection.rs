use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{IdentifierTypeSyntax, OptionalTypeSyntax, SyntaxKind, TypeSyntax};

pub const RULE: Rule = Rule::warning("discouraged_optional_collection", check).opt_in();

const REASON: &str = "Prefer empty collection over optional collection";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for optional in file.nodes::<OptionalTypeSyntax<'_>>() {
        if is_collection(optional.wrapped_type()) {
            report.at(optional.start_position(), REASON);
        }
    }
}

fn is_collection(wrapped: TypeSyntax<'_>) -> bool {
    matches!(
        wrapped.kind(),
        SyntaxKind::ArrayType | SyntaxKind::DictionaryType
    ) || wrapped
        .as_::<IdentifierTypeSyntax<'_>>()
        .is_some_and(|name| matches!(name.name().text(), "Array" | "Dictionary" | "Set"))
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn reports_every_collection() {
        assert_marked(
            "discouraged_optional_collection",
            "",
            "let a: ↓[Int]?\nlet b: ↓[Int: Int]?\nlet c: ↓Set<Int>?\nlet d: [Int?]",
        );
    }
}
