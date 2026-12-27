use super::property::{Property, Style, initializer};
use super::signature::is_signature;
use super::structure::is_structure;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{by_whole_lines, spaces};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class, Kind::Send],
    methods: &["extend", "include", "prepend"],
    autocorrect: true,
    make: |_| Box::new(ForbidTStruct),
    ..CopDef::new("Sorbet/ForbidTStruct")
};

crate::patterns! {
    PROPERTIES = r"(const (const {nil? cbase} :T) :Props)";
    PROPERTY = r"(send nil? {:const :prop} ...)";
    EXTENSION = r"(send _ :extend (const (const {nil? cbase} :T) :Sig))";
}

const SCOPES: &[Kind] = &[
    Kind::Class,
    Kind::Def,
    Kind::Defs,
    Kind::Module,
    Kind::Sclass,
];

struct ForbidTStruct;

struct Conversion<'a> {
    class: Node<'a>,
    superclass: Node<'a>,
    style: Style,
    properties: Vec<Property<'a>>,
    extension: Option<Node<'a>>,
}

fn statements(class: Node<'_>) -> Vec<Node<'_>> {
    match class.body() {
        Some(body) if body.is(Kind::Begin) && body.loc_begin().is_none() => {
            body.child_nodes().collect()
        }
        Some(body) => vec![body],
        None => Vec::new(),
    }
}

fn is_property(node: Node<'_>) -> bool {
    PROPERTY.matches(node)
}

fn hides_property(statements: &[Node<'_>]) -> bool {
    let is_hiding = |node: &Node<'_>| {
        node.is(Kind::Send)
            && node.receiver().is_none()
            && !node.has_arguments()
            && node.is_method_in(&["private", "protected"])
    };
    let hidden = statements.iter().skip_while(|node| !is_hiding(node));
    hidden.into_iter().any(|node| is_property(*node))
}

fn has_nested_property(statement: Node<'_>) -> bool {
    let mut open: Vec<_> = statement.child_nodes().collect();
    while let Some(node) = open.pop() {
        if is_property(node) || EXTENSION.matches(node) {
            return true;
        }
        if !node.is_any(SCOPES) {
            open.extend(node.child_nodes());
        }
    }
    false
}

fn is_replaceable<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let range = node.range();
    let comments = cx.comments_in_lines(range.line(), range.last_line());
    let line = cx.src.line_range(range.last_line());
    let rest = cx.src.slice(range.end_pos(), line.end_pos());
    let rest = rest.trim();
    range.begins_its_line()
        && (rest.is_empty() || rest.starts_with('#'))
        && comments
            .iter()
            .all(|comment| comment.line() == range.line())
}

impl<'a> Conversion<'a> {
    fn new(cx: &Cx<'a>, class: Node<'a>, superclass: Node<'a>) -> Option<Self> {
        let style = match cx.config.str("AutocorrectStyle") {
            Some("rbs") => Style::Rbs,
            Some("sig") | None => Style::Sig,
            _ => return None,
        };
        let statements = statements(class);
        let has_scope = |statement: &Node<'a>| !statement.is_any(SCOPES);
        let is_initializer =
            |statement: &Node<'a>| statement.is(Kind::Def) && statement.is_method("initialize");
        if statements.iter().any(is_initializer)
            || (statements.iter().copied())
                .filter(has_scope)
                .any(has_nested_property)
        {
            return None;
        }
        let calls = statements.iter().copied().filter(|call| is_property(*call));
        let properties: Option<Vec<_>> = calls
            .filter(|call| is_replaceable(cx, *call) || class.is_single_line())
            .map(|call| Property::new(call, style, cx.keeps_code()))
            .collect();
        let properties = properties?;
        let count = statements.iter().filter(|call| is_property(**call)).count();
        let extension = statements
            .iter()
            .copied()
            .find(|call| EXTENSION.matches(*call));
        let conversion = Self {
            class,
            superclass,
            style,
            properties,
            extension,
        };
        let is_complete = conversion.properties.len() == count;
        (is_complete && conversion.is_possible(cx, &statements)).then_some(conversion)
    }

    fn is_possible(&self, cx: &Cx<'a>, statements: &[Node<'a>]) -> bool {
        if self.class.is_single_line() && !statements.is_empty() {
            return false;
        }
        let names: Vec<_> = self
            .properties
            .iter()
            .map(|property| property.name)
            .collect();
        let reads_property = |node: Node<'a>| {
            node.is(Kind::Send) && node.receiver().is_none() && names.contains(&node.method_name())
        };
        let mut fallbacks = (self.properties.iter())
            .filter_map(Property::fallback_value)
            .flat_map(Node::each_node);
        let mut duplicates = names.iter().enumerate();
        let removes_needed_extension = self.style == Style::Rbs
            && self.extension.is_some()
            && statements.iter().any(|statement| is_signature(*statement));
        if cx.keeps_code()
            && (hides_property(statements)
                || (self.properties.iter()).any(Property::is_computed_elsewhere))
        {
            return false;
        }
        !fallbacks.any(|node| reads_property(node) || node.is_heredoc())
            && !duplicates.any(|(index, name)| names[..index].contains(name))
            && !removes_needed_extension
            && self
                .extension
                .is_none_or(|extension| self.style == Style::Sig || is_replaceable(cx, extension))
    }

    fn correct(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        let Some(name) = self.class.node(0) else {
            return;
        };
        fix.remove(cx.range(name.end_pos(), self.superclass.end_pos()));
        if self.class.is_single_line() {
            return;
        }
        match (self.style, self.extension) {
            (Style::Rbs, Some(extension)) => fix.remove(by_whole_lines(extension, true)),
            (Style::Sig, None) => {
                let indent = spaces(self.class.column());
                fix.insert_after(name, format!("\n{indent}  extend T::Sig\n"));
            }
            _ => {}
        }
        for (index, property) in self.properties.iter().enumerate() {
            replace_property(cx, fix, property, index == 0);
        }
        if let Some(last) = self.properties.last() {
            let text = initializer(cx, &self.properties, self.style);
            fix.insert_after(by_whole_lines(last.node, true), text);
        }
    }
}

fn replace_property<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    property: &Property<'a>,
    is_first: bool,
) {
    let line = property.node.first_line();
    let indent = spaces(property.node.column());
    let is_separated = is_first || cx.line(line - 1).trim().is_empty();
    let mut text = if is_separated { "" } else { "\n" }.to_owned();
    for comment in cx.comments_in_lines(line, line) {
        text += &format!("{indent}{}\n", comment.text());
    }
    text += &property.attribute(&indent);
    fix.replace(by_whole_lines(property.node, false), text);
}

impl<'a> Cop<'a> for ForbidTStruct {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Send) {
            let is_library =
                |argument: Node<'a>| argument.each_node().any(|part| PROPERTIES.matches(part));
            let arguments = node.arguments();
            if node.receiver().is_none() && arguments.len() == 1 && is_library(arguments[0]) {
                let message = "Using `T::Props` or its variants is deprecated in this codebase.";
                cx.offense(node, message);
            }
            return;
        }
        let Some(superclass) = node.node(1).filter(|class| is_structure(*class)) else {
            return;
        };
        let message = "Using `T::Struct` or its variants is deprecated in this codebase.";
        cx.add(node, message, |fix| {
            if let Some(conversion) = Conversion::new(cx, node, superclass) {
                conversion.correct(cx, fix);
            }
        });
    }
}
