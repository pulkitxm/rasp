#![forbid(unsafe_code)]

pub mod ast;
mod editorconfig;
mod error;
mod lang;
mod lexer;
mod options;
mod parser;
mod pattern;
mod pos;
mod printer;
mod returns;
mod self_read;
mod signature;
mod simplify;
mod tabwriter;
mod token;
mod walk;

use std::cell::OnceCell;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

pub use editorconfig::user_file;
pub use error::ParseError;
pub use options::{Options, Style};
pub use parser::{Lang, Reading, Slip, Stop, names_function};
pub use pos::Pos;
pub use token::Token;

use editorconfig::EditorConfigs;
use self_read::OwnLines;
use signature::{Signature, signature};

const INLINE_NESTING: u32 = 48;
const DEEP_STACK: usize = 1 << 30;
const STACK_OF_A_LEVEL: usize = DEEP_STACK.div_euclid(parser::MAX_NESTING as usize);
const MAX_ROUNDS: usize = 10;
const MAX_PADDING_ROUNDS: usize = 300;

#[derive(Debug, Default)]
pub struct Formatter {
    configs: EditorConfigs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Syntax(String),
    Settings(String),
    Unsafe(String),
    NoThread(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Syntax(text) | Self::Settings(text) | Self::Unsafe(text) | Self::NoThread(text)) =
            self;
        f.write_str(text)
    }
}

impl std::error::Error for Refusal {}

enum Failure {
    Parse(ParseError),
    Unsafe(String),
    NoThread(std::io::Error),
}

impl From<ParseError> for Failure {
    fn from(error: ParseError) -> Self {
        Self::Parse(error)
    }
}

impl Formatter {
    pub fn ignores(&self, path: &Path) -> Result<bool, Refusal> {
        self.configs.ignores(path).map_err(Refusal::Settings)
    }

    pub fn format(
        &self,
        path: &Path,
        text: &str,
        options: Option<&Options>,
    ) -> Result<String, Refusal> {
        let detected = Lang::detect(path, text);
        let (options, chosen_by) = match options {
            Some(options) if options.lang.is_some() => (*options, None),
            Some(options) => (*options, Some("-ln=auto")),
            None => {
                let options = self
                    .configs
                    .options(path, detected)
                    .map_err(Refusal::Settings)?;
                let chosen_by = options.lang.map_or("-ln=auto", |_| "EditorConfig");
                (options, Some(chosen_by))
            }
        };
        if options.style.func_next_line && options.style.block_next_line {
            return Err(Refusal::Settings(
                "function_next_line and block_next_line cannot be used at the same time".to_owned(),
            ));
        }
        let lang = options.lang.unwrap_or(detected);
        let outcome = match format_text(text, lang, options) {
            Err(Failure::Parse(error)) if chosen_by == Some("-ln=auto") => Lang::stated(path, text)
                .filter(|stated| *stated != lang)
                .and_then(|stated| format_text(text, stated, options).ok())
                .ok_or(Failure::Parse(error)),
            outcome => outcome,
        };
        outcome.map_err(|failure| match failure {
            Failure::Unsafe(reason) => Refusal::Unsafe(reason),
            Failure::NoThread(error) => {
                Refusal::NoThread(format!("cannot start a thread to read this file: {error}"))
            }
            Failure::Parse(error) => Refusal::Syntax(match chosen_by {
                Some(chosen_by) if error.is_other_dialect() => {
                    format!("{error} (parsed as {} via {chosen_by})", lang.name())
                }
                _ => error.to_string(),
            }),
        })
    }
}

pub fn parse(text: &str, lang: Lang) -> Result<ast::File, ParseError> {
    parser::parse(text, lang, INLINE_NESTING)
}

#[must_use]
pub fn read_loosely(text: &str, lang: Lang) -> Reading {
    parser::read(text, lang)
}

pub fn read<T: Send>(
    text: &str,
    lang: Lang,
    work: impl Fn(Result<ast::File, ParseError>) -> T + Sync,
) -> std::io::Result<T> {
    match parser::parse(text, lang, INLINE_NESTING) {
        Err(error) if error.is_too_deep() => {
            on_a_deep_stack(|nesting| work(parser::parse(text, lang, nesting)))
        }
        outcome => Ok(work(outcome)),
    }
}

fn format_text(text: &str, lang: Lang, options: Options) -> Result<String, Failure> {
    match stable(text, lang, options, INLINE_NESTING) {
        Err(Failure::Parse(error)) if error.is_too_deep() => {
            on_a_deep_stack(|nesting| stable(text, lang, options, nesting))
                .unwrap_or_else(|error| Err(Failure::NoThread(error)))
        }
        outcome => outcome,
    }
}

fn on_a_deep_stack<T: Send>(work: impl FnOnce(u32) -> T + Send) -> std::io::Result<T> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = rasp_write::stack::is_limited()
        .then(|| ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner));
    rasp_write::stack::run_aside(DEEP_STACK, |stack| work(nesting_on(stack)))
}

fn nesting_on(stack: usize) -> u32 {
    let levels = u32::try_from(stack.div_euclid(STACK_OF_A_LEVEL)).unwrap_or(u32::MAX);
    levels.clamp(INLINE_NESTING, parser::MAX_NESTING)
}

enum Step {
    Settled,
    Changed(String, Signature),
}

fn stable(text: &str, lang: Lang, options: Options, max_nodes: u32) -> Result<String, Failure> {
    let rounds = Rounds {
        lang,
        options,
        max_nodes,
        own_lines: OnceCell::new(),
    };
    let output = rounds.stable(text)?;
    let own_lines = rounds.own_lines.get().and_then(Option::as_ref);
    if own_lines.is_some_and(|own| output != text && !own.stay_the_same(text, &output)) {
        return Err(Failure::Unsafe(
            "reads its own lines, which formatting would change".to_owned(),
        ));
    }
    Ok(output)
}
fn unsettled() -> Failure {
    Failure::Unsafe("still changes when it is formatted again".to_owned())
}

struct Rounds {
    lang: Lang,
    options: Options,
    max_nodes: u32,
    own_lines: OnceCell<Option<OwnLines>>,
}

impl Rounds {
    fn stable(&self, text: &str) -> Result<String, Failure> {
        if !self.options.style.keep_padding {
            return self.settle(text, false, MAX_ROUNDS);
        }
        let mut last = self.padded(text)?;
        for _ in 0..MAX_ROUNDS {
            let next = self.padded(&last)?;
            if next == last {
                return Ok(last);
            }
            last = next;
        }
        Err(unsettled())
    }

    fn padded(&self, text: &str) -> Result<String, Failure> {
        self.settle(text, false, 1)
            .or_else(|_| self.settle(text, true, MAX_PADDING_ROUNDS))
    }

    fn settle(&self, text: &str, settle_padding: bool, limit: usize) -> Result<String, Failure> {
        let mut last = match self.round(text, settle_padding, None)? {
            Step::Settled => return Ok(text.to_owned()),
            Step::Changed(output, meaning) => (output, meaning),
        };
        for _ in 0..limit {
            let (output, meaning) = &last;
            last = match self.round(output, settle_padding, Some(meaning)) {
                Ok(Step::Settled) => return Ok(last.0),
                Ok(Step::Changed(output, meaning)) => (output, meaning),
                Err(Failure::Parse(error)) if !error.is_too_deep() => {
                    return Err(Failure::Unsafe(format!(
                        "would not parse after formatting: {error}"
                    )));
                }
                Err(failure) => return Err(failure),
            };
        }
        Err(unsettled())
    }

    fn round(
        &self,
        text: &str,
        settle_padding: bool,
        expected: Option<&Signature>,
    ) -> Result<Step, Failure> {
        let Options {
            simplify, style, ..
        } = self.options;
        let rewrites = simplify || style.minify;
        let mut file = parser::parse(text, self.lang, self.max_nodes)?;
        let parsed =
            (rewrites || expected.is_some()).then(|| signature(&file, !style.minify, text.len()));
        if expected.is_some() && expected != parsed.as_ref() {
            return Err(Failure::Unsafe(
                "would mean something else after formatting".to_owned(),
            ));
        }
        if expected.is_none() {
            if returns::would_be_lost(&file, text) {
                return Err(Failure::Unsafe(
                    "holds a carriage return in a string or here-document, which formatting would remove"
                        .to_owned(),
                ));
            }
            _ = self.own_lines.get_or_init(|| OwnLines::of(&file, text));
        }
        if rewrites {
            simplify::simplify(&mut file);
        }
        let output = printer::print(&file, style, settle_padding, text.len());
        if output == text.as_bytes() {
            return Ok(Step::Settled);
        }
        let output = String::from_utf8(output)
            .map_err(|_| Failure::Unsafe("would not be UTF-8 after formatting".to_owned()))?;
        let meaning = match parsed {
            Some(parsed) if rewrites => Signature {
                code: signature(&file, false, text.len()).code,
                comments: parsed.comments,
            },
            Some(parsed) => parsed,
            None => signature(&file, !style.minify, text.len()),
        };
        Ok(Step::Changed(output, meaning))
    }
}

#[cfg(test)]
mod tests {
    use super::{DEEP_STACK, INLINE_NESTING, nesting_on, parser};

    #[test]
    fn a_smaller_stack_reads_fewer_levels() {
        assert_eq!(nesting_on(DEEP_STACK), parser::MAX_NESTING);
        assert_eq!(nesting_on(64 << 20), 625);
        assert_eq!(nesting_on(16 << 20), 156);
        assert_eq!(nesting_on(0), INLINE_NESTING);
    }
}
