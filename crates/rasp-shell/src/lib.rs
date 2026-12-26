#![forbid(unsafe_code)]

mod ast;
mod editorconfig;
mod error;
mod lang;
mod lexer;
mod options;
mod parser;
mod pattern;
mod pos;
mod printer;
mod self_read;
mod signature;
mod simplify;
mod tabwriter;
mod token;
mod walk;

use std::path::Path;

pub use editorconfig::user_file;
pub use options::{Options, Style};
pub use parser::Lang;

use editorconfig::EditorConfigs;
use error::ParseError;
use signature::{Signature, signature};

const INLINE_NESTING: u32 = 48;
const DEEP_STACK: usize = 1 << 30;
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
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Syntax(text) | Self::Settings(text) | Self::Unsafe(text)) = self;
        f.write_str(text)
    }
}

impl std::error::Error for Refusal {}

enum Failure {
    Parse(ParseError),
    Unsafe(String),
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
        format_text(text, lang, options).map_err(|failure| match failure {
            Failure::Unsafe(reason) => Refusal::Unsafe(reason),
            Failure::Parse(error) => Refusal::Syntax(match chosen_by {
                Some(chosen_by) if error.is_other_dialect() => {
                    format!("{error} (parsed as {} via {chosen_by})", lang.name())
                }
                _ => error.to_string(),
            }),
        })
    }
}

fn format_text(text: &str, lang: Lang, options: Options) -> Result<String, Failure> {
    match checked(text, lang, options, INLINE_NESTING) {
        Err(Failure::Parse(error)) if error.is_too_deep() => std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(DEEP_STACK)
                .spawn_scoped(scope, || checked(text, lang, options, parser::MAX_NESTING))
                .map_err(|_| Failure::Parse(error))?
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        }),
        outcome => outcome,
    }
}

fn checked(text: &str, lang: Lang, options: Options, max_nodes: u32) -> Result<String, Failure> {
    let output = stable(text, lang, options, max_nodes)?;
    if output != text && self_read::may_read_itself(text) {
        let file = parser::parse(text, lang, max_nodes)?;
        if !self_read::reads_the_same(&file, text, &output) {
            return Err(Failure::Unsafe(
                "reads its own lines, which formatting would change".to_owned(),
            ));
        }
    }
    Ok(output)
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
    };
    if !options.style.keep_padding {
        return rounds.settle(text, false, MAX_ROUNDS);
    }
    let mut last = rounds.padded(text)?;
    for _ in 0..MAX_ROUNDS {
        let next = rounds.padded(&last)?;
        if next == last {
            return Ok(last);
        }
        last = next;
    }
    Err(unsettled())
}

fn unsettled() -> Failure {
    Failure::Unsafe("still changes when it is formatted again".to_owned())
}

struct Rounds {
    lang: Lang,
    options: Options,
    max_nodes: u32,
}

impl Rounds {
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
        let parsed = (rewrites || expected.is_some()).then(|| signature(&file, !style.minify));
        if expected.is_some() && expected != parsed.as_ref() {
            return Err(Failure::Unsafe(
                "would mean something else after formatting".to_owned(),
            ));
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
                code: signature(&file, false).code,
                comments: parsed.comments,
            },
            Some(parsed) => parsed,
            None => signature(&file, !style.minify),
        };
        Ok(Step::Changed(output, meaning))
    }
}
