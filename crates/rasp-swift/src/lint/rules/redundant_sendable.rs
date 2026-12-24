use std::ops::Range;

use super::Rule;
use crate::lint::attributes::{attribute_name, attributes};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ActorDeclSyntax, AttributeListSyntax, ClassDeclSyntax, EnumDeclSyntax, IdentifierTypeSyntax,
    InheritanceClauseSyntax, InheritedTypeSyntax, StructDeclSyntax, SyntaxCollection, TokenSyntax,
    trivia_text,
};

pub const RULE: Rule = Rule::warning("redundant_sendable", check);

const REASON: &str = "Sendable conformance is redundant on an actor-isolated type";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut actors = options.strings("global_actors").unwrap_or_default();
    actors.push("MainActor".to_owned());
    let is_isolated = |list: AttributeListSyntax<'_>| {
        attributes(list)
            .filter_map(attribute_name)
            .any(|name| actors.iter().any(|actor| actor == name))
    };
    for actor in file.nodes::<ActorDeclSyntax<'_>>() {
        check_clause(
            file,
            actor.name(),
            actor.inheritance_clause(),
            false,
            report,
        );
    }
    for class in file.nodes::<ClassDeclSyntax<'_>>() {
        if is_isolated(class.attributes()) {
            check_clause(file, class.name(), class.inheritance_clause(), true, report);
        }
    }
    for enum_ in file.nodes::<EnumDeclSyntax<'_>>() {
        if is_isolated(enum_.attributes()) {
            check_clause(
                file,
                enum_.name(),
                enum_.inheritance_clause(),
                false,
                report,
            );
        }
    }
    for struct_ in file.nodes::<StructDeclSyntax<'_>>() {
        if is_isolated(struct_.attributes()) {
            check_clause(
                file,
                struct_.name(),
                struct_.inheritance_clause(),
                false,
                report,
            );
        }
    }
}

fn check_clause(
    file: &File<'_>,
    name: TokenSyntax<'_>,
    clause: Option<InheritanceClauseSyntax<'_>>,
    is_class: bool,
    report: &mut Report<'_, '_>,
) {
    let Some(clause) = clause else {
        return;
    };
    let inherited: Vec<_> = clause.inherited_types().iter().collect();
    if !inherited.iter().any(|type_| is_sendable(*type_)) {
        return;
    }
    let position = name.start_position();
    report.at(position, REASON);
    if is_class && !inherited.iter().all(|type_| is_sendable(*type_)) {
        return;
    }
    let edits = edits(clause, &inherited);
    let loses_comment =
        |range: &Range<usize>| !file.comments_between(range.start, range.end).is_empty();
    if !edits.iter().any(|(range, _)| loses_comment(range)) {
        for (range, text) in edits {
            report.edit(position, range, text);
        }
    }
}

fn edits(
    clause: InheritanceClauseSyntax<'_>,
    inherited: &[InheritedTypeSyntax<'_>],
) -> Vec<(Range<usize>, String)> {
    let mut kept = inherited.iter().enumerate();
    let Some((last_kept, kept)) = kept.rfind(|(_, type_)| !is_sendable(**type_)) else {
        let start = clause.previous_token().map_or(clause.position(), |token| {
            token.end_position_before_trailing_trivia()
        });
        let end = clause.end_position_before_trailing_trivia();
        return vec![(start..end, String::new())];
    };
    let mut edits: Vec<_> = inherited
        .iter()
        .take(last_kept)
        .filter(|type_| is_sendable(**type_))
        .map(|type_| (type_.position()..type_.end_position(), String::new()))
        .collect();
    if last_kept + 1 < inherited.len() {
        let start = kept.type_().end_position_before_trailing_trivia();
        let space = trivia_text(kept.trailing_trivia());
        edits.push((start..clause.end_position(), space));
    }
    edits
}

fn is_sendable(inherited: InheritedTypeSyntax<'_>) -> bool {
    inherited
        .type_()
        .as_::<IdentifierTypeSyntax<'_>>()
        .is_some_and(|type_| type_.name().text() == "Sendable")
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "redundant_sendable";

    #[test]
    fn reads_the_global_actors() {
        let source = "@DB enum A: Sendable {}\n@MainActor struct B: Sendable {}";
        assert_eq!(positions(RULE, source), [(2, 19)]);
        let options = "{global_actors: [DB]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 10), (2, 19)]);
    }

    #[test]
    fn fixes_every_place_in_the_clause() {
        for (source, expected) in [
            ("actor A: Sendable {}\n", "actor A {}\n"),
            (
                "actor A<T>: Sendable where T: B {}\n",
                "actor A<T> where T: B {}\n",
            ),
            (
                "actor A: Sendable, B, Sendable, C {}\n",
                "actor A: B, C {}\n",
            ),
            ("actor A: B, Sendable {}\n", "actor A: B {}\n"),
        ] {
            assert_eq!(fixed(RULE, source), expected);
        }
    }

    #[test]
    fn fix_keeps_comments() {
        let source = "actor A: B, // why\n    Sendable {}\n";
        assert_eq!(positions(RULE, source), [(1, 7)]);
        assert_eq!(fixed(RULE, source), source);
    }

    #[test]
    fn keeps_a_class_that_has_another_inherited_type() {
        let source = "@MainActor final class C: Base, Sendable {}";
        assert_eq!(fixed("redundant_sendable", source), source);
        assert_eq!(
            fixed(
                "redundant_sendable",
                "@MainActor final class C: Sendable {}"
            ),
            "@MainActor final class C {}"
        );
    }
}
