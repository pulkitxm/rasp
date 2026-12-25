use super::Rule;
use crate::lint::code_lines::{Body, CodeLines};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, ClassDeclSyntax, EnumDeclSyntax, ExtensionDeclSyntax, ProtocolDeclSyntax,
    StructDeclSyntax, SyntaxNode,
};

pub const RULE: Rule = Rule::warning("type_body_length", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let levels = options.levels(250, Some(350));
    let excluded = options
        .names(
            "excluded_types",
            &["actor", "class", "enum", "extension", "protocol", "struct"],
        )
        .unwrap_or_else(|| ["extension", "protocol"].map(str::to_owned).to_vec());
    let lines = CodeLines::new(file);
    macro_rules! check_all {
        ($($node:ident $keyword:ident $kind:literal)*) => {$(
            for node in file.nodes::<$node<'_>>() {
                let keyword = node.$keyword();
                if !excluded.iter().any(|name| name == keyword.text()) {
                    let block = node.member_block().syntax();
                    Body { kind: $kind, keyword, block }.check(file, &lines, levels, report);
                }
            }
        )*};
    }
    check_all!(
        ActorDeclSyntax actor_keyword "Actor"
        ClassDeclSyntax class_keyword "Class"
        EnumDeclSyntax enum_keyword "Enum"
        ExtensionDeclSyntax extension_keyword "Extension"
        ProtocolDeclSyntax protocol_keyword "Protocol"
        StructDeclSyntax struct_keyword "Struct"
    );
}

#[cfg(test)]
mod tests {
    use crate::lint::tests::findings;

    #[test]
    fn the_listed_types_replace_the_default_ones() {
        let source = "extension A {\n  init()\n}\nstruct C {\n  init()\n}";
        let found = |options| findings("type_body_length", options, source);
        assert_eq!(found("warning: 0"), ["4:1"]);
        assert_eq!(found("warning: 0\nexcluded_types: struct"), ["1:1"]);
        assert_eq!(found("warning: 0\nexcluded_types: []"), ["1:1", "4:1"]);
    }
}
