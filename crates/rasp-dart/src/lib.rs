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
    TooManyRounds,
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
            Self::TooManyRounds => f.write_str("its fixes need too many rounds"),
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
#[cfg(not(test))]
const LEAST_SEARCH_MEMORY: u64 = 8 << 20;
#[cfg(test)]
const LEAST_SEARCH_MEMORY: u64 = 64;
const MEMORY_PER_OUTPUT_BYTE: u64 = 8;
const SEARCH_SHARE_OF_LIMIT: u64 = 8;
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
            .spawn_scoped(scope, rasp_crash::carried(work))
            .map_err(|error| Error::Unexpected(format!("cannot start a thread: {error}")))?
            .join()
            .unwrap_or_else(|_| Err(Error::Unexpected("the formatter stopped early".into())))
    })
}

#[must_use]
pub fn is_dart_extension(extension: &str) -> bool {
    if cfg!(windows) {
        extension.eq_ignore_ascii_case("dart")
    } else {
        extension == "dart"
    }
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
    if options.memory_limit.is_some() && options.estimated_memory.is_none() {
        options.estimated_memory = Some(estimated_memory(source, &options)?);
    }
    Ok(options)
}

impl Options {
    pub(crate) fn search_memory(&self) -> usize {
        let left = self.memory_limit.map(|limit| {
            self.estimated_memory.map_or(limit, |needed| {
                let spare = limit.div_euclid(SEARCH_SHARE_OF_LIMIT);
                limit
                    .saturating_sub(needed)
                    .max(spare)
                    .max(LEAST_SEARCH_MEMORY)
            })
        });
        left.and_then(|left| usize::try_from(left).ok())
            .map_or(MOST_MEMORY, |left| left.min(MOST_MEMORY))
    }

    pub(crate) fn most_output(&self) -> usize {
        self.memory_limit
            .and_then(|limit| usize::try_from(limit.div_euclid(MEMORY_PER_OUTPUT_BYTE)).ok())
            .unwrap_or(usize::MAX)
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
        verify(&ast, &output, options)?;
    }
    Ok(output)
}

fn verify(before: &Ast, output: &str, options: &Options) -> Result<()> {
    let after = parse(output, options).map_err(|error| match error {
        Error::TimedOut | Error::TooLarge => error,
        _ => Error::Unexpected(format!("the formatted code would be broken: {error}")),
    })?;
    check::same_meaning(before, &after)
}

pub fn format_statement(source: &str, options: &Options) -> Result<String> {
    let text = format!("{STATEMENT_PREFIX}{source}\n }}");
    let ast = parse(&text, options)?;
    let statement = only_statement(&ast)
        .ok_or_else(|| Error::unsupported(0, "expected exactly one statement"))?;
    let output = write(&ast, statement, options, true)?;
    if output != source {
        check::same_code(source, &output)?;
        let wrap = |code: &str| format!("{STATEMENT_PREFIX}\n{code}\n }}");
        verify(&parse(&wrap(source), options)?, &wrap(&output), options)?;
    }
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
    use super::{Error, Options, Version, estimated_memory, format, pass};

    #[test]
    fn the_output_stays_within_the_limit() {
        let source = "final x = someFunction(firstArgument, anotherFunction(secondArgument, third), fourth);\n";
        for language_version in [Version::LATEST_SHORT_STYLE, Version::LATEST] {
            let options = |memory_limit, estimated_memory| Options {
                language_version,
                memory_limit,
                estimated_memory,
                ..Options::default()
            };
            assert!(pass(source, &options(None, None)).is_ok());
            assert!(pass(source, &options(Some(1 << 30), None)).is_ok());
            let no_output = options(Some(8), None);
            assert_eq!(pass(source, &no_output), Err(Error::TooLarge));
        }
    }

    #[test]
    fn a_file_that_just_fits_keeps_room_for_the_search_for_line_breaks() {
        let source = "final x = someFunction(firstArgument, anotherFunction(secondArgument, third), fourth);\n"
            .repeat(200);
        for language_version in [Version::LATEST_SHORT_STYLE, Version::LATEST] {
            let mut options = Options {
                language_version,
                memory_limit: Some(1 << 30),
                ..Options::default()
            };
            let needed = estimated_memory(&source, &options).unwrap();
            options.memory_limit = Some(needed);
            let found = format(&source, &options);
            assert!(found.is_ok(), "{found:?}");
        }
    }

    #[test]
    fn the_case_of_the_dart_extension_counts_only_off_windows() {
        assert!(super::is_dart_extension("dart"));
        assert!(!super::is_dart_extension("dar"));
        assert_eq!(super::is_dart_extension("DART"), cfg!(windows));
        assert_eq!(super::is_dart_extension("Dart"), cfg!(windows));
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
