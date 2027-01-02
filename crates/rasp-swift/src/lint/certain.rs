use super::file::File;
use super::trivia::{ends_line, has_newline};
use super::written::is_item;
use crate::characters::character_count;
use crate::syntax::{
    ConditionElementListSyntax, FunctionDeclSyntax, FunctionParameterClauseSyntax,
    FunctionSignatureSyntax, IfExprSyntax, InheritanceClauseSyntax, InitializerDeclSyntax,
    SequenceExprSyntax, Syntax, SyntaxCollection, SyntaxKind, TokenSyntax, WhileStmtSyntax,
};

const SHORTENED: [&str; 4] = ["Optional<", "Array<", "Dictionary<", "Void"];

struct Head<'f, 'a, 't> {
    file: &'f File<'a>,
    owner: Syntax<'t>,
    line: usize,
    start: usize,
    end: usize,
    room: usize,
}

pub fn keeps_brace(
    file: &File<'_>,
    previous: TokenSyntax<'_>,
    brace: TokenSyntax<'_>,
) -> Option<bool> {
    let settings = file.written.settings();
    if !settings.respects_existing_line_breaks || !file.written.is_plain() || !ends_line(brace) {
        return None;
    }
    let owner = brace.parent()?.parent()?;
    let first = owner
        .children()
        .filter(|part| part.kind() != SyntaxKind::AttributeList)
        .find_map(Syntax::first_token)?;
    let start = first.start_position();
    let line = file.line_start(start) + file.indentation(start).len();
    let head = Head {
        file,
        owner,
        line,
        start,
        end: previous.end_position_before_trailing_trivia(),
        room: file.written.room_at(line)?,
    };
    if !file
        .comments_between(line, brace.start_position())
        .is_empty()
    {
        return None;
    }
    if head.fits_on_its_line() || head.breaks_in_its_parameters() {
        return Some(false);
    }
    let is_kept = head.is_too_long_for_its_line()
        || head.breaks_after_its_parameters()
        || head.ends_in_a_deeper_line();
    is_kept.then_some(true)
}

impl<'t> Head<'_, '_, 't> {
    fn fits_on_its_line(&self) -> bool {
        let text = self.file.part(self.line..self.end);
        let is_whole = match self.owner.kind() {
            SyntaxKind::FunctionDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::ExtensionDecl => true,
            SyntaxKind::IfExpr | SyntaxKind::WhileStmt => self.is_a_statement(),
            _ => false,
        };
        is_whole && !text.contains('\n') && widest(text) + "} ".len() + " {".len() <= self.room
    }

    fn is_a_statement(&self) -> bool {
        self.owner
            .ancestors()
            .take_while(|node| !is_item(node))
            .all(|node| matches!(node.kind(), SyntaxKind::IfExpr | SyntaxKind::ExpressionStmt))
    }

    fn parameters(&self) -> Option<FunctionParameterClauseSyntax<'t>> {
        let owner = self.owner;
        let (signature, generics, constraints) = match owner.kind() {
            SyntaxKind::FunctionDecl => (
                FunctionDeclSyntax::SIGNATURE,
                FunctionDeclSyntax::GENERIC_PARAMETER_CLAUSE,
                FunctionDeclSyntax::GENERIC_WHERE_CLAUSE,
            ),
            SyntaxKind::InitializerDecl => (
                InitializerDeclSyntax::SIGNATURE,
                InitializerDeclSyntax::GENERIC_PARAMETER_CLAUSE,
                InitializerDeclSyntax::GENERIC_WHERE_CLAUSE,
            ),
            _ => return None,
        };
        let signature = owner.child(signature)?;
        let clause = signature
            .as_::<FunctionSignatureSyntax<'_>>()?
            .parameter_clause();
        let is_simple = owner.child(generics).is_none()
            && owner.child(constraints).is_none()
            && !clause.parameters().is_empty();
        is_simple.then_some(clause)
    }

    fn breaks_in_its_parameters(&self) -> bool {
        let Some(clause) = self.parameters() else {
            return false;
        };
        let close = clause.right_paren().start_position();
        let before = self.file.part(self.start..close);
        let after = self.file.part(close..self.end);
        let to_the_name = self.line..clause.left_paren().start_position();
        let to_the_name = self.file.part(to_the_name);
        let mut parameters = clause.parameters().iter();
        !to_the_name.contains('\n')
            && widest(to_the_name) + "(".len() <= self.room
            && !after.contains('\n')
            && widest(after) + " {".len() <= self.room
            && (parameters.any(|parameter| starts_a_line(*parameter))
                || !before.contains('\n') && narrowest(before) > self.room)
    }

    fn breaks_after_its_parameters(&self) -> bool {
        let Some(clause) = self.parameters() else {
            return false;
        };
        let settings = self.file.written.settings();
        let close = clause.right_paren().start_position();
        let text = self.file.part(self.start..self.end);
        !settings.prioritize_keeping_function_output_together
            && !self.file.part(self.line..self.end).contains('\n')
            && !self
                .file
                .part(clause.right_paren().end_position()..self.end)
                .contains(['(', '[', '<'])
            && widest(self.file.part(self.line..close)) + ")".len() <= self.room
            && narrowest(text) + " {".len() > self.room
    }

    fn is_too_long_for_its_line(&self) -> bool {
        let text = self.file.part(self.start..self.end);
        let breaks_only_deeper = match self.owner.kind() {
            SyntaxKind::IfExpr => self.is_a_statement() && has_a_logical_operator(text),
            SyntaxKind::WhileStmt => has_a_logical_operator(text),
            SyntaxKind::ClassDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::ProtocolDecl => {
                let has = |kind| self.owner.children().any(|part| part.kind() == kind);
                has(SyntaxKind::InheritanceClause) && !has(SyntaxKind::GenericWhereClause)
            }
            _ => false,
        };
        breaks_only_deeper
            && !text.contains(['\n', '(', '[', '{', '<', '"', '`'])
            && narrowest(text) + " {".len() > self.room
    }

    fn ends_in_a_deeper_line(&self) -> bool {
        let Some(last) = self.part_of_the_last_line() else {
            return false;
        };
        let text = self.file.part(last.start_position()..self.end);
        starts_a_line(last)
            && !text.contains('\n')
            && !(text.contains("Void") || text.ends_with("()"))
            && widest(text) + self.file.written.width_of_a_level() <= self.room
    }

    fn part_of_the_last_line(&self) -> Option<Syntax<'t>> {
        let owner = self.owner;
        match owner.kind() {
            SyntaxKind::IfExpr if self.is_a_statement() => {
                last_condition(owner.child(IfExprSyntax::CONDITIONS)?)
            }
            SyntaxKind::WhileStmt => last_condition(owner.child(WhileStmtSyntax::CONDITIONS)?),
            SyntaxKind::FunctionDecl => {
                if owner
                    .child(FunctionDeclSyntax::GENERIC_WHERE_CLAUSE)
                    .is_some()
                {
                    return None;
                }
                let settings = self.file.written.settings();
                let signature = owner.child(FunctionDeclSyntax::SIGNATURE)?;
                let effects = signature.child(FunctionSignatureSyntax::EFFECT_SPECIFIERS);
                let result = signature.child(FunctionSignatureSyntax::RETURN_CLAUSE);
                let parts = [result, effects].into_iter().flatten();
                parts
                    .filter(|_| !settings.prioritize_keeping_function_output_together)
                    .find(|part| starts_a_line(*part))
            }
            SyntaxKind::ClassDecl
            | SyntaxKind::StructDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::ProtocolDecl => {
                let has_constraints =
                    |part: &Syntax<'_>| part.kind() == SyntaxKind::GenericWhereClause;
                if owner.children().any(|part| has_constraints(&part)) {
                    return None;
                }
                let clause = owner
                    .children()
                    .find_map(Syntax::as_::<InheritanceClauseSyntax<'_>>)?;
                clause.inherited_types().iter().last().map(|last| *last)
            }
            _ => None,
        }
    }
}

fn last_condition(conditions: Syntax<'_>) -> Option<Syntax<'_>> {
    let conditions = conditions.as_::<ConditionElementListSyntax<'_>>()?;
    let last = conditions.iter().last()?;
    if conditions.iter().nth(1).is_some() && starts_a_line(*last) {
        return Some(*last);
    }
    let parts = last.condition().as_::<SequenceExprSyntax<'_>>()?.elements();
    let last = parts.iter().filter(|part| starts_a_line(**part)).last()?;
    let is_logical = last
        .first_token()
        .is_some_and(|first| matches!(first.text(), "&&" | "||"));
    (is_logical && last.kind() == SyntaxKind::BinaryOperatorExpr).then_some(*last)
}

fn has_a_logical_operator(text: &str) -> bool {
    text.contains(" && ") || text.contains(" || ")
}

fn starts_a_line(part: Syntax<'_>) -> bool {
    part.first_token()
        .is_some_and(|first| has_newline(first.leading_trivia()))
}

fn widest(text: &str) -> usize {
    let mut letters = text.chars().peekable();
    let mut before = ' ';
    let mut added = 0;
    while let Some(letter) = letters.next() {
        let is_open = letters.peek().is_some_and(|next| !next.is_whitespace());
        added += match letter {
            ',' | ':' => usize::from(is_open),
            '.' | '(' | ')' | '_' | '"' | '@' => 0,
            '-' if before == ' ' && letters.peek() == Some(&'>') => 0,
            '>' if before == '-' && !is_open => 0,
            _ if letter.is_ascii_punctuation() => 2,
            _ => 0,
        };
        before = letter;
    }
    character_count(text) + added
}

fn narrowest(text: &str) -> usize {
    if SHORTENED.iter().any(|name| text.contains(name)) {
        return 0;
    }
    let mut words = text.split(' ').filter(|word| !word.is_empty());
    let Some(mut before) = words.next() else {
        return 0;
    };
    let mut width = character_count(before);
    for word in words {
        let has_space = before.ends_with([',', ':'])
            || [before, word].iter().any(|word| word.chars().all(is_sign))
            || before.ends_with(is_part) && word.starts_with(is_part);
        width += character_count(word) + usize::from(has_space && !word.starts_with(':'));
        before = word;
    }
    width
}

const fn is_sign(letter: char) -> bool {
    matches!(letter, '-' | '>' | '=' | '&' | '|')
}

fn is_part(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::{keeps_brace, narrowest, widest};
    use crate::format::config::Configuration;
    use crate::format::format;
    use crate::lint::with_file;
    use crate::lint::written::Formatter;
    use crate::syntax::TokenSyntax;

    #[test]
    fn a_certain_answer_is_the_one_of_the_formatter() {
        let settings = Arc::new(Configuration {
            line_length: 40,
            ..Configuration::default()
        });
        let find = || Arc::clone(&settings);
        let formatter = Formatter::new(&find);
        for (head, expected) in [
            ("func a(b: Int) -> Int", Some(false)),
            ("if a && b", Some(false)),
            ("func a(bbbbbbbb: Int, cccccccccccc: Int)", Some(true)),
            ("func a(bbbbbbbbbbbb: Int, cccccccccccc: Int)", Some(false)),
            ("func a(\n  b: Int\n) -> Int", Some(false)),
            ("func a(bbbbbbbbbbbbb: Int) -> Cccccccccc", Some(true)),
            ("func a(bbbbbbbbbbbbb: Int)\n  -> Cccccccccc", Some(true)),
            ("class Aaaaaaaaaaaaaaaaaaaaa: Bbbbbbbbbbbb", Some(true)),
            ("class Aaaaaaaaaaaaaaaaaaaaa:\n  Bbbbbbbbbbbb", Some(true)),
            ("if aaaaaaaaaaaaaaaaaa && bbbbbbbbbbbbbbbb", Some(true)),
            ("if aaaaaaaaaaaaaaaaaa\n  && bbbbbbbbbbbbbbbb", Some(true)),
            ("if let a = b,\n  let c = d", Some(true)),
            ("func a(b: Int) -> (ccccccc: Int, ddd: Int)", None),
            ("if aaaaaaaaaaaaaaa(bbbbbbbbbb, ccccccccc)", None),
        ] {
            let body = if head.starts_with("class") {
                "let a = 1"
            } else {
                "a()"
            };
            let source = format!("{head}\n{{\n  {body}\n}}\n");
            let answer = with_file(Path::new("a.swift"), &source, &formatter, |file| {
                let is_brace = |pair: &&[TokenSyntax<'_>]| pair[1].text() == "{";
                let pair = file.tokens.windows(2).rfind(is_brace).unwrap();
                keeps_brace(file, pair[0], pair[1])
            });
            assert_eq!(answer.unwrap(), expected, "{source}");
            if let Some(is_kept) = expected {
                let written = format(&source, &settings).unwrap();
                assert_eq!(written.contains("\n{\n"), is_kept, "{written}");
            }
        }
    }

    #[test]
    fn a_width_has_room_for_what_the_formatter_adds_and_takes_away() {
        for (text, written) in [
            ("func a(b:Int,c:[Int:Int])", "func a(b: Int, c: [Int: Int])"),
            ("func a( b : Int )", "func a(b: Int)"),
            ("if a+b==c", "if a + b == c"),
            ("func a(b: Optional<Int>)", "func a(b: Int?)"),
        ] {
            assert!(widest(text) >= written.len(), "{text}");
            assert!(narrowest(text) <= written.len(), "{text}");
        }
        assert_eq!(narrowest("func a(b: Int, c: Int) -> D"), 27);
    }
}
