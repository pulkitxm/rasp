#![forbid(unsafe_code)]

mod ast;
mod editorconfig;
mod error;
mod lang;
mod lexer;
mod lint;
mod options;
mod parser;
mod pattern;
mod pos;
mod printer;
mod signature;
mod simplify;
mod tabwriter;
mod token;
mod walk;

use std::path::Path;

pub use lint::{
    CONFIG_NAMES, Config, Finding, Insertion, LintOptions, Replacement, Severity, Source, decode,
    lint,
};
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

enum Failure {
    Parse(ParseError),
    Other(String),
}

impl From<ParseError> for Failure {
    fn from(error: ParseError) -> Self {
        Self::Parse(error)
    }
}

impl Formatter {
    pub fn ignores(&self, path: &Path) -> Result<bool, String> {
        self.configs.ignores(path)
    }

    pub fn format(
        &self,
        path: &Path,
        text: &str,
        options: Option<&Options>,
    ) -> Result<String, String> {
        let options = match options {
            Some(options) => *options,
            None => self.configs.options(path, Lang::detect(path, text))?,
        };
        let lang = options.lang.unwrap_or_else(|| Lang::detect(path, text));
        format_text(text, lang, options)
    }
}

#[must_use]
pub fn same_script(before: &str, after: &str) -> bool {
    let read = |text| {
        parser::parse(text, Lang::Bash, parser::MAX_NESTING)
            .ok()
            .map(|file| signature(&file, true))
    };
    read(before).is_some_and(|tree| Some(tree) == read(after))
}

fn format_text(text: &str, lang: Lang, options: Options) -> Result<String, String> {
    if options.style.func_next_line && options.style.block_next_line {
        return Err(
            "function_next_line and block_next_line cannot be used at the same time".to_owned(),
        );
    }
    let outcome = match stable(text, lang, options, INLINE_NESTING) {
        Err(Failure::Parse(error)) if error.is_too_deep() => std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(DEEP_STACK)
                .spawn_scoped(scope, || stable(text, lang, options, parser::MAX_NESTING))
                .map_err(|error| Failure::Other(error.to_string()))?
                .join()
                .unwrap_or_else(|_| Err(Failure::Other("the formatter panicked".to_owned())))
        }),
        outcome => outcome,
    };
    outcome.map_err(|failure| match failure {
        Failure::Parse(error) => format!("{error} (parsed as {})", lang.name()),
        Failure::Other(error) => error,
    })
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
    Failure::Other("the formatted text does not settle; the file was left as it was".to_owned())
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
                    return Err(Failure::Other(format!(
                        "the formatted text does not parse, at {error}; the file was left as it was"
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
            return Err(Failure::Other(
                "formatting would change the meaning of the code; the file was left as it was"
                    .to_owned(),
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
            .map_err(|_| Failure::Other("the formatted text is not UTF-8".to_owned()))?;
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
