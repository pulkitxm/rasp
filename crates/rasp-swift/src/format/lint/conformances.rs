use super::{Report, is_inside};
use crate::lint::attributes::attribute_name;
use crate::lint::file::File;
use crate::syntax::{AttributeSyntax, SyntaxKind};

pub fn avoid_retroactive_conformances(file: &File<'_>, report: &mut Report) {
    for attribute in file.nodes::<AttributeSyntax<'_>>() {
        if attribute_name(attribute) == Some("retroactive")
            && !is_inside(*attribute, &[SyntaxKind::Attribute])
        {
            report.at(
                attribute.start_position(),
                "do not declare retroactive conformances",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::format::lint::testing::assert_found;

    #[test]
    fn a_retroactive_conformance_is_found() {
        let source =
            "extension Int: @retroactive Identifiable {}\nextension Int: @unchecked Sendable {}\n";
        assert_found(
            "AvoidRetroactiveConformances",
            source,
            &[(1, 16, "do not declare retroactive conformances")],
        );
    }
}
