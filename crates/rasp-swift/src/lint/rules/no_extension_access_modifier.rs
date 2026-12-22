use super::Rule;
use crate::lint::access::level_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::ExtensionDeclSyntax;

pub const RULE: Rule = Rule::error("no_extension_access_modifier", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for extension in file.nodes::<ExtensionDeclSyntax<'_>>() {
        if let Some((_, modifier)) = level_modifier(extension.modifiers()) {
            report.at(
                modifier.start_position(),
                "Prefer not to use extension access modifiers",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn the_level_is_reported() {
        let source = "@objc nonisolated public extension A {}\nnonisolated extension A {}\n";
        assert_eq!(positions("no_extension_access_modifier", source), [(1, 19)]);
    }
}
