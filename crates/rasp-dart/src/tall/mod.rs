mod chain_builder;
mod comments;
mod contents;
mod control_flow;
mod factory;
mod layout;
mod list_builder;
mod output;
mod piece;
mod sequence_builder;
mod solver;
mod state;
mod style;
mod type_builder;
mod visitor;
mod writer;

use crate::ast::{Ast, CompilationUnit, Node, NodeId};
use crate::options::{Options, Version};
use crate::{Error, Result};

use output::Output;
use sequence_builder::SequenceBuilder;
use solver::{Root, Solver};
use style::Style;
use writer::Visitor;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectiveSection {
    Dart,
    Package,
    Other,
}

fn directive_section(ast: &Ast, directive: NodeId) -> Option<DirectiveSection> {
    let uri = match ast.node(directive) {
        Node::ImportDirective(node) => node.uri,
        Node::ExportDirective(node) => node.uri,
        _ => return None,
    };
    let uri = ast.string_value(uri)?;
    Some(if uri.starts_with("dart:") {
        DirectiveSection::Dart
    } else if uri.starts_with("package:") {
        DirectiveSection::Package
    } else {
        DirectiveSection::Other
    })
}

fn has_braced_type_body(ast: &Ast, style: Style, declaration: NodeId) -> bool {
    let body = match ast.node(declaration) {
        Node::ClassDeclaration(node) => node.body,
        Node::EnumDeclaration(node) => node.body,
        Node::ExtensionDeclaration(node) => node.body,
        Node::ExtensionTypeDeclaration(node) if style.is_3_13_or_later => node.body,
        Node::MixinDeclaration(node) if style.is_3_13_or_later => node.body,
        _ => return false,
    };
    matches!(
        ast.node(body),
        Node::BlockClassBody(_) | Node::BlockEnumBody(_)
    )
}

fn visit_unit(v: &mut Visitor<'_>, sequence: &mut SequenceBuilder, unit: &CompilationUnit) {
    if let Some(script_tag) = unit.script_tag {
        sequence.visit(v, script_tag);
        sequence.add_blank();
    }
    let mut directives = v.list(unit.directives);
    if let [first, rest @ ..] = directives
        && matches!(v.ast.node(*first), Node::LibraryDirective(_))
    {
        sequence.visit(v, *first);
        sequence.add_blank();
        directives = rest;
    }
    let mut preceding = None;
    for &directive in directives {
        let mut needs_blank = false;
        if v.style.is_3_13_or_later {
            let section = directive_section(v.ast, directive);
            needs_blank = section.is_some() && preceding.is_some() && section != preceding;
            preceding = section;
        }
        sequence.visit_spaced(v, directive, needs_blank);
    }
    sequence.add_blank();
    let mut needs_blank = false;
    for &declaration in v.list(unit.declarations) {
        let add_blank_lines = has_braced_type_body(v.ast, v.style, declaration);
        sequence.visit_spaced(v, declaration, needs_blank || add_blank_lines);
        needs_blank = add_blank_lines || v.ast.has_non_empty_body(declaration);
    }
}

fn page_width_from_comment(ast: &Ast, node: NodeId) -> Option<usize> {
    ast.comments_before(ast.begin(node))
        .iter()
        .find_map(|comment| {
            let digits = ast
                .comment_text(comment)
                .strip_prefix("// dart format width=")?;
            let is_number = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
            is_number.then(|| digits.parse().ok())
        })
        .flatten()
}

pub(crate) fn format(
    ast: &Ast,
    node: NodeId,
    options: &Options,
    version: Version,
    line_ending: &str,
    statement: bool,
) -> Result<String> {
    let style = Style::new(options, version, page_width_from_comment(ast, node));
    let mut visitor = Visitor::new(ast, style);
    let mut sequence = SequenceBuilder::default();
    let end = if let Node::CompilationUnit(unit) = ast.node(node) {
        visit_unit(&mut visitor, &mut sequence, unit);
        unit.eof
    } else {
        sequence.visit(&mut visitor, node);
        ast.next(ast.end(node))
    };
    sequence.add_comments_before(&mut visitor, end);
    let root = sequence.build(&mut visitor, false);
    if let Some(message) = visitor.error {
        return Err(Error::unsupported(0, message));
    }
    let mut pieces = visitor.pieces;
    pieces.measure(root);
    if style.pins_by_page_width_before_solving() {
        let width = i64::try_from(style.page_width.saturating_sub(style.indent));
        pieces.pin_by_page_width(root, width.unwrap_or(i64::MAX));
    }
    let mut output = Output::new(ast, line_ending, options.most_output());
    let indent = u32::try_from(style.indent).unwrap_or(0);
    let mut solver = Solver::new(&pieces, style, options.deadline, options.search_memory());
    solver.write(
        Root {
            piece: root,
            state: None,
            indent,
            subsequent_indent: indent,
        },
        &mut output,
    );
    if let Some(stopped) = solver.stopped {
        return Err(stopped);
    }
    output.finish(!statement)
}
