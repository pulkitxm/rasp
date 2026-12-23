mod declarations;
mod expressions;
mod modules;
mod patterns;
mod scan;
mod statements;
mod tag;
mod types;
mod unit;

use crate::ast::{Ast, Data, Id};
use crate::token::{Comment, Lexed, SyntaxError};
use tag::Tag;

const MAX_DEPTH: u32 = 400;

struct Stop;

type Parse<T> = Result<T, Stop>;

#[derive(Clone, Copy)]
struct Tok {
    start: u32,
    end: u32,
    close: u32,
    tag: Tag,
}

#[expect(
    clippy::option_option,
    reason = "a missing answer and an answer of nothing differ"
)]
struct Parser<'s, 'l> {
    source: &'s str,
    toks: Vec<Tok>,
    comments: &'l [Comment],
    at: usize,
    previous_end: u32,
    depth: u32,
    lambdas_refused: bool,
    is_lenient: bool,
    unclosed: std::cell::RefCell<Vec<usize>>,
    first_doc: Option<Option<u32>>,
    ast: Ast<'s>,
    failure: Option<SyntaxError>,
}

fn is_doc(comment: &str) -> bool {
    let (marker, escaped) = match comment.as_bytes() {
        [b'/', b'*', ..] => ("*", ["002a", "002A"]),
        _ => ("/", ["002f", "002F"]),
    };
    let rest = comment.get(2..).unwrap_or("");
    rest.starts_with(marker)
        || rest.strip_prefix("\\u").is_some_and(|escape| {
            let digits = escape.trim_start_matches('u');
            escaped.iter().any(|&code| digits.starts_with(code))
        })
}

#[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
pub fn parse<'s>(source: &'s str, lexed: &Lexed) -> Result<(Ast<'s>, Id), SyntaxError> {
    parse_with(source, lexed, false)
}

#[expect(clippy::missing_errors_doc, reason = "the error type says what failed")]
pub fn parse_with<'s>(
    source: &'s str,
    lexed: &Lexed,
    is_lenient: bool,
) -> Result<(Ast<'s>, Id), SyntaxError> {
    let mut parser = Parser {
        source,
        toks: tag::classify(source, &lexed.tokens),
        comments: &lexed.comments,
        at: 0,
        previous_end: 0,
        depth: 0,
        lambdas_refused: false,
        is_lenient,
        unclosed: std::cell::RefCell::default(),
        first_doc: None,
        ast: Ast::with_capacity(lexed.tokens.len()),
        failure: None,
    };
    match parser.compilation_unit() {
        Ok(root) => Ok((parser.ast, root)),
        Err(Stop) => Err(parser.failure.unwrap_or_else(|| SyntaxError {
            offset: 0,
            message: "the file could not be parsed".to_owned(),
        })),
    }
}

impl<'s> Parser<'s, '_> {
    fn tok(&self, at: usize) -> Tok {
        self.toks.get(at).map_or_else(
            || Tok {
                start: self.end_of_source(),
                end: self.end_of_source(),
                close: 0,
                tag: Tag::Eof,
            },
            |tok| *tok,
        )
    }

    fn end_of_source(&self) -> u32 {
        u32::try_from(self.source.len()).unwrap_or(u32::MAX)
    }

    fn tag_at(&self, at: usize) -> Tag {
        self.toks.get(at).map_or(Tag::Eof, |tok| tok.tag)
    }

    fn tag(&self) -> Tag {
        self.tag_at(self.at)
    }

    fn peek(&self, distance: usize) -> Tag {
        self.tag_at(self.at + distance)
    }

    fn start(&self) -> u32 {
        self.tok(self.at).start
    }

    fn text_at(&self, at: usize) -> &'s str {
        let tok = self.tok(at);
        self.source
            .get(tok.start as usize..tok.end as usize)
            .unwrap_or("")
    }

    fn text(&self) -> &'s str {
        self.text_at(self.at)
    }

    fn word_at(&self, at: usize, word: &str) -> bool {
        self.tag_at(at) == Tag::Identifier && self.text_at(at) == word
    }

    fn word(&self, word: &str) -> bool {
        self.word_at(self.at, word)
    }

    fn advance(&mut self) {
        if let Some(tok) = self.toks.get(self.at) {
            self.previous_end = tok.end;
            self.at += 1;
        }
    }

    fn eat(&mut self, tag: Tag) -> bool {
        let found = self.tag() == tag;
        if found {
            self.advance();
        }
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.word(word);
        if found {
            self.advance();
        }
        found
    }

    fn fail<T>(&mut self, message: &str) -> Parse<T> {
        self.fail_at(self.start(), message)
    }

    fn fail_at<T>(&mut self, offset: u32, message: &str) -> Parse<T> {
        if self.failure.is_none() {
            self.failure = Some(SyntaxError {
                offset,
                message: message.to_owned(),
            });
        }
        Err(Stop)
    }

    fn expect(&mut self, tag: Tag) -> Parse<()> {
        if self.eat(tag) {
            return Ok(());
        }
        let message = format!("expected {}, found {}", tag.describe(), self.found());
        self.fail(&message)
    }

    fn found(&self) -> String {
        match self.tag() {
            Tag::Eof => "the end of the file".to_owned(),
            Tag::Text => "a text block".to_owned(),
            Tag::String => "a string literal".to_owned(),
            _ => format!("'{}'", self.text()),
        }
    }

    fn identifier(&mut self) -> Parse<&'s str> {
        if self.tag() != Tag::Identifier {
            let message = format!("expected a name, found {}", self.found());
            return self.fail(&message);
        }
        let text = self.text();
        self.advance();
        Ok(text)
    }

    fn node(&mut self, start: u32, data: Data<'s>) -> Id {
        self.ast.push(start, self.previous_end, data)
    }

    fn start_of(&self, id: Id) -> u32 {
        self.ast[id].start
    }

    fn extend(&mut self, id: Id) {
        self.ast[id].end = self.previous_end;
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Parse<T>) -> Parse<T> {
        if self.depth >= MAX_DEPTH {
            return self.fail("the code is nested too deeply");
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn with_lambdas_refused<T>(
        &mut self,
        refused: bool,
        parse: impl FnOnce(&mut Self) -> Parse<T>,
    ) -> Parse<T> {
        let before = std::mem::replace(&mut self.lambdas_refused, refused);
        let result = parse(self);
        self.lambdas_refused = before;
        result
    }

    fn doc_before(&self, at: usize) -> Option<u32> {
        let from = if at == 0 { 0 } else { self.tok(at - 1).end };
        let to = self.tok(at).start;
        let count = self.comments.partition_point(|comment| comment.start < to);
        let index = self
            .comments
            .get(..count)?
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, comment)| comment.start >= from)
            .find(|(_, comment)| is_doc(self.source.get(comment.start as usize..).unwrap_or("")))?
            .0;
        u32::try_from(index).ok()
    }
}
