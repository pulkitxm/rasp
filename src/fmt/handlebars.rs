use anyhow::{Result, anyhow, bail};
use rasp_handlebars::{Embed, HandlebarsError, SameCode, format};

use super::options::{EndOfLine, Options, WhitespaceSensitivity};

const BYTE_ORDER_MARK: char = '\u{feff}';

fn settings(options: &Options) -> rasp_handlebars::Options {
    rasp_handlebars::Options {
        print_width: options.print_width_or(80).into(),
        indent_width: options.tab_width_or(2).into(),
        use_tabs: options.tabs(),
        single_quote: options.single_quote.unwrap_or(false),
        ignores_whitespace: options.html_whitespace_sensitivity
            == Some(WhitespaceSensitivity::Ignore),
        max_depth: crate::nesting::fmt_levels(),
    }
}

fn refusal(error: &HandlebarsError, text: &str) -> anyhow::Error {
    if error.is_too_deep {
        return anyhow!("{}, too deep to format", crate::nesting::fmt_reason());
    }
    let (line, column) = error.position(text);
    anyhow!("line {line}, column {column}: {error}")
}

fn with_line_ending(text: String, ending: EndOfLine) -> String {
    match ending {
        EndOfLine::Crlf => text.replace('\n', "\r\n"),
        EndOfLine::Cr => text.replace('\n', "\r"),
        EndOfLine::Lf | EndOfLine::Auto => text,
    }
}

pub(super) fn format_handlebars(
    text: &str,
    options: &Options,
    keeps_code: &dyn Fn(),
) -> Result<String> {
    let (mark, body) = text
        .strip_prefix(BYTE_ORDER_MARK)
        .map_or((false, text), |body| (true, body));
    let body = if body.contains('\r') {
        body.replace("\r\n", "\n").replace('\r', "\n").into()
    } else {
        std::borrow::Cow::Borrowed(body)
    };
    let formatted = with_code(&body, options, keeps_code, &|embed, same_code| {
        format(&body, &settings(options), embed, same_code)
    })?;
    let mut out = with_line_ending(formatted, options.line_ending_for(text));
    if mark {
        out.insert(0, BYTE_ORDER_MARK);
    }
    Ok(out)
}

type Run<'r> = dyn Fn(&Embed<'_>, &SameCode<'_>) -> Result<String, HandlebarsError> + 'r;

#[cfg(not(feature = "js"))]
fn with_code(text: &str, _: &Options, _: &dyn Fn(), run: &Run<'_>) -> Result<String> {
    run(&|_, _, _| None, &|_, before, after| before == after).map_err(|error| refusal(&error, text))
}

#[cfg(feature = "js")]
fn with_code(
    text: &str,
    options: &Options,
    keeps_code: &dyn Fn(),
    run: &Run<'_>,
) -> Result<String> {
    use super::oxc::{self, Language};
    use super::same_js;

    let allocator = oxc_allocator::Allocator::default();
    let coder = code::Coder::new(options, text, &allocator);
    let script = Language::Js(oxc_formatter::SourceType::jsx());
    let formatted = run(
        &|code, text, level| {
            if !options.embedded_formatting() {
                return None;
            }
            let formatted = coder.format(code, text, level);
            if formatted.is_none() {
                keeps_code();
            }
            formatted
        },
        &|_, before, after| {
            same_js::same(same_js::Code::Module, before, after, &|code| {
                oxc::format(options, script, code).ok()
            })
        },
    );
    coder.finish(text)?;
    match formatted {
        Ok(formatted) => Ok(formatted),
        Err(error) => bail!(refusal(&error, text)),
    }
}

#[cfg(feature = "js")]
mod code {
    use anyhow::Result;
    use oxc_allocator::{Allocator, ArenaVec};
    use oxc_formatter_core::{
        Document, FormatElement, IndentStyle, IndentWidth, LineEnding, LineMode, PrintWidth,
        PrinterOptions, Tag,
    };
    use rasp_handlebars::{Code, Embedded};

    use crate::fmt::depth::{Syntax, is_too_deep};
    use crate::fmt::markup::embed::Embedder;
    use crate::fmt::options::Options;
    use crate::fmt::oxc::{self, Language};

    pub(super) struct Coder<'a> {
        options: &'a Options,
        allocator: &'a Allocator,
        embedder: Embedder<'a>,
    }

    impl<'a> Coder<'a> {
        pub(super) fn new(options: &'a Options, text: &str, allocator: &'a Allocator) -> Self {
            Self {
                options,
                allocator,
                embedder: Embedder::new(options, text, allocator),
            }
        }

        pub(super) fn finish(self, text: &str) -> Result<()> {
            self.embedder.refuse_lost_sign(text)?;
            self.embedder.into_refusal(text)
        }

        pub(super) fn format(&self, code: Code, text: &str, level: usize) -> Option<Embedded> {
            let syntax = match code {
                Code::Script { .. } => Syntax::Script { jsx: true },
                Code::Style => Syntax::Css,
                Code::Yaml => Syntax::Yaml,
            };
            let overflows = matches!(code, Code::Script { .. })
                && crate::nesting::overflows_the_formatter(text.as_bytes(), true);
            if overflows || is_too_deep(text, syntax, crate::nesting::fmt_levels()) {
                return None;
            }
            let text = self.allocator.alloc_str(text);
            let elements = match code {
                Code::Script { module } => rasp_svelte_fmt::escape_script_ends(
                    self.allocator,
                    self.embedder.plain_script(text, module)?,
                ),
                Code::Style => self
                    .embedder
                    .format(rasp_svelte_fmt::Code::Style("css"), text)?,
                Code::Yaml => {
                    let broken = oxc::format(self.options, Language::Yaml, text).ok()?;
                    let broken = broken.replace("\r\n", "\n").replace('\r', "\n");
                    return Some(Embedded { flat: None, broken });
                }
            };
            let broken = self.print(elements, level)?;
            Some(Embedded {
                flat: (!broken.contains('\n')).then(|| broken.clone()),
                broken,
            })
        }

        fn print(&self, code: Vec<FormatElement<'a>>, level: usize) -> Option<String> {
            let levels = |tag: fn() -> Tag| {
                std::iter::repeat_with(move || FormatElement::Tag(tag())).take(level)
            };
            let indented = levels(|| Tag::StartIndent)
                .chain([FormatElement::Line(LineMode::Hard)])
                .chain(code)
                .chain(levels(|| Tag::EndIndent));
            let elements = ArenaVec::from_iter_in(indented, &self.allocator);
            let options = PrinterOptions {
                indent_width: IndentWidth::try_from(self.options.tab_width_or(2)).ok()?,
                print_width: PrintWidth::new(self.options.print_width_or(80).into()),
                line_ending: LineEnding::Lf,
                indent_style: if self.options.tabs() {
                    IndentStyle::Tab
                } else {
                    IndentStyle::Space
                },
            };
            let printed = Document::new(elements, Vec::new()).print(0, options).ok()?;
            let code = printed.into_code();
            Some(code.trim().to_owned())
        }
    }
}
