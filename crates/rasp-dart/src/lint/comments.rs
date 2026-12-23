use std::collections::{HashMap, VecDeque};
use std::ops::Range;

use crate::ast::{Ast, Node, NodeId};
use crate::scanner::position;
use crate::token::{Comment, TokenId};

#[derive(Debug)]
pub(super) struct Doc {
    pub(super) comments: Vec<Comment>,
    pub(super) is_block: bool,
}

pub(super) fn is_block(text: &str) -> bool {
    text.starts_with("/**")
}

pub(super) fn find(ast: &Ast, token: TokenId) -> Option<Doc> {
    let all = ast.comments_before(token);
    let mut start = None;
    let mut in_lines = false;
    for (index, comment) in all.iter().enumerate() {
        let text = ast.comment_text(comment);
        if text.starts_with("///") {
            if !in_lines {
                start = Some(index);
                in_lines = true;
            }
        } else if is_block(text) {
            start = Some(index);
            in_lines = false;
        }
    }
    let start = start?;
    if !in_lines {
        return Some(Doc {
            comments: vec![all[start]],
            is_block: true,
        });
    }
    Some(Doc {
        comments: all[start..]
            .iter()
            .filter(|comment| ast.comment_text(comment).starts_with("///"))
            .copied()
            .collect(),
        is_block: false,
    })
}

fn after_metadata(ast: &Ast, node: NodeId) -> TokenId {
    let metadata = ast.list(ast.metadata(node));
    metadata.last().map_or_else(
        || ast.begin(node),
        |&annotation| ast.next(ast.end(annotation)),
    )
}

fn documents(ast: &Ast, node: NodeId) -> bool {
    match ast.node(node) {
        Node::LibraryDirective(_)
        | Node::ImportDirective(_)
        | Node::ExportDirective(_)
        | Node::PartDirective(_)
        | Node::PartOfDirective(_)
        | Node::ClassDeclaration(_)
        | Node::ClassTypeAlias(_)
        | Node::MixinDeclaration(_)
        | Node::EnumDeclaration(_)
        | Node::ExtensionDeclaration(_)
        | Node::ExtensionTypeDeclaration(_)
        | Node::EnumConstantDeclaration(_)
        | Node::FunctionTypeAlias(_)
        | Node::GenericTypeAlias(_)
        | Node::TopLevelVariableDeclaration(_)
        | Node::FieldDeclaration(_)
        | Node::MethodDeclaration(_)
        | Node::ConstructorDeclaration(_)
        | Node::PrimaryConstructorBody(_)
        | Node::RegularFormalParameter(_)
        | Node::FieldFormalParameter(_)
        | Node::TypeParameter(_) => true,
        Node::FunctionDeclaration(_) => ast.parent(node).is_none_or(|parent| {
            !matches!(ast.node(parent), Node::FunctionDeclarationStatement(_))
        }),
        _ => false,
    }
}

pub(super) fn attached(ast: &Ast, node: NodeId) -> Option<(Doc, TokenId)> {
    let begin = match ast.node(node) {
        Node::VariableDeclarationList(list) => {
            let parent = ast.parent(node)?;
            if !matches!(
                ast.node(parent),
                Node::VariableDeclarationStatement(_) | Node::ForPartsWithDeclarations(_)
            ) {
                return None;
            }
            ast.begin(*ast.list(list.variables).first()?)
        }
        _ if documents(ast, node) => after_metadata(ast, node),
        _ => return None,
    };
    let annotations = ast.list(ast.metadata(node)).iter().rev();
    std::iter::once(begin)
        .chain(annotations.map(|&annotation| ast.begin(annotation)))
        .find_map(|token| Some((find(ast, token)?, token)))
}

pub(super) fn of(ast: &Ast, node: NodeId) -> Option<Doc> {
    attached(ast, node).map(|(doc, _)| doc)
}

#[derive(Clone, Copy, Debug)]
struct Line {
    offset: usize,
    start: usize,
    end: usize,
}

const fn is_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

fn end_of_line(text: &[u8], start: usize) -> usize {
    let Some(length) = text[start..].iter().position(|&c| c == b'\n') else {
        return text.len();
    };
    let end = start + length;
    if length > 0 && text[end - 1] == b'\r' {
        end - 1
    } else {
        end
    }
}

fn block_lines(source: &[u8], comment: Comment) -> Vec<Line> {
    let base = comment.offset as usize;
    let text = &source[base..comment.end as usize];
    let body = text.len() - "*/".len();
    let mut end = end_of_line(text, 0);
    if end == text.len() {
        end = body;
    }
    let mut lines = vec![Line {
        offset: base,
        start: base,
        end: base + end,
    }];
    while end != body {
        let mut start = end + 1;
        while text.get(start).copied().is_some_and(is_whitespace) {
            start += 1;
        }
        if start >= text.len() {
            break;
        }
        end = end_of_line(text, start);
        let is_last = end == text.len();
        if is_last {
            end = body;
        }
        let whole = start;
        if text[start..].starts_with(b"* ") {
            start += 2;
        } else if end == start + 1 && text[start] == b'*' {
            start += 1;
        }
        if is_last && start >= end {
            break;
        }
        lines.push(Line {
            offset: base + whole,
            start: base + start,
            end: base + end,
        });
    }
    lines
}

fn lines(source: &[u8], doc: &Doc) -> Vec<Line> {
    if doc.is_block {
        return doc
            .comments
            .iter()
            .flat_map(|&comment| block_lines(source, comment))
            .collect();
    }
    doc.comments
        .iter()
        .map(|comment| {
            let offset = comment.offset as usize;
            let end = comment.end as usize;
            let slashes = offset + "///".len();
            let space = usize::from(source[slashes..end].first() == Some(&b' '));
            Line {
                offset,
                start: slashes + space,
                end,
            }
        })
        .collect()
}

fn indentation(content: &[u8]) -> usize {
    content.iter().take_while(|&&c| is_whitespace(c)).count()
}

fn fence(content: &[u8]) -> usize {
    content[indentation(content)..]
        .iter()
        .take_while(|&&c| c == b'`')
        .count()
}

#[derive(Debug, Default)]
struct Parts {
    text: Vec<Line>,
    unnamed_fences: Vec<Line>,
}

fn text_lines(source: &[u8], doc: &Doc) -> Parts {
    let mut parts = Parts::default();
    let mut after_blank = true;
    let mut fenced = None;
    let mut indented = false;
    for line in lines(source, doc) {
        let content = &source[line.start..line.end];
        if let Some(ticks) = fenced {
            if ticks == 3 && fence(content) >= ticks {
                fenced = None;
                after_blank = false;
            }
            continue;
        }
        if indented {
            if indentation(content) >= 4 {
                continue;
            }
            indented = false;
            after_blank = content.is_empty();
        }
        if after_blank && indentation(content) >= 4 {
            indented = true;
            continue;
        }
        let ticks = fence(content);
        if ticks >= 3 {
            fenced = Some(ticks);
            if content[indentation(content) + ticks..]
                .trim_ascii()
                .is_empty()
            {
                parts.unnamed_fences.push(line);
            }
            continue;
        }
        after_blank = content.is_empty() || (doc.is_block && content == b"/**");
        parts.text.push(line);
    }
    parts
}

pub(super) fn unnamed_fences(source: &str, doc: &Doc) -> Vec<(u32, u32)> {
    text_lines(source.as_bytes(), doc)
        .unnamed_fences
        .into_iter()
        .map(|line| (position(line.start), position(line.end)))
        .collect()
}

pub(super) fn doc_imports(source: &str, doc: &Doc) -> Vec<(u32, u32, String)> {
    const START: &str = "@docImport ";
    const KEYWORD: &str = "import ";
    text_lines(source.as_bytes(), doc)
        .text
        .into_iter()
        .filter_map(|line| {
            let content = &source[line.start..line.end];
            let import = content.trim_start().strip_prefix(START)?.trim_start();
            let quoted = import.strip_prefix('r').unwrap_or(import);
            let quote = quoted.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
            let uri = quoted[1..].split(quote).next()?;
            let offset = line.end - import.len() - KEYWORD.len();
            Some((position(offset), position(line.end), uri.to_owned()))
        })
        .collect()
}

const TAGS: &[&str] = &[
    "a",
    "abbr",
    "address",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "bdi",
    "bdo",
    "blockquote",
    "br",
    "button",
    "canvas",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "data",
    "datalist",
    "dd",
    "del",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "kbd",
    "keygen",
    "label",
    "legend",
    "li",
    "link",
    "main",
    "map",
    "mark",
    "meta",
    "meter",
    "nav",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "param",
    "pre",
    "progress",
    "q",
    "s",
    "samp",
    "script",
    "section",
    "select",
    "small",
    "source",
    "span",
    "strong",
    "style",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

fn length_until(text: &[u8], start: usize, end: &[u8]) -> Option<usize> {
    let rest = text.get(start..)?;
    rest.windows(end.len())
        .position(|window| window == end)
        .map(|at| start + at + end.len())
}

fn backtick_runs(line: &[u8]) -> HashMap<usize, VecDeque<usize>> {
    let mut runs = HashMap::<usize, VecDeque<usize>>::new();
    let mut start = 0;
    for run in line.chunk_by(|first, second| first == second) {
        if run.first() == Some(&b'`') {
            runs.entry(run.len()).or_default().push_back(start);
        }
        start += run.len();
    }
    runs
}

#[derive(Default)]
struct Search {
    from: usize,
    end: Option<Option<usize>>,
}

impl Search {
    fn end(&mut self, line: &[u8], start: usize, needle: &[u8]) -> Option<usize> {
        if let Some(end) = self.end
            && self.from <= start
            && end.is_none_or(|end| end >= start + needle.len())
        {
            return end;
        }
        let end = length_until(line, start, needle);
        self.from = start;
        self.end = Some(end);
        end
    }
}

#[derive(Default)]
struct Ahead {
    runs: Option<HashMap<usize, VecDeque<usize>>>,
    tag: Search,
    comment: Search,
    instruction: Search,
    bracket: Search,
}

impl Ahead {
    fn code_span(&mut self, line: &[u8], at: usize) -> usize {
        let rest = line.get(at..).unwrap_or_default();
        let ticks = rest.iter().take_while(|&&c| c == b'`').count();
        let runs = self.runs.get_or_insert_with(|| backtick_runs(line));
        let Some(starts) = runs.get_mut(&ticks) else {
            return ticks;
        };
        while starts.front().is_some_and(|&start| start < at + ticks) {
            _ = starts.pop_front();
        }
        starts.front().map_or(ticks, |&start| start + ticks - at)
    }

    fn angle(&mut self, line: &[u8], at: usize) -> Angle {
        let text = line.get(at..).unwrap_or_default();
        let length = |end: Option<usize>| end.map(|end| end - at);
        if text.starts_with(b"<!-->") || text.starts_with(b"<!--->") {
            return Angle::Skip(length_until(text, 4, b">").unwrap_or(1));
        }
        if text.starts_with(b"<!--") {
            let end = self.comment.end(line, at + 4, b"-->");
            return Angle::Skip(length(end).unwrap_or(1));
        }
        if text.starts_with(b"<?") {
            let end = self.instruction.end(line, at + 2, b"?>");
            return Angle::Skip(length(end).unwrap_or(1));
        }
        let start = 1 + usize::from(text.get(1) == Some(&b'/'));
        if !text.get(start).is_some_and(u8::is_ascii_alphabetic) {
            return Angle::Skip(1);
        }
        let Some(length) = length(self.tag.end(line, at + start, b">")) else {
            return Angle::Skip(1);
        };
        angle(text, start, length)
    }

    fn reference(&mut self, line: &[u8], at: usize) -> Option<usize> {
        if at > 0 && line.get(at - 1) == Some(&b']') {
            return None;
        }
        let end = self.bracket.end(line, at + 1, b"]")?;
        (!matches!(line.get(end), Some(b'[' | b'('))).then_some(end)
    }
}

fn is_autolink(text: &[u8]) -> Option<usize> {
    let scheme = text[1..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
        .count();
    if !(2..=32).contains(&scheme) || !text[1].is_ascii_alphabetic() {
        return None;
    }
    if text.get(scheme + 1) != Some(&b':') {
        return None;
    }
    let rest = &text[scheme + 2..];
    let length = rest
        .iter()
        .position(|&c| c.is_ascii_whitespace() || matches!(c, b'<' | b'>'))?;
    (rest[length] == b'>').then_some(scheme + 2 + length + 1)
}

enum Angle {
    Skip(usize),
    Tag(usize),
}

fn angle(text: &[u8], start: usize, length: usize) -> Angle {
    if let Some(length) = is_autolink(text) {
        return Angle::Skip(length);
    }
    let name: String = text[start..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase() as char)
        .collect();
    let after = &text[start + name.len()..];
    let ends = matches!(after, [b' ' | b'\t' | b'>' | b'\r', ..] | [b'/', b'>', ..]);
    let known = TAGS.contains(&name.as_str());
    if known && ends {
        Angle::Skip(length)
    } else {
        Angle::Tag(length)
    }
}

pub(super) fn references(source: &str, doc: &Doc) -> Vec<(u32, u32)> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    for line in text_lines(bytes, doc).text {
        let text = &bytes[line.offset..line.end];
        let mut ahead = Ahead::default();
        let mut at = 0;
        while at < text.len() {
            at = match text[at] {
                b'\\' => at + 2,
                b'`' => at + ahead.code_span(text, at),
                b'[' => match ahead.reference(text, at) {
                    Some(end) => {
                        let start = line.offset + at + 1;
                        let end_of_name = text[at..end]
                            .iter()
                            .position(|&c| c == b']')
                            .map_or(end, |length| at + length);
                        found.push((position(start), position(line.offset + end_of_name)));
                        end
                    }
                    None => at + 1,
                },
                _ => at + 1,
            };
        }
    }
    found
}

pub(super) fn html_tags(source: &str, doc: &Doc) -> Vec<(u32, u32)> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    for line in text_lines(bytes, doc).text {
        let text = &bytes[line.offset..line.end];
        let mut ahead = Ahead::default();
        let mut at = 0;
        while at < text.len() {
            at = match text[at] {
                b'\\' => at + 2,
                b'`' => at + ahead.code_span(text, at),
                b'[' => ahead.reference(text, at).unwrap_or(at + 1),
                b'<' => match ahead.angle(text, at) {
                    Angle::Skip(length) => at + length,
                    Angle::Tag(length) => {
                        found.push((line.offset + at, line.offset + at + length));
                        at + length
                    }
                },
                _ => at + 1,
            };
        }
    }
    found
        .into_iter()
        .map(|(start, end)| (position(start), position(end)))
        .collect()
}

pub(super) fn references_to(source: &str, doc: &Doc, name: &str) -> Vec<Range<u32>> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    for line in text_lines(bytes, doc).text {
        let text = &bytes[line.offset..line.end];
        let mut ahead = Ahead::default();
        let mut at = 0;
        while at < text.len() {
            at = match text[at] {
                b'\\' => at + 2,
                b'`' => at + ahead.code_span(text, at),
                b'[' => {
                    let end = ahead.reference(text, at);
                    let inner = end.map_or(&[][..], |end| &text[at + 1..end - 1]);
                    let blank = inner.len() - inner.trim_ascii_start().len();
                    let inner = inner[blank..].trim_ascii_end();
                    let first = inner.split(|&c| c == b'.').next().unwrap_or_default();
                    if first == name.as_bytes() {
                        let start = line.offset + at + 1 + blank;
                        found.push(position(start)..position(start + name.len()));
                    }
                    end.unwrap_or(at + 1)
                }
                _ => at + 1,
            };
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::token::CommentKind;

    fn within<T: Send + 'static>(
        seconds: u64,
        line: &str,
        search: impl FnOnce(&str, &Doc) -> T + Send + 'static,
    ) -> T {
        let source = format!("/// {line}");
        let comment = Comment {
            kind: CommentKind::SingleLine,
            offset: 0,
            end: u32::try_from(source.len()).unwrap(),
        };
        let (send, receive) = std::sync::mpsc::channel();
        _ = std::thread::spawn(move || {
            let doc = Doc {
                comments: vec![comment],
                is_block: false,
            };
            send.send(search(&source, &doc))
        });
        receive
            .recv_timeout(std::time::Duration::from_secs(seconds))
            .unwrap()
    }

    fn tags_within(seconds: u64, line: &str) -> Vec<String> {
        within(seconds, line, |source, doc| {
            html_tags(source, doc)
                .into_iter()
                .map(|(start, end)| source[start as usize..end as usize].to_owned())
                .collect()
        })
    }

    #[test]
    fn references_take_linear_time() {
        let runs: String = (1..=4_000).map(|n| "`".repeat(n) + "x").collect();
        for line in [runs + " [a]", "[".repeat(200_000) + "a]"] {
            let found = within(30, &line, |source, doc| {
                (
                    references(source, doc).len(),
                    references_to(source, doc, "a").len(),
                )
            });
            assert_eq!(found.0, 1);
        }
    }

    #[test]
    fn code_spans_of_many_lengths_take_linear_time() {
        let runs: String = (1..=4_000).map(|n| "`".repeat(n) + "x").collect();
        assert_eq!(tags_within(30, &(runs + " <end>")), ["<end>"]);
    }

    #[test]
    fn a_code_span_ends_at_the_next_run_of_the_same_length() {
        for (line, tags) in [
            ("`<a1>` <a2>", &["<a2>"][..]),
            ("``<a1>` <a2>`` <a3>", &["<a3>"]),
            ("` <a1> `` <a2> ` <a3>", &["<a3>"]),
            ("`` <a1> ` <a2>", &["<a1>", "<a2>"]),
            ("\\``<a1>` <a2>", &["<a2>"]),
            ("`x` ``<a1>`` `<a2>` <a3> ``` <a4>", &["<a3>", "<a4>"]),
        ] {
            assert_eq!(tags_within(30, line), tags, "{line}");
        }
    }

    #[test]
    fn openings_that_are_never_closed_take_linear_time() {
        for opening in ["<a", "<!--", "<?", "["] {
            let line = opening.repeat(200_000);
            assert!(tags_within(30, &line).is_empty(), "{opening}");
        }
        let linked = "[".repeat(200_000) + "](<a1>";
        assert_eq!(tags_within(30, &linked), ["<a1>"]);
    }

    #[test]
    fn angle_brackets_that_are_not_tags_are_passed_over() {
        for (line, tags) in [
            ("<!--> <a1> <!---> <a2>", &["<a1>", "<a2>"][..]),
            ("<!-- <a1> --> <a2> <!-- <a3>", &["<a2>", "<a3>"]),
            ("<? <a1> ?> <a2> <? <a3>", &["<a2>", "<a3>"]),
            ("[<a1>] <a2> [x](<a3>) [<a4>", &["<a2>", "<a3>", "<a4>"]),
            ("<a1> <b> <http://x.y> <c d> <e1", &["<a1>", "<c d>"]),
        ] {
            assert_eq!(tags_within(30, line), tags, "{line}");
        }
    }
}
