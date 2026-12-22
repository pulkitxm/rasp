use super::Rule;
use crate::lint::file::File;
use crate::lint::names::{Limits, NameOptions, inherits, is_private, without_backticks};
use crate::lint::options::{Levels, Options};
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, AssociatedTypeDeclSyntax, ClassDeclSyntax, DeclModifierListSyntax,
    EnumDeclSyntax, InheritanceClauseSyntax, ProtocolDeclSyntax, StructDeclSyntax, TokenSyntax,
    TypeAliasDeclSyntax,
};

pub const RULE: Rule = Rule::warning("type_name", check);

const LIMITS: Limits = Limits {
    min: Levels {
        warning: 3,
        error: Some(0),
    },
    max: Levels {
        warning: 40,
        error: Some(1000),
    },
    excluded: &[],
};
const PREVIEWS: &str = "_Previews";

type Declared<'a> = (
    TokenSyntax<'a>,
    Option<DeclModifierListSyntax<'a>>,
    Option<InheritanceClauseSyntax<'a>>,
);

macro_rules! declared {
    ($file:expr, $($kind:ident)*) => {
        std::iter::empty()$(.chain($file.nodes::<$kind<'_>>().map(|node| {
            (node.name(), Some(node.modifiers()), node.inheritance_clause())
        })))*
    };
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let validates_protocols = options.bool("validate_protocols", true);
    let options = NameOptions::new(options, &LIMITS);
    let types = declared!(file, ActorDeclSyntax ClassDeclSyntax EnumDeclSyntax StructDeclSyntax);
    let protocols = declared!(file, ProtocolDeclSyntax).filter(|_| validates_protocols);
    let associated = file
        .nodes::<AssociatedTypeDeclSyntax<'_>>()
        .map(|node| (node.name(), None, node.inheritance_clause()));
    let aliases = file
        .nodes::<TypeAliasDeclSyntax<'_>>()
        .map(|node| (node.name(), Some(node.modifiers()), None));
    for (name, modifiers, inheritance) in types.chain(protocols).chain(associated).chain(aliases) {
        if !options.excludes(name.text()) {
            let visible = visible((name, modifiers, inheritance));
            options.check_type_name("Type", name.start_position(), visible, report);
        }
    }
}

fn visible<'a>((name, modifiers, inheritance): Declared<'a>) -> &'a str {
    let mut name = without_backticks(name.text());
    if modifiers.is_some_and(is_private) {
        name = name.strip_prefix('_').unwrap_or(name);
    }
    if inherits(inheritance, "PreviewProvider") {
        name = name.strip_suffix(PREVIEWS).unwrap_or(name);
    }
    name
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    #[test]
    fn previews_of_a_private_type_lose_both_affixes() {
        let source = "private struct _Abc_Previews: PreviewProvider {}\n\
                      struct Abc_Previews: SwiftUI.PreviewProvider {}";
        assert_eq!(findings("type_name", "", source), ["2:8"]);
    }
}
