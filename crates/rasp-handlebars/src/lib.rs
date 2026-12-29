mod check;
mod doc;
mod front_matter;
mod html;
mod lexer;
mod print;
mod syntax;
mod text;
mod tree;

use std::borrow::Cow;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub print_width: usize,
    pub indent_width: usize,
    pub use_tabs: bool,
    pub single_quote: bool,
    pub ignores_whitespace: bool,
    pub max_depth: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            print_width: 80,
            indent_width: 2,
            use_tabs: false,
            single_quote: false,
            ignores_whitespace: false,
            max_depth: 1000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    Script { module: bool },
    Style,
    Yaml,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Embedded {
    pub flat: Option<String>,
    pub broken: String,
}

pub type Embed<'e> = dyn Fn(Code, &str, usize) -> Option<Embedded> + 'e;

pub type SameCode<'c> = dyn Fn(Code, &str, &str) -> bool + 'c;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlebarsError {
    pub message: Cow<'static, str>,
    pub at: usize,
    pub is_too_deep: bool,
}

impl HandlebarsError {
    pub(crate) fn new(message: impl Into<String>, at: usize) -> Self {
        Self {
            message: Cow::Owned(message.into()),
            at,
            is_too_deep: false,
        }
    }

    pub(crate) const fn too_deep(at: usize) -> Self {
        Self {
            message: Cow::Borrowed("nested too deep"),
            at,
            is_too_deep: true,
        }
    }

    #[must_use]
    pub fn position(&self, text: &str) -> (usize, usize) {
        let before = text.get(..self.at).unwrap_or(text);
        let line = text::count_lines(before) + 1;
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        let column = before.get(start..).unwrap_or_default().chars().count() + 1;
        (line, column)
    }
}

impl fmt::Display for HandlebarsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HandlebarsError {}

fn with_template<T>(
    source: &str,
    max_depth: usize,
    work: impl FnOnce(&str, &[tree::Node<'_>]) -> T,
) -> Result<T, HandlebarsError> {
    let front = front_matter::find(source);
    let blanked = front.map(|front| front.blanked(source));
    let text = blanked.as_deref().unwrap_or(source);
    let statements = syntax::parse(text, max_depth)?;
    let mut nodes = html::build(text, statements, max_depth)?;
    if let Some(front) = front {
        let node = tree::Node {
            kind: tree::NodeKind::FrontMatter(front),
            start: 0,
            end: front.raw.len(),
        };
        nodes.insert(0, node);
    }
    Ok(work(text, &nodes))
}

pub fn format(
    source: &str,
    options: &Options,
    embed: &Embed<'_>,
    same_code: &SameCode<'_>,
) -> Result<String, HandlebarsError> {
    with_template(source, options.max_depth, |text, nodes| {
        let printer = print::Printer {
            source: text,
            options,
            embed,
        };
        let layout = doc::Layout {
            print_width: options.print_width,
            indent_width: options.indent_width,
            use_tabs: options.use_tabs,
        };
        let output = doc::print(&printer.template(nodes), layout);
        let check = check::Check {
            is_loose: options.ignores_whitespace,
            same_code,
        };
        let changed = |what: &str| {
            let message = format!("formatting would change {what}");
            Err(HandlebarsError::new(message, 0))
        };
        if output == text {
            return Ok(output);
        }
        match with_template(&output, options.max_depth, |_, again| {
            check.templates(nodes, again).map_err(str::to_owned)
        }) {
            Ok(Ok(())) => Ok(output),
            Ok(Err(what)) => changed(&what),
            Err(error) => changed(&format!("how the file parses ({error})")),
        }
    })?
}
