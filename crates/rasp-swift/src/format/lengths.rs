use super::characters::character_count;
use super::config::{Configuration, MultilineTrailingCommaBehavior};
use super::token::{NewlineBehavior, Token};

const LARGEST_LINE_LENGTH: usize = 1 << 32;

pub fn maximum_line_length(configuration: &Configuration) -> usize {
    configuration.line_length.min(LARGEST_LINE_LENGTH)
}

pub fn should_handle_comma_delimited_region(
    configuration: &Configuration,
    is_collection: bool,
) -> Option<bool> {
    match configuration.multiline_trailing_comma_behavior {
        MultilineTrailingCommaBehavior::AlwaysUsed => Some(true),
        MultilineTrailingCommaBehavior::NeverUsed => Some(false),
        MultilineTrailingCommaBehavior::KeptAsWritten => {
            is_collection.then_some(configuration.multi_element_collection_trailing_commas)
        }
    }
}

pub fn token_lengths(configuration: &Configuration, tokens: &[Token<'_>]) -> Vec<usize> {
    let maximum = maximum_line_length(configuration);
    let mut scan = LengthScan {
        tokens,
        lengths: Vec::with_capacity(tokens.len()),
        delimiters: Vec::new(),
        total: 0,
    };
    for (index, token) in tokens.iter().enumerate() {
        match token {
            Token::Open(_) => scan.open(index),
            Token::Close => scan.close(),
            Token::Break { size, newlines, .. } => scan.add_break(index, *size, *newlines, maximum),
            Token::Space { size, .. } => scan.add(*size),
            Token::Syntax(text) => scan.add(character_count(text)),
            Token::Comment {
                comment,
                was_end_of_line,
            } => {
                scan.lengths.push(comment.length);
                scan.total += if *was_end_of_line { 0 } else { comment.length };
            }
            Token::Verbatim(verbatim) => scan.add(verbatim.pretty_printing_length(maximum)),
            Token::CommaDelimitedRegionEnd {
                is_collection,
                is_single_element,
                ..
            } => {
                let is_handled =
                    should_handle_comma_delimited_region(configuration, *is_collection)
                        == Some(true);
                scan.add(usize::from(is_handled && !is_single_element));
            }
            Token::ContextualBreakingStart
            | Token::ContextualBreakingEnd
            | Token::PrinterControl(_)
            | Token::CommaDelimitedRegionStart
            | Token::EnableFormatting(_)
            | Token::DisableFormatting(_) => scan.lengths.push(0),
        }
    }
    scan.finish()
}

struct LengthScan<'t> {
    tokens: &'t [Token<'t>],
    lengths: Vec<usize>,
    delimiters: Vec<usize>,
    total: usize,
}

impl LengthScan<'_> {
    fn add(&mut self, length: usize) {
        self.lengths.push(length);
        self.total += length;
    }

    fn open(&mut self, index: usize) {
        self.lengths.push(self.total);
        self.delimiters.push(index);
    }

    fn resolve(&mut self, index: usize, extra: usize) {
        self.lengths[index] = self.total - self.lengths[index] + extra;
    }

    fn close(&mut self) {
        self.lengths.push(0);
        let index = self.pop_delimiter();
        self.resolve(index, 0);
        if matches!(self.tokens[index], Token::Break { .. }) {
            let index = self.pop_delimiter();
            self.resolve(index, 0);
        }
    }

    fn pop_delimiter(&mut self) -> usize {
        self.delimiters
            .pop()
            .expect("every close token has an open token")
    }

    fn add_break(&mut self, index: usize, size: usize, newlines: NewlineBehavior, maximum: usize) {
        if let Some(last) = self.delimiters.last().copied()
            && let Token::Break {
                newlines: last_newlines,
                ..
            } = self.tokens[last]
        {
            let is_escaped =
                newlines == NewlineBehavior::Escaped && last_newlines == NewlineBehavior::Escaped;
            self.resolve(last, usize::from(is_escaped));
            self.delimiters.pop();
        }
        self.open(index);
        self.total += match newlines {
            NewlineBehavior::Elective { .. } | NewlineBehavior::Escaped => size,
            NewlineBehavior::Soft { .. } | NewlineBehavior::Hard { .. } => maximum,
        };
    }

    fn finish(mut self) -> Vec<usize> {
        if let Some(index) = self.delimiters.pop() {
            self.resolve(index, 0);
        }
        self.lengths
    }
}
