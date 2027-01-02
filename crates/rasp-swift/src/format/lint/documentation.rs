use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, TextMergeStream};

use super::{Report, is_inside};
use crate::format::doc_comment::DocumentationCommentText;
use crate::lint::file::File;
use crate::syntax::{
    AssociatedTypeDeclSyntax, ClassDeclSyntax, DeinitializerDeclSyntax, EnumDeclSyntax,
    FunctionDeclSyntax, FunctionSignatureSyntax, IdentifierTypeSyntax, InitializerDeclSyntax,
    Keyword, ProtocolDeclSyntax, StructDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxNode, TypeAliasDeclSyntax, VariableDeclSyntax,
};

#[derive(Default)]
struct Paragraph {
    first: Option<String>,
    leading: Vec<String>,
    text: String,
    places: Vec<usize>,
}

enum Block {
    Paragraph(Paragraph),
    Bullets(Vec<Self>),
    Item(Vec<Self>),
    Other,
}

impl Paragraph {
    fn count(&mut self) -> usize {
        if self.places.is_empty() {
            self.places.push(0);
        }
        self.places.last_mut().map_or(0, |place| {
            *place += 1;
            *place - 1
        })
    }

    fn add(&mut self, event: &Event<'_>) {
        if matches!(event, Event::End(_)) {
            _ = self.places.pop();
            return;
        }
        let place = self.count();
        match event {
            Event::Start(_) => self.places.push(0),
            Event::Text(text) => {
                if place == 0 {
                    self.leading.push(text.to_string());
                    if self.places.len() == 1 {
                        self.first = Some(text.to_string());
                    }
                }
                self.text.push_str(text);
            }
            Event::SoftBreak => self.text.push(' '),
            Event::HardBreak => self.text.push('\n'),
            Event::InlineHtml(html) => self.text.push_str(html),
            _ => {}
        }
    }

    fn field(&self, label: &str) -> Option<&str> {
        self.leading
            .iter()
            .rev()
            .find_map(|text| field_name(text, label))
    }
}

fn field_name<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    let (start, rest) = text.split_at_checked(label.len())?;
    let (name, description) = rest.trim_start_matches(':').split_once(':')?;
    let name = name.trim();
    let is_field = start.eq_ignore_ascii_case(label) && !name.is_empty() && !description.is_empty();
    is_field.then_some(name)
}

const fn is_inline(tag: &Tag<'_>) -> bool {
    matches!(
        tag,
        Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }
    )
}

const fn ends_inline(tag: TagEnd) -> bool {
    matches!(
        tag,
        TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image
    )
}

fn blocks<'a>(events: &mut dyn Iterator<Item = Event<'a>>) -> Vec<Block> {
    let mut found = Vec::new();
    let mut open: Option<Paragraph> = None;
    while let Some(event) = events.next() {
        let is_part = match &event {
            Event::Start(tag) => is_inline(tag),
            Event::End(tag) => ends_inline(*tag),
            Event::Html(_) | Event::Rule => false,
            _ => true,
        };
        if is_part {
            open.get_or_insert_default().add(&event);
            continue;
        }
        found.extend(open.take().map(Block::Paragraph));
        match event {
            Event::End(_) => return found,
            Event::Start(Tag::Paragraph) => found.extend(blocks(events)),
            Event::Start(Tag::List(None)) => found.push(Block::Bullets(blocks(events))),
            Event::Start(Tag::Item) => found.push(Block::Item(blocks(events))),
            Event::Start(_) => {
                drop(blocks(events));
                found.push(Block::Other);
            }
            _ => found.push(Block::Other),
        }
    }
    found.extend(open.map(Block::Paragraph));
    found
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Outline,
    Separated,
    Mixed,
}

#[derive(Default)]
struct Documentation {
    summary: Option<String>,
    parameters: Vec<String>,
    layout: Option<Layout>,
    has_returns: bool,
    has_throws: bool,
}

fn first_paragraph(item: &[Block]) -> Option<&Paragraph> {
    match item.first() {
        Some(Block::Paragraph(paragraph)) => Some(paragraph),
        _ => None,
    }
}

fn items(list: &[Block]) -> impl Iterator<Item = &[Block]> {
    list.iter().filter_map(|item| match item {
        Block::Item(blocks) => Some(blocks.as_slice()),
        _ => None,
    })
}

fn is_outline(item: &[Block]) -> bool {
    first_paragraph(item)
        .and_then(|paragraph| paragraph.first.as_deref())
        .is_some_and(|text| text.trim().eq_ignore_ascii_case("parameters:"))
}

impl Documentation {
    fn of(node: Syntax<'_>) -> Option<Self> {
        let text = DocumentationCommentText::extracted_from(node.leading_trivia())?.text;
        let options =
            Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
        let blocks = blocks(&mut TextMergeStream::new(Parser::new_ext(&text, options)));
        let mut documentation = Self {
            summary: first_paragraph(&blocks).map(|paragraph| paragraph.text.clone()),
            ..Self::default()
        };
        for block in &blocks {
            if let Block::Bullets(list) = block {
                documentation.read(list);
            }
        }
        Some(documentation)
    }

    fn read(&mut self, list: &[Block]) {
        for item in items(list).filter(|item| is_outline(item)) {
            for block in item.iter().skip(1) {
                let Block::Bullets(parameters) = block else {
                    continue;
                };
                let names = items(parameters)
                    .filter_map(|item| first_paragraph(item)?.field("").map(ToOwned::to_owned));
                for name in names {
                    self.parameters.push(name);
                    self.layout = Some(Layout::Outline);
                }
            }
        }
        for item in items(list).filter(|item| !is_outline(item)) {
            let Some(paragraph) = first_paragraph(item) else {
                continue;
            };
            if let Some(name) = paragraph.field("parameter ") {
                self.parameters.push(name.to_owned());
                self.layout = match self.layout {
                    None => Some(Layout::Separated),
                    Some(Layout::Outline) => Some(Layout::Mixed),
                    known => known,
                };
                continue;
            }
            match paragraph.field("") {
                Some(name) if name.eq_ignore_ascii_case("returns") => self.has_returns = true,
                Some(name) if name.eq_ignore_ascii_case("throws") => self.has_throws = true,
                _ => {}
            }
        }
    }
}

const WITHOUT_CHILDREN: [SyntaxKind; 8] = [
    SyntaxKind::AssociatedTypeDecl,
    SyntaxKind::DeinitializerDecl,
    SyntaxKind::FunctionDecl,
    SyntaxKind::InitializerDecl,
    SyntaxKind::ProtocolDecl,
    SyntaxKind::SubscriptDecl,
    SyntaxKind::TypeAliasDecl,
    SyntaxKind::VariableDecl,
];

fn sentences(text: &str) -> (Vec<String>, &str) {
    let mut parts: Vec<&str> = text.split(". ").collect();
    let last = parts.pop().unwrap_or_default();
    let mut sentences: Vec<String> = parts.iter().map(|part| format!("{part}.")).collect();
    if last.ends_with('.') {
        sentences.push(last.to_owned());
        return (sentences, "");
    }
    (sentences, last)
}

macro_rules! nodes {
    ($file:expr, $($kind:ident),+) => {
        std::iter::empty()$(.chain($file.nodes::<$kind<'_>>().map(SyntaxNode::syntax)))+
    };
}

pub fn begin_documentation_comment_with_one_line_summary(file: &File<'_>, report: &mut Report) {
    let declarations = nodes!(
        file,
        AssociatedTypeDeclSyntax,
        ClassDeclSyntax,
        DeinitializerDeclSyntax,
        EnumDeclSyntax,
        FunctionDeclSyntax,
        InitializerDeclSyntax,
        ProtocolDeclSyntax,
        StructDeclSyntax,
        SubscriptDeclSyntax,
        TypeAliasDeclSyntax,
        VariableDeclSyntax
    );
    for node in declarations.filter(|node| !is_inside(*node, &WITHOUT_CHILDREN)) {
        let Some(summary) = Documentation::of(node).and_then(|comment| comment.summary) else {
            continue;
        };
        let (sentences, trailing) = sentences(summary.trim());
        let position = node.start_position();
        if let [first, _, ..] = sentences.as_slice() {
            report.at(
                position,
                format!("add a blank comment line after this sentence: \"{first}\""),
            );
        }
        let is_open = sentences.is_empty() || (sentences.len() > 1 && !trailing.is_empty());
        if is_open {
            report.at(
                position,
                format!("terminate this sentence with a period: \"{trailing}\""),
            );
        }
    }
}

fn validate(
    node: Syntax<'_>,
    name: &str,
    signature: FunctionSignatureSyntax<'_>,
    report: &mut Report,
) {
    if is_inside(
        node,
        &[SyntaxKind::FunctionDecl, SyntaxKind::InitializerDecl],
    ) {
        return;
    }
    let Some(comment) = Documentation::of(node).filter(|comment| !comment.parameters.is_empty())
    else {
        return;
    };
    let start = node.start_position();
    let throws = signature
        .effect_specifiers()
        .and_then(|effects| effects.throws_clause())
        .map(|clause| clause.throws_specifier());
    match throws {
        None if comment.has_throws => report.at(
            start,
            format!("remove the 'Throws:' sections of '{name}'; it does not throw any errors"),
        ),
        Some(keyword) if keyword.is_keyword(Keyword::Throws) && !comment.has_throws => report.at(
            keyword.start_position(),
            format!("add a 'Throws:' section to document the errors thrown by '{name}'"),
        ),
        _ => {}
    }
    let returns = signature
        .return_clause()
        .filter(|_| node.kind() == SyntaxKind::FunctionDecl);
    let is_never = returns
        .and_then(|clause| clause.type_().as_::<IdentifierTypeSyntax<'_>>())
        .is_some_and(|name| name.name().text() == "Never");
    match returns {
        None if comment.has_returns => report.at(
            start,
            format!("remove the 'Returns:' section of '{name}'; it does not return a value"),
        ),
        Some(clause) if !comment.has_returns && !is_never => report.at(
            clause.start_position(),
            format!("add a 'Returns:' section to document the return value of '{name}'"),
        ),
        _ => {}
    }
    let parameters: Vec<&str> = signature
        .parameter_clause()
        .parameters()
        .iter()
        .map(|parameter| {
            let name = parameter.second_name();
            name.unwrap_or_else(|| parameter.first_name()).text()
        })
        .collect();
    if comment.layout != Some(Layout::Separated) && parameters.len() == 1 {
        report.at(
            start,
            "replace the plural 'Parameters:' section with a singular inline 'Parameter' section",
        );
    } else if comment.layout != Some(Layout::Outline) && parameters.len() > 1 {
        report.at(
            start,
            "replace the singular inline 'Parameter' section with a plural 'Parameters:' section that has the parameters nested inside it",
        );
    } else if comment.parameters != parameters {
        report.at(
            start,
            format!(
                "change the parameters of the documentation of '{name}' to match its parameters"
            ),
        );
    }
}

pub fn validate_documentation_comments(file: &File<'_>, report: &mut Report) {
    for node in file.nodes::<FunctionDeclSyntax<'_>>() {
        validate(node.syntax(), node.name().text(), node.signature(), report);
    }
    for node in file.nodes::<InitializerDeclSyntax<'_>>() {
        validate(node.syntax(), "init", node.signature(), report);
    }
}

#[cfg(test)]
mod tests {
    use super::sentences;
    use crate::format::lint::testing::{assert_found, findings};

    fn messages(rule: &str, source: &str) -> Vec<String> {
        findings(rule, source)
            .into_iter()
            .map(|(_, _, message)| message)
            .collect()
    }

    #[test]
    fn a_summary_is_one_sentence_with_a_period() {
        let source = "/// Paints it.\nfunc a() {}\n\n/// Paints it\nfunc b() {}\n\n/// Paints it. And\n/// dries it.\n///\n/// More. Text\nfunc c() {}\n\n/// Paints `it. All`. And dries\nstruct D {\n  /// Nothing\n  let e = 1\n}\n\n// No documentation\nfunc f() {}\n";
        assert_found(
            "BeginDocumentationCommentWithOneLineSummary",
            source,
            &[
                (5, 1, "terminate this sentence with a period: \"Paints it\""),
                (
                    11,
                    1,
                    "add a blank comment line after this sentence: \"Paints it.\"",
                ),
                (16, 3, "terminate this sentence with a period: \"Nothing\""),
            ],
        );
    }

    #[test]
    fn sentences_end_with_a_period_and_a_space() {
        assert_eq!(sentences("a"), (vec![], "a"));
        assert_eq!(sentences("a."), (vec!["a.".to_owned()], ""));
        assert_eq!(sentences("a. b"), (vec!["a.".to_owned()], "b"));
        assert_eq!(
            sentences("a. b."),
            (vec!["a.".to_owned(), "b.".to_owned()], "")
        );
    }

    #[test]
    fn the_documentation_of_a_function_matches_its_signature() {
        let rule = "ValidateDocumentationComments";
        let source = "/// Paints.\n///\n/// - Parameters:\n///   - wall: A wall.\n///   - color: A color.\n/// - Returns: The wall.\n/// - Throws: An error.\nfunc paint(wall: Int, with color: Int) throws -> Int {}\n";
        assert!(messages(rule, source).is_empty());
        let undocumented = source
            .replace("/// - Returns: The wall.\n", "")
            .replace("/// - Throws: An error.\n", "");
        assert_eq!(
            messages(rule, &undocumented),
            [
                "add a 'Throws:' section to document the errors thrown by 'paint'",
                "add a 'Returns:' section to document the return value of 'paint'"
            ]
        );
        assert_eq!(
            messages(rule, &source.replace(" throws -> Int", "")),
            [
                "remove the 'Returns:' section of 'paint'; it does not return a value",
                "remove the 'Throws:' sections of 'paint'; it does not throw any errors"
            ]
        );
        assert_eq!(
            messages(rule, &source.replace("- wall:", "- house:")),
            ["change the parameters of the documentation of 'paint' to match its parameters"]
        );
        assert!(
            messages(
                rule,
                "/// Paints.\nfunc paint(wall: Int) throws -> Int {}\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn one_parameter_is_inline_and_several_are_nested() {
        let rule = "ValidateDocumentationComments";
        let source = "/// - Parameter wall: A wall.\nfunc paint(wall: Int) {}\n";
        assert!(messages(rule, source).is_empty());
        assert_eq!(
            messages(
                rule,
                "/// - Parameters:\n///   - wall: A wall.\nfunc paint(wall: Int) {}\n"
            ),
            ["replace the plural 'Parameters:' section with a singular inline 'Parameter' section"]
        );
        let source = "/// - Parameter wall: A wall.\n/// - Parameter color: A color.\nfunc paint(wall: Int, color: Int) {}\n";
        assert_eq!(
            messages(rule, source),
            [
                "replace the singular inline 'Parameter' section with a plural 'Parameters:' section that has the parameters nested inside it"
            ]
        );
    }
}
