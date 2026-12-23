pub mod ast;
mod check;
pub mod config;
mod constraint;
mod ext;
pub mod lint;
mod memory;
pub mod options;
mod parser;
mod project;
mod scanner;
mod short;
mod tall;
pub mod token;

use std::fmt;

use ast::{Ast, Node, NodeId};
pub use memory::estimated_memory;
pub use options::{Options, TrailingCommas, Version};
use token::TokenKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Syntax { offset: usize, message: String },
    Unsupported { offset: usize, message: String },
    Unexpected(String),
    TimedOut,
    TooLarge,
    OverMemory { needed: u64, limit: u64 },
}

impl Error {
    fn moved(self, by: usize) -> Self {
        match self {
            Self::Syntax { offset, message } => Self::Syntax {
                offset: offset + by,
                message,
            },
            Self::Unsupported { offset, message } => Self::Unsupported {
                offset: offset + by,
                message,
            },
            other => other,
        }
    }

    pub fn syntax(offset: u32, message: impl Into<String>) -> Self {
        Self::Syntax {
            offset: offset as usize,
            message: message.into(),
        }
    }

    pub fn unsupported(offset: u32, message: impl Into<String>) -> Self {
        Self::Unsupported {
            offset: offset as usize,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { message, .. }
            | Self::Unsupported { message, .. }
            | Self::Unexpected(message) => f.write_str(message),
            Self::TimedOut => f.write_str("the file takes too long"),
            Self::TooLarge => f.write_str("formatting the file takes too much memory"),
            Self::OverMemory { needed, limit } => write!(
                f,
                "it needs about {needed} MiB of memory, more than the {limit} MiB limit (`[limits] memory`)"
            ),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(not(test))]
const MOST_MEMORY: usize = 256 << 20;
#[cfg(test)]
const MOST_MEMORY: usize = 1 << 20;
const MAX_EXTRA_PASSES: usize = 6;
const LEAST_SEARCH_MEMORY: u64 = 8 << 20;
const STACK_SIZE: usize = 256 << 20;
const STATEMENT_PREFIX: &str = "void foo() { ";

const BYTE_ORDER_MARK: char = '\u{feff}';

pub fn parse(source: &str, options: &Options) -> Result<Ast> {
    let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
    scanner::scan(text, &options.features())
        .and_then(|scanned| parser::parse(scanned, options))
        .map_err(|error| error.moved(source.len() - text.len()))
}

fn on_large_stack<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, work)
            .map_err(|error| Error::Unexpected(format!("cannot start a thread: {error}")))?
            .join()
            .unwrap_or_else(|_| Err(Error::Unexpected("the formatter stopped early".into())))
    })
}

pub fn format(source: &str, options: &Options) -> Result<String> {
    let options = &within_memory_limit(source, options)?;
    on_large_stack(|| settle(source, options))
}

pub fn format_once(source: &str, options: &Options) -> Result<String> {
    let options = &within_memory_limit(source, options)?;
    on_large_stack(|| pass(source, options))
}

fn within_memory_limit(source: &str, options: &Options) -> Result<Options> {
    let mut options = options.clone();
    if let Some(limit) = options.memory_limit {
        let needed = match options.estimated_memory {
            Some(needed) => needed,
            None => estimated_memory(source, &options)?,
        };
        let left = limit.saturating_sub(needed);
        options.memory_limit = Some(left.max(LEAST_SEARCH_MEMORY));
    }
    Ok(options)
}

impl Options {
    pub(crate) fn search_memory(&self) -> usize {
        self.memory_limit
            .and_then(|limit| usize::try_from(limit).ok())
            .map_or(MOST_MEMORY, |limit| limit.min(MOST_MEMORY))
    }
}

fn settle(source: &str, options: &Options) -> Result<String> {
    let mut output = pass(source, options)?;
    if output == source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source) {
        return Ok(source.to_owned());
    }
    for _ in 0..MAX_EXTRA_PASSES {
        let next = pass(&output, options)?;
        if next == output {
            return Ok(output);
        }
        output = next;
    }
    Err(Error::Unexpected(
        "formatting changes the file again on every run".into(),
    ))
}

fn pass(source: &str, options: &Options) -> Result<String> {
    let ast = parse(source, options)?;
    let output = write(&ast, ast.root, options, false)?;
    if output != source {
        check::same_code(source, &output)?;
        let formatted = parse(&output, options).map_err(|error| match error {
            Error::TimedOut | Error::TooLarge => error,
            _ => Error::Unexpected(format!("the formatted code would be broken: {error}")),
        })?;
        check::same_meaning(&ast, &formatted)?;
    }
    Ok(output)
}

pub fn format_statement(source: &str, options: &Options) -> Result<String> {
    let text = format!("{STATEMENT_PREFIX}{source}\n }}");
    let ast = parse(&text, options)?;
    let statement = only_statement(&ast)
        .ok_or_else(|| Error::unsupported(0, "expected exactly one statement"))?;
    let output = write(&ast, statement, options, true)?;
    check::same_code(source, &output)?;
    Ok(output)
}

fn only_statement(ast: &Ast) -> Option<NodeId> {
    let Node::CompilationUnit(unit) = ast.node(ast.root) else {
        return None;
    };
    let Node::FunctionDeclaration(function) = ast.node(*ast.list(unit.declarations).first()?)
    else {
        return None;
    };
    let Node::FunctionExpression(function) = ast.node(function.function_expression) else {
        return None;
    };
    let Node::BlockFunctionBody(body) = ast.node(function.body) else {
        return None;
    };
    let Node::Block(block) = ast.node(body.block) else {
        return None;
    };
    let statement = *ast.list(block.statements).first()?;
    (ast.kind(ast.next(ast.end(statement))) == TokenKind::CloseBrace).then_some(statement)
}

fn write(ast: &Ast, node: NodeId, options: &Options, statement: bool) -> Result<String> {
    let line_ending = match ast.line_starts.get(1) {
        Some(&start) if ast.source[..start as usize].ends_with("\r\n") => "\r\n",
        _ => "\n",
    };
    let version = ast
        .language_version
        .map_or(options.language_version, |comment| Version {
            major: comment.major,
            minor: comment.minor,
        });
    if version > Version::LATEST_SHORT_STYLE {
        tall::format(ast, node, options, version, line_ending, statement)
    } else {
        short::format(ast, node, options, line_ending, statement)
    }
}

#[cfg(test)]
mod tests {
    use super::{Error, LEAST_SEARCH_MEMORY, Options, Version, format, pass, within_memory_limit};

    #[test]
    fn the_search_for_line_breaks_gets_what_the_limit_leaves() {
        let source = "final x = someFunction(firstArgument, anotherFunction(secondArgument, third), fourthArgument);\n";
        for language_version in [Version::LATEST_SHORT_STYLE, Version::LATEST] {
            let options = |memory_limit| Options {
                language_version,
                memory_limit,
                ..Options::default()
            };
            assert!(pass(source, &options(None)).is_ok());
            assert_eq!(pass(source, &options(Some(1))), Err(Error::TooLarge));
            let spent = Options {
                estimated_memory: Some(1 << 30),
                ..options(Some(1 << 30))
            };
            let left = within_memory_limit(source, &spent).map(|options| options.memory_limit);
            assert_eq!(left, Ok(Some(LEAST_SEARCH_MEMORY)));
        }
    }

    fn stops_at_the_memory_limit(code: &str, language_version: Version) -> bool {
        let options = Options {
            language_version,
            ..Options::default()
        };
        format(&format!("final x = {code};\n"), &options) == Err(Error::TooLarge)
    }

    #[test]
    fn both_styles_stop_at_the_memory_limit() {
        let deep = |depth: usize| format!("{}1{}", "f(".repeat(depth), ")".repeat(depth));
        let long = |count: usize| {
            let calls: Vec<String> = (0..count).map(|index| format!("g(a, b{index})")).collect();
            format!("f({})", calls.join(", "))
        };
        let tree = |depth: usize| {
            (0..depth).fold("a".to_owned(), |inner, _| {
                format!("f({inner}, {inner}, name: {inner})")
            })
        };
        let short = Version::LATEST_SHORT_STYLE;
        assert!(!stops_at_the_memory_limit(&deep(20), short));
        assert!(stops_at_the_memory_limit(&deep(100), short));
        assert!(!stops_at_the_memory_limit(&long(50), short));
        assert!(stops_at_the_memory_limit(&long(1_000), short));
        assert!(!stops_at_the_memory_limit(&tree(4), Version::LATEST));
        assert!(stops_at_the_memory_limit(&tree(9), Version::LATEST));
    }
}
