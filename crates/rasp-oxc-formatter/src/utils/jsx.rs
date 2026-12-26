use std::{
    iter::{FusedIterator, Peekable},
    mem,
    str::Chars,
};

use oxc_allocator::ArenaVec;
use oxc_ast::ast::*;
use oxc_formatter_core::PartKind;

use crate::QuoteStyle;
use crate::formatter::{Comments, PartKinds};
use crate::source_text::line_breaks;
use crate::{ast_nodes::AstNode, format_args, formatter::prelude::*, write};

pub static JSX_WHITESPACE_CHARS: [u8; 4] = [b' ', b'\n', b'\t', b'\r'];

/// Meaningful JSX text is defined to be text that has either non-whitespace
/// characters, or does not contain a newline. Whitespace is defined as ASCII
/// whitespace.
///
/// ```text
/// use oxc_formatter::utils::jsx::is_meaningful_jsx_text;
///
/// assert_eq!(is_meaningful_jsx_text("     \t\r   "), false);
/// assert_eq!(is_meaningful_jsx_text("     \n\r   "), false);
/// assert_eq!(is_meaningful_jsx_text("  Alien   "), true);
/// assert_eq!(is_meaningful_jsx_text("\n  Alien   "), true);
/// assert_eq!(is_meaningful_jsx_text("  Alien   \n"), true);
/// assert_eq!(is_meaningful_jsx_text(""), true);
/// ```
pub fn is_meaningful_jsx_text(text: &str) -> bool {
    let mut has_newline = false;
    for byte in text.bytes() {
        // If there is a non-whitespace character
        if !JSX_WHITESPACE_CHARS.contains(&byte) {
            return true;
        } else if matches!(byte, b'\n' | b'\r') {
            has_newline = true;
        }
    }

    !has_newline
}

/// Indicates that an element should always be wrapped in parentheses, should be wrapped
/// only when it's line broken, or should not be wrapped at all.
#[derive(Copy, Clone, Debug)]
pub enum WrapState {
    /// For a JSX element that is never wrapped in parentheses.
    /// For instance, a JSX element that is another element's attribute
    /// should never be wrapped:
    /// ```jsx
    ///  <Route path="/" component={<HomePage />} />
    /// ```
    NoWrap,
    /// For a JSX element that must be wrapped in parentheses when line broken.
    /// For instance, a JSX element nested in a let binding is wrapped on line break:
    /// ```jsx
    ///  let component = <div> La Haine dir. Mathieu Kassovitz </div>;
    ///
    ///  let component = (
    ///   <div> Uncle Boonmee Who Can Recall His Past Lives dir. Apichatpong Weerasethakul </div>
    ///  );
    /// ```
    WrapOnBreak,
}

/// Creates either a space using an expression child and a string literal,
/// or a regular space, depending on whether the group breaks or not.
///
/// ```jsx
///  <div> Winter Light </div>;
///
///  <div>
///    {" "}Winter Light
///    Through A Glass Darkly
///    The Silence
///    Seventh Seal
///    Wild Strawberries
///  </div>
/// ```
#[derive(Default)]
pub struct JsxSpace;

impl<'a> Format<'a, JsFormatContext<'a>> for JsxSpace {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        write!(
            f,
            [
                if_group_breaks(&format_args!(JsxRawSpace, soft_line_break())),
                if_group_fits_on_line(&space())
            ]
        );
    }
}

pub struct JsxRawSpace;

impl<'a> Format<'a, JsFormatContext<'a>> for JsxRawSpace {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        let jsx_space = match f.options().quote_style {
            QuoteStyle::Double => r#"{" "}"#,
            QuoteStyle::Single => "{' '}",
        };

        write!(f, [token(jsx_space)]);
    }
}

pub fn is_whitespace_jsx_expression<'a>(
    child: &JSXExpressionContainer<'a>,
    comments: &Comments<'a>,
) -> bool {
    match &child.expression {
        JSXExpression::StringLiteral(literal) => {
            literal.value == " " && !comments.has_comment_in_span(child.span)
        }
        _ => false,
    }
}

/// Whether the children of this element are read as raw `JSXText`
/// by a compile-time DSL instead of going through the JSX whitespace rules.
///
/// JSX (compiler) drops whitespace containing a newline between text and an element,
/// so the formatter can normally add or remove line breaks there freely.
/// A DSL that reads the raw text sees that as a change to the string:
/// `fbt` collapses any whitespace to a single space, so `</b>\n.` becomes `" ."`.
/// For these elements, the presence or absence of a newline between text and a non-text child
/// must be kept as written.
///
/// Also matches Prettier: only `<fbt>` is recognized, and only its direct children are affected.
pub fn is_whitespace_sensitive_element(name: &JSXElementName<'_>) -> bool {
    name.get_identifier_name().is_some_and(|name| name == "fbt")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsxWhitespace {
    Text,
    Expression,
}

#[derive(Debug, Clone)]
pub enum JsxChild<'a, 'b> {
    /// A Single word in a JSX text. For example, the words for `a b\nc` are `[a, b, c]`
    Word(JsxWord<'a>),

    /// A ` ` or `${" "}` whitespace
    ///
    /// ```javascript
    /// <div> </div>
    /// <div>a </div>
    /// <div> a</div>
    /// <div>{' '}a</div>
    /// <div>a{' '}</div>
    /// <div>{' '}</div>
    /// <div>a
    /// {' '}b</div>
    /// ```
    ///
    /// Whitespace between two words is not represented as whitespace
    /// ```javascript
    /// <div>a b</div>
    /// ```
    /// The space between `a` and `b` is not considered a whitespace.
    Whitespace(JsxWhitespace),

    /// A ` ` that the host drops (`host_raw_text::drops_spaces`): a `{" "}` in its place would render.
    DroppedWhitespace,

    /// A `{" "}` that prints as one, as the host would drop a ` ` in its place.
    WhitespaceExpression,

    /// A new line at the start or end of a JSXText with meaningful content. (that isn't all whitespace
    /// and contains a new line).
    ///
    /// ```javascript
    /// <div>
    ///     a
    /// </div>
    /// ```
    Newline,

    /// A JSXText that only consists of whitespace and has at least two line breaks;
    ///
    /// ```javascript
    /// <div>
    ///
    ///   <test />
    /// </div>
    /// ```
    ///
    /// The text between `<div>` and `<test />` is an empty line text.
    EmptyLine,

    /// Any other content that isn't a text. Should be formatted as is.
    NonText(AstNode<'b, 'a, JSXChild<'a>>),
}

impl PartialEq for JsxChild<'_, '_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Word(l0), Self::Word(r0)) => l0 == r0,
            (Self::NonText(_), Self::NonText(_)) => false, // Never equal by structural comparison
            _ => mem::discriminant(self) == mem::discriminant(other),
        }
    }
}

impl Eq for JsxChild<'_, '_> {}

/// A word in a Jsx Text. A word is string sequence that isn't separated by any JSX whitespace.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct JsxWord<'a> {
    text: &'a str,
    /// Where it is in the source.
    span: Span,
}

impl<'a> JsxWord<'a> {
    fn new(text: &'a str, span: Span) -> Self {
        Self { text, span }
    }

    pub(crate) fn keeps_line_break(&self, f: &JsFormatter<'_, 'a>) -> bool {
        crate::print::host_markup::printed_pieces(self.span, f)
            .is_some_and(|pieces| pieces.into_iter().any(crate::print::host_markup::is_line_break))
    }

    pub(crate) fn is_glued(&self, f: &JsFormatter<'_, 'a>) -> bool {
        f.context().host_text().is_some_and(|host| host.is_glued(self.span.start))
    }

    pub(crate) fn is_single_character(&self) -> bool {
        self.text.encode_utf16().count() == 1
    }
}

impl<'a> Format<'a, JsFormatContext<'a>> for JsxWord<'a> {
    fn fmt(&self, f: &mut JsFormatter<'_, 'a>) {
        // As the host wrote it where it masks its syntax: its comment one word, its spaces in it
        if let Some(pieces) = crate::print::host_markup::printed_pieces(self.span, f) {
            crate::print::host_markup::write_pieces(pieces, f);
        } else {
            write!(f, [text_without_whitespace(self.text)]);
        }
    }
}

#[derive(Eq, PartialEq, Copy, Clone, Debug)]
enum JsxTextChunk<'a> {
    Whitespace(&'a str),
    Word(&'a str),
}

/// Splits a text into whitespace only and non-whitespace chunks.
///
/// See `jsx_split_chunks_iterator` test for examples
struct JsxSplitChunksIterator<'a> {
    position: usize,
    text: &'a str,
    chars: Peekable<Chars<'a>>,
}

impl<'a> JsxSplitChunksIterator<'a> {
    fn new(text: &'a str) -> Self {
        Self { position: 0, text, chars: text.chars().peekable() }
    }
}

impl<'a> Iterator for JsxSplitChunksIterator<'a> {
    type Item = JsxTextChunk<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let char = self.chars.next()?;

        let start = self.position;
        self.position += char.len_utf8();

        let is_whitespace = matches!(char, ' ' | '\n' | '\t' | '\r');

        while let Some(next) = self.chars.peek() {
            let next_is_whitespace = matches!(next, ' ' | '\n' | '\t' | '\r');

            if is_whitespace != next_is_whitespace {
                break;
            }

            self.position += next.len_utf8();
            self.chars.next();
        }

        let slice = &self.text[start..self.position];

        let chunk =
            if is_whitespace { JsxTextChunk::Whitespace(slice) } else { JsxTextChunk::Word(slice) };

        Some(chunk)
    }
}

impl FusedIterator for JsxSplitChunksIterator<'_> {}

/// Which text of one line of white space the host drops, where a `{" "}` would render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropsSpaces<'a> {
    Never,
    /// One after an expression, one at the start that nothing or an expression follows,
    /// and one between the content and markup at an end that the host takes out.
    AfterExpressions(PartKinds<'a>),
    /// As [`Self::AfterExpressions`] for expressions. The siblings hold no content but a `{" "}`, which stays an expression.
    OnlySpaceExpressions,
    /// One that only comments and markup the host takes out are before or after.
    BesideComments(PartKinds<'a>),
    Always,
}

/// The spaces among `siblings`, and which of them the host drops.
struct SiblingSpaces<'a, 'b> {
    drops: DropsSpaces<'a>,
    siblings: &'b [JSXChild<'a>],
    /// All before the first are such markup, and all after the last.
    others: Option<(usize, usize)>,
}

impl<'a, 'b> SiblingSpaces<'a, 'b> {
    fn new(
        drops: DropsSpaces<'a>,
        siblings: &'b [JSXChild<'a>],
        is_space: impl Fn(&JSXChild<'a>) -> bool,
    ) -> Self {
        let taken_out = match drops {
            DropsSpaces::AfterExpressions(kinds) => Some((kinds, false)),
            DropsSpaces::BesideComments(kinds) => Some((kinds, true)),
            _ => None,
        };
        let others = taken_out.and_then(|(kinds, with_comments)| {
            let is_taken_out = |child: &JSXChild<'_>| {
                let JSXChild::Element(element) = child else { return false };
                match kinds.get(element.span.start) {
                    Some(PartKind::Comment) => with_comments,
                    kind => kind == Some(PartKind::Hoisted),
                }
            };
            let is_other = |child: &JSXChild<'a>| !is_taken_out(child) && !is_space(child);
            siblings.iter().position(is_other).zip(siblings.iter().rposition(is_other))
        });
        Self { drops, siblings, others }
    }

    /// The host drops a space between the siblings before `from` and those from `to` on.
    fn are_dropped_between(&self, from: usize, to: usize) -> bool {
        let is_expression =
            |child: &JSXChild<'_>| matches!(child, JSXChild::ExpressionContainer(_));
        match self.drops {
            DropsSpaces::Never => false,
            DropsSpaces::Always => true,
            DropsSpaces::AfterExpressions(_) | DropsSpaces::OnlySpaceExpressions => {
                let is_beside_expression = match self.siblings[..from].last() {
                    Some(child) => is_expression(child),
                    None => self.siblings.get(to).is_none_or(is_expression),
                };
                is_beside_expression || self.are_beside_taken_out(from, to, false)
            }
            DropsSpaces::BesideComments(_) => {
                self.are_beside_taken_out(from, to, from > 0 || to < self.siblings.len())
            }
        }
    }

    fn are_beside_taken_out(&self, from: usize, to: usize, without_others: bool) -> bool {
        self.others.map_or(without_others, |(first, last)| {
            (from > 0 && from <= first) || (to < self.siblings.len() && last < to)
        })
    }
}

pub fn jsx_split_children<'a, 'b>(
    children: &'b AstNode<'b, 'a, ArenaVec<'a, JSXChild<'a>>>,
    drops_spaces: DropsSpaces<'a>,
    comments: &Comments<'a>,
) -> Vec<JsxChild<'a, 'b>> {
    let mut builder = JsxSplitChildrenBuilder::new();
    let siblings = children.inner();
    let is_space = |child: &JSXChild<'a>| match child {
        JSXChild::Text(text) => text.value.trim_ascii().is_empty(),
        JSXChild::ExpressionContainer(container) => {
            is_whitespace_jsx_expression(container, comments)
        }
        _ => false,
    };
    let spaces = SiblingSpaces::new(drops_spaces, siblings, is_space);
    // The spaces around a child, texts and expressions
    let mut run = 0..0;

    for (index, child) in children.iter().enumerate() {
        match child.inner() {
            JSXChild::Text(text)
                if drops_spaces != DropsSpaces::Never
                    && !text.value.contains(['\n', '\r'])
                    && text.value.trim_ascii().is_empty()
                    && spaces.are_dropped_between(index, index + 1) =>
            {
                builder.entry(JsxChild::DroppedWhitespace);
            }
            JSXChild::Text(text) => {
                // Split the text into words
                // Keep track if there's any leading/trailing empty line, new line or whitespace

                let text_value = &text.value;
                let mut chunks = JsxSplitChunksIterator::new(text_value).peekable();

                // Text starting with a whitespace
                if let Some(JsxTextChunk::Whitespace(_whitespace)) = chunks.peek() {
                    match chunks.next() {
                        Some(JsxTextChunk::Whitespace(whitespace)) => {
                            if whitespace.contains(['\n', '\r']) {
                                if chunks.peek().is_none() {
                                    // A text only consisting of whitespace that also contains a new line isn't considered meaningful text.
                                    // It can be entirely removed from the content without changing the semantics.
                                    let newlines = line_breaks(whitespace).count();

                                    // Keep up to one blank line between tags/expressions and text.
                                    // ```javascript
                                    // <div>
                                    //
                                    //   <MyElement />
                                    // </div>
                                    // ```
                                    if newlines > 1 {
                                        builder.entry(JsxChild::EmptyLine);
                                    }

                                    continue;
                                }

                                builder.entry(JsxChild::Newline);
                            } else {
                                builder.entry(JsxChild::Whitespace(JsxWhitespace::Text));
                            }
                        }
                        _ => unreachable!(),
                    }
                }

                while let Some(chunk) = chunks.next() {
                    match chunk {
                        JsxTextChunk::Whitespace(whitespace) => {
                            // Only handle trailing whitespace. Words must always be joined by new lines
                            if chunks.peek().is_none() {
                                if whitespace.contains(['\n', '\r']) {
                                    builder.entry(JsxChild::Newline);
                                } else {
                                    builder.entry(JsxChild::Whitespace(JsxWhitespace::Text));
                                }
                            }
                        }

                        JsxTextChunk::Word(word) => {
                            // Its offset in the value, which is its source (`JSXText` has no escapes)
                            #[expect(
                                clippy::cast_possible_truncation,
                                reason = "the source's offsets are `u32`"
                            )]
                            let span = Span::sized(
                                text.span.start
                                    + (word.as_ptr() as usize - text_value.as_ptr() as usize)
                                        as u32,
                                word.len() as u32,
                            );
                            builder.entry(JsxChild::Word(JsxWord::new(word, span)));
                        }
                    }
                }
            }

            JSXChild::ExpressionContainer(container)
                if is_whitespace_jsx_expression(container.as_ref(), comments) =>
            {
                if drops_spaces != DropsSpaces::Never && !run.contains(&index) {
                    let start = siblings[..index].iter().rposition(|child| !is_space(child));
                    let end = siblings[index..].iter().position(|child| !is_space(child));
                    run = start.map_or(0, |last| last + 1)
                        ..end.map_or(siblings.len(), |first| index + first);
                }
                let is_beside_text =
                    matches!(siblings[..run.start].last(), Some(JSXChild::Text(_)))
                        || matches!(siblings.get(run.end), Some(JSXChild::Text(_)));
                // A plain space in its place would be dropped
                let is_dropped = drops_spaces == DropsSpaces::OnlySpaceExpressions
                    || !is_beside_text && spaces.are_dropped_between(run.start, run.end);
                builder.entry(if is_dropped {
                    JsxChild::WhitespaceExpression
                } else {
                    JsxChild::Whitespace(JsxWhitespace::Expression)
                });
            }
            _ => {
                builder.entry(JsxChild::NonText(child));
            }
        }
    }

    builder.finish()
}

/// The builder is used to:
/// 1. Remove [JsxChild::EmptyLine], [JsxChild::Newline], [JsxChild::Whitespace] if a next element is [JsxChild::Whitespace]
/// 2. Don't push a new element [JsxChild::EmptyLine], [JsxChild::Newline], [JsxChild::Whitespace] if previous one is [JsxChild::EmptyLine], [JsxChild::Newline], [JsxChild::Whitespace]
///
/// [Prettier applies]: https://github.com/prettier/prettier/blob/b0d9387b95cdd4e9d50f5999d3be53b0b5d03a97/src/language-js/print/jsx.js#L144-L180
#[derive(Debug)]
struct JsxSplitChildrenBuilder<'a, 'b> {
    buffer: Vec<JsxChild<'a, 'b>>,
}

impl<'a, 'b> JsxSplitChildrenBuilder<'a, 'b> {
    fn new() -> Self {
        Self { buffer: vec![] }
    }

    fn entry(&mut self, child: JsxChild<'a, 'b>) {
        match self.buffer.last_mut() {
            Some(JsxChild::WhitespaceExpression)
                if !matches!(child, JsxChild::NonText(_) | JsxChild::Word(_)) => {}
            Some(JsxChild::Whitespace(JsxWhitespace::Expression))
                if matches!(child, JsxChild::Whitespace(_)) => {}
            Some(last @ (JsxChild::EmptyLine | JsxChild::Newline | JsxChild::Whitespace(_))) => {
                if matches!(child, JsxChild::Whitespace(_) | JsxChild::WhitespaceExpression) {
                    *last = child;
                } else if matches!(child, JsxChild::NonText(_) | JsxChild::Word(_)) {
                    self.buffer.push(child);
                }
            }
            Some(last @ JsxChild::DroppedWhitespace)
                if matches!(child, JsxChild::Whitespace(_) | JsxChild::WhitespaceExpression) =>
            {
                *last = child;
            }
            _ => self.buffer.push(child),
        }
    }

    fn finish(self) -> Vec<JsxChild<'a, 'b>> {
        self.buffer
    }
}
