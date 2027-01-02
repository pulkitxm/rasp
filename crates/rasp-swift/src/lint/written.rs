use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use rustc_hash::{FxHashMap, FxHashSet};

use super::trivia::{ends_line, has_comment, has_newline};
use crate::format::config::{Configuration, Indent};
use crate::format::mask::{FILE_DIRECTIVE, NODE_DIRECTIVE, directives_of};
use crate::format::{format, layout};
use crate::syntax::{
    ClosureExprSyntax, FunctionDeclSyntax, Keyword, Syntax, SyntaxKind, TokenKind, TokenSyntax,
};

static DEFAULT: LazyLock<Arc<Configuration>> = LazyLock::new(Arc::default);

pub fn default_settings() -> Arc<Configuration> {
    Arc::clone(&DEFAULT)
}

pub struct Formatter<'f> {
    find: &'f dyn Fn() -> Arc<Configuration>,
    found: OnceCell<Arc<Configuration>>,
}

impl<'f> Formatter<'f> {
    pub fn new(find: &'f dyn Fn() -> Arc<Configuration>) -> Self {
        Self {
            find,
            found: OnceCell::new(),
        }
    }

    pub fn settings(&self) -> &Configuration {
        self.found.get_or_init(self.find)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub gap: Range<usize>,
    end: usize,
    item: Rc<Item>,
}

#[derive(Debug, PartialEq, Eq)]
struct Item {
    place: Range<usize>,
    bodies: Vec<(Range<usize>, &'static str)>,
    length: usize,
    needs_type: bool,
    directives: String,
}

impl Item {
    fn of(node: Syntax<'_>, has_directive: bool) -> Self {
        let mut directives = String::new();
        if has_directive {
            let items = node.ancestors_or_self().filter(is_item);
            let first = items.filter_map(Syntax::first_token);
            for directive in first.flat_map(directives_of) {
                directives.push_str(directive);
                directives.push('\n');
            }
        }
        let bodies = bodies_of(node);
        let place = node.start_position()..node.end_position_before_trailing_trivia();
        let inside: usize = bodies.iter().map(|(body, _)| body.len()).sum();
        Self {
            length: place.len() - inside,
            place,
            bodies,
            needs_type: node.kind() == SyntaxKind::MemberBlockItem && !is_plain_function(node),
            directives,
        }
    }
}

pub fn is_item(node: &Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::CodeBlockItem | SyntaxKind::MemberBlockItem
    )
}

fn is_plain_function(item: Syntax<'_>) -> bool {
    let function = item
        .children()
        .find(|part| part.is::<FunctionDeclSyntax<'_>>());
    function.is_some_and(|function| {
        let is_private = |token: TokenSyntax<'_>| {
            token.is_keyword(Keyword::Private) || token.is_keyword(Keyword::Fileprivate)
        };
        let mut before = function
            .children()
            .take_while(|part| part.kind() != SyntaxKind::Token);
        !before.any(|part| part.tokens().any(is_private))
    })
}

fn inside_of_a_closure(closure: Syntax<'_>) -> Option<Range<usize>> {
    let closure = closure.as_::<ClosureExprSyntax<'_>>()?;
    let statements = closure.statements();
    let (first, close) = (statements.first_token()?, closure.right_brace());
    let head = first.previous_token()?;
    let is_apart = has_newline(first.leading_trivia())
        && has_newline(close.leading_trivia())
        && ends_line(head)
        && !has_comment(head.trailing_trivia());
    is_apart.then(|| head.end_position_before_trailing_trivia()..close.start_position())
}

fn ends_a_statement(block: Syntax<'_>) -> bool {
    block.kind() == SyntaxKind::CodeBlock
        && block
            .ancestors()
            .take_while(|node| !is_item(node))
            .all(|node| matches!(node.kind(), SyntaxKind::IfExpr | SyntaxKind::ExpressionStmt))
}

fn bodies_of(node: Syntax<'_>) -> Vec<(Range<usize>, &'static str)> {
    let mut found = Vec::new();
    let mut open = vec![node];
    while let Some(node) = open.pop() {
        let body = match node.kind() {
            SyntaxKind::Token => continue,
            SyntaxKind::CodeBlock => "\na\n",
            SyntaxKind::MemberBlock => "\nlet a = 1\n",
            SyntaxKind::ClosureExpr => {
                match inside_of_a_closure(node) {
                    Some(inside) => found.push((inside, "\na\nb\n")),
                    None => open.extend(node.children()),
                }
                continue;
            }
            _ => {
                open.extend(node.children());
                continue;
            }
        };
        let (Some(brace), Some(close)) = (node.first_token(), node.last_token()) else {
            continue;
        };
        if close.token_kind() == TokenKind::RightBrace
            && ends_line(brace)
            && !has_comment(brace.trailing_trivia())
        {
            let inside = brace.end_position_before_trailing_trivia()..close.start_position();
            found.push((inside, body));
        }
    }
    found.sort_unstable_by_key(|(body, _)| body.start);
    found
}

pub struct Written<'w> {
    source: &'w str,
    formatter: &'w Formatter<'w>,
    moved: OnceCell<Vec<usize>>,
    wrapped: OnceCell<FxHashSet<usize>>,
    level: OnceCell<Option<&'w str>>,
    items: RefCell<FxHashMap<usize, Rc<Item>>>,
    asked: Cell<usize>,
    can_be_cut: OnceCell<bool>,
    is_plain: OnceCell<bool>,
    has_directive: OnceCell<bool>,
    narrow: OnceCell<RefCell<Configuration>>,
}

impl<'w> Written<'w> {
    pub fn new(source: &'w str, formatter: &'w Formatter<'w>) -> Self {
        Self {
            source,
            formatter,
            moved: OnceCell::new(),
            wrapped: OnceCell::new(),
            level: OnceCell::new(),
            items: RefCell::default(),
            asked: Cell::new(0),
            can_be_cut: OnceCell::new(),
            is_plain: OnceCell::new(),
            has_directive: OnceCell::new(),
            narrow: OnceCell::new(),
        }
    }

    pub const fn formatter(&self) -> &'w Formatter<'w> {
        self.formatter
    }

    pub fn settings(&self) -> &'w Configuration {
        self.formatter.settings()
    }

    fn can_be_cut(&self) -> bool {
        *self
            .can_be_cut
            .get_or_init(|| !self.source.contains('\r') && !self.has_file_directive())
    }

    pub fn is_plain(&self) -> bool {
        *self.is_plain.get_or_init(|| {
            let is_bare = |line: &str| line.trim_end().ends_with(NODE_DIRECTIVE);
            self.can_be_cut() && !(self.has_directive() && self.source.lines().any(is_bare))
        })
    }

    fn has_directive(&self) -> bool {
        *self
            .has_directive
            .get_or_init(|| self.source.contains(NODE_DIRECTIVE))
    }

    fn has_file_directive(&self) -> bool {
        if !self.has_directive() {
            return false;
        }
        let mut lines = self.source.lines().map(str::trim);
        let first = lines.find(|line| {
            let is_comment = line.starts_with("//") || line.starts_with("#!");
            line.contains(FILE_DIRECTIVE) || !(line.is_empty() || is_comment)
        });
        first.is_some_and(|line| {
            line.contains(FILE_DIRECTIVE)
                || line.starts_with("/*") && self.source.contains(FILE_DIRECTIVE)
        })
    }

    fn level(&self) -> Option<&'w str> {
        *self.level.get_or_init(|| {
            let source = self.source;
            let lines = source.lines().filter(|line| {
                let text = line.trim();
                !text.is_empty() && !text.starts_with("//")
            });
            lines
                .clone()
                .zip(lines.skip(1))
                .filter(|(line, _)| line.ends_with('{'))
                .filter_map(|(line, next)| blanks(next).strip_prefix(blanks(line)))
                .find(|level| !level.is_empty())
        })
    }

    fn depth(&self, position: usize) -> Option<usize> {
        let indentation = self.source.get(..position)?.rsplit('\n').next()?;
        if indentation.is_empty() {
            return Some(0);
        }
        let level = self.level()?;
        let depth = indentation.len().checked_div(level.len())?;
        (level.repeat(depth) == indentation).then_some(depth)
    }

    pub fn width_of_a_level(&self) -> usize {
        match self.settings().indentation {
            Indent::Spaces(count) => count,
            Indent::Tabs(count) => count * self.settings().tab_width,
        }
    }

    pub fn room_at(&self, position: usize) -> Option<usize> {
        let indentation = self.depth(position)? * self.width_of_a_level();
        self.settings().line_length.checked_sub(indentation)
    }

    pub fn head(&self, node: Syntax<'_>, gap: Range<usize>) -> Option<Head> {
        let block = Some(node).filter(|node| ends_a_statement(*node));
        let node = node.ancestors_or_self().find(is_item)?;
        let start = node.start_position();
        let mut items = self.items.try_borrow_mut().ok()?;
        let item = items
            .entry(start)
            .or_insert_with(|| Rc::new(Item::of(node, self.has_directive())));
        let item = Rc::clone(item);
        let end = block.map_or(item.place.end, Syntax::end_position_before_trailing_trivia);
        Some(Head { gap, end, item })
    }

    pub fn keeps_head(&self, head: &Head) -> bool {
        self.layout_of(head, None)
            .unwrap_or_else(|| self.keeps_lines(&head.gap))
    }

    fn layout_of(&self, head: &Head, joined: Option<&str>) -> Option<bool> {
        let Head { gap, end, item } = head;
        if self.asked.get() + item.length > self.source.len() || !self.can_be_cut() {
            return None;
        }
        let depth = self.depth(item.place.start)?;
        let has_type = item.needs_type && depth > 0;
        let outside = (depth - usize::from(has_type)) * self.width_of_a_level();
        let mut text = item.directives.clone();
        if has_type {
            text.push_str("class A {\n");
        }
        let between = joined.or_else(|| self.source.get(gap.clone()))?;
        let mut bodies = item.bodies.iter().peekable();
        let mut add = |text: &mut String, from: usize, to: usize| {
            let mut done = from;
            while let Some((body, instead)) = bodies.next_if(|(body, _)| body.end <= to) {
                text.push_str(self.source.get(done..body.start)?);
                text.push_str(instead);
                done = body.end;
            }
            text.push_str(self.source.get(done..to)?);
            Some(())
        };
        add(&mut text, item.place.start, gap.start)?;
        let start = text.len();
        text.push_str(between);
        let below = text.len();
        add(&mut text, gap.end, *end)?;
        text.push_str(if has_type { "\n}\n" } else { "\n" });
        self.asked.set(self.asked.get() + text.len());
        let mut settings = self
            .narrow
            .get_or_init(|| RefCell::new(self.settings().clone()))
            .try_borrow_mut()
            .ok()?;
        settings.line_length = self.settings().line_length.saturating_sub(outside);
        let output = layout(&text, &settings).ok()?;
        let moved = moved(&text, &output);
        Some(if joined.is_some() {
            moved.binary_search(&below).is_ok()
        } else {
            has_none(&moved, &(start..below))
        })
    }

    pub fn keeps_lines(&self, range: &Range<usize>) -> bool {
        let moved = self.moved.get_or_init(|| {
            format(self.source, self.settings())
                .ok()
                .filter(|text| text != self.source)
                .map_or_else(Vec::new, |text| moved(self.source, &text))
        });
        has_none(moved, range)
    }

    pub fn wraps(&self, head: &Head, gaps: impl FnOnce() -> Vec<Range<usize>>) -> bool {
        self.layout_of(head, Some(" ")).unwrap_or_else(|| {
            self.wrapped
                .get_or_init(|| self.wrapped_among(gaps()))
                .contains(&head.gap.end)
        })
    }

    fn wrapped_among(&self, mut gaps: Vec<Range<usize>>) -> FxHashSet<usize> {
        gaps.sort_unstable_by_key(|gap| gap.start);
        let mut joined = String::with_capacity(self.source.len());
        let mut places = Vec::with_capacity(gaps.len());
        let mut done = 0;
        for gap in gaps {
            joined.push_str(self.source.get(done..gap.start).unwrap_or_default());
            joined.push(' ');
            places.push((joined.len(), gap.end));
            done = gap.end;
        }
        joined.push_str(self.source.get(done..).unwrap_or_default());
        let moved = format(&joined, self.settings())
            .ok()
            .map(|text| moved(&joined, &text));
        places
            .into_iter()
            .filter(|(place, _)| {
                moved
                    .as_ref()
                    .is_none_or(|moved| moved.binary_search(place).is_ok())
            })
            .map(|(_, end)| end)
            .collect()
    }
}

fn has_none(moved: &[usize], range: &Range<usize>) -> bool {
    let next = moved.partition_point(|position| *position <= range.start);
    moved.get(next).is_none_or(|position| *position > range.end)
}

fn blanks(line: &str) -> &str {
    let text = line.trim_start_matches([' ', '\t']);
    line.strip_suffix(text).unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Word<'t> {
    text: &'t str,
    starts_line: bool,
}

fn words(text: &str) -> Vec<(usize, Word<'_>)> {
    let is_part = |letter: char| letter.is_alphanumeric() || letter == '_';
    let mut found = Vec::new();
    let mut starts_line = true;
    let mut rest = text.char_indices().peekable();
    while let Some((start, letter)) = rest.next() {
        if letter.is_whitespace() {
            starts_line |= matches!(letter, '\n' | '\r');
            continue;
        }
        let mut end = start + letter.len_utf8();
        while is_part(letter)
            && let Some((position, next)) = rest.next_if(|(_, next)| is_part(*next))
        {
            end = position + next.len_utf8();
        }
        let text = text.get(start..end).unwrap_or_default();
        found.push((start, Word { text, starts_line }));
        starts_line = false;
    }
    found
}

const FARTHEST_MATCH: usize = 32;
const WORDS_OF_A_MATCH: usize = 3;

fn next_match(old: &[(usize, Word<'_>)], new: &[(usize, Word<'_>)]) -> Option<(usize, usize)> {
    let is_match = |(skipped, added): &(usize, usize)| {
        let (Some(old), Some(new)) = (old.get(*skipped..), new.get(*added..)) else {
            return false;
        };
        (!old.is_empty() && !new.is_empty() || old.len() == new.len())
            && old
                .iter()
                .zip(new)
                .take(WORDS_OF_A_MATCH)
                .all(|((_, old), (_, new))| old.text == new.text)
    };
    (1..=FARTHEST_MATCH)
        .flat_map(|distance| (0..=distance).map(move |skipped| (skipped, distance - skipped)))
        .find(is_match)
}

fn moved(source: &str, output: &str) -> Vec<usize> {
    let (old, new) = (words(source), words(output));
    let (mut old, mut new) = (old.as_slice(), new.as_slice());
    let mut found = Vec::new();
    let mut follows = true;
    while let [(position, word), rest @ ..] = old {
        if let Some((_, same)) = new.first().filter(|(_, other)| other.text == word.text) {
            if !follows || same.starts_line != word.starts_line {
                found.push(*position);
            }
            follows = true;
            (old, new) = (rest, new.get(1..).unwrap_or_default());
            continue;
        }
        let (skipped, added) = next_match(old, new).unwrap_or((1, 1));
        let (gone, rest) = old.split_at(skipped.min(old.len()));
        found.extend(gone.iter().map(|(position, _)| *position));
        (old, new) = (rest, new.get(added..).unwrap_or_default());
        follows = false;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::moved;

    fn words_moved(source: &str, output: &str) -> Vec<String> {
        moved(source, output)
            .iter()
            .map(|position| {
                let rest = source.get(*position..).unwrap();
                rest.split_whitespace().next().unwrap().to_owned()
            })
            .collect()
    }

    #[test]
    fn only_words_with_another_neighbour_or_line_have_moved() {
        for (source, output, expected) in [
            ("a b\n{\n  c\n}\n", "a   b\n  {\n    c\n  }\n", ""),
            ("a b\n{\n  c\n}\n", "a b {\n  c\n}\n", "{"),
            ("if (a) {\n} b\n{\n}\n", "if a {\n} b\n{\n}\n", "(a) a) ) {"),
            ("a; b; c\n\n{\n", "a\nb\nc\n{\n", "; b; ; c"),
            (
                "import B\nimport A\nf()\n{\n",
                "import A\nimport B\nf()\n{\n",
                "B import A f()",
            ),
            (
                "a\n/// one two\nb\n{\n",
                "a\n/// one\n/// two\nb\n{\n",
                "two",
            ),
        ] {
            assert_eq!(words_moved(source, output).join(" "), expected, "{source}");
        }
    }
}
