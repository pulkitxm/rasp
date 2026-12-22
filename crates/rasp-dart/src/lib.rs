pub mod ast;
mod check;
pub mod config;
mod ext;
pub mod lint;
pub mod options;
mod parser;
mod scanner;
mod short;
mod tall;
pub mod token;

use std::fmt;

use ast::{Ast, Node, NodeId};
pub use options::{Options, TrailingCommas, Version};
use token::TokenKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Syntax { offset: usize, message: String },
    Unsupported { offset: usize, message: String },
    Unexpected(String),
    TimedOut,
}

impl Error {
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
            Self::TimedOut => f.write_str("formatting takes too long"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

const MAX_EXTRA_PASSES: usize = 6;
const STACK_SIZE: usize = 256 << 20;
const STATEMENT_PREFIX: &str = "void foo() { ";

pub fn parse(source: &str, options: &Options) -> Result<Ast> {
    parser::parse(scanner::scan(source, &options.features())?, options)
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
    on_large_stack(|| settle(source, options))
}

pub fn format_once(source: &str, options: &Options) -> Result<String> {
    on_large_stack(|| pass(source, options))
}

fn settle(source: &str, options: &Options) -> Result<String> {
    let mut output = pass(source, options)?;
    if output == source {
        return Ok(output);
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
        let formatted = parse(&output, options).map_err(|error| {
            Error::Unexpected(format!("the formatted code would be broken: {error}"))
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
