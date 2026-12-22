use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::empty_lines::{first_char, previous_line_ignoring_comments};
use crate::kind::Kind;
use crate::source::Range;

const LEADING_DOTS: [&str; 2] = ["tDOT", "tANDDOT"];

#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub name: &'static str,
    pub style: &'a str,
    pub node: Option<Node<'a>>,
    pub first_line: usize,
    pub last_line: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Beginning,
    End,
}

pub fn check_body<'a>(
    cx: &Cx<'a>,
    name: &'static str,
    style: &'a str,
    node: Node<'a>,
    body: Option<Node<'a>>,
    first_line: Option<usize>,
) {
    let body = Body {
        name,
        style,
        node: body,
        first_line: first_line.unwrap_or_else(|| node.first_line()),
        last_line: node.last_line(),
    };
    if (body.node.is_some() || style == "no_empty_lines")
        && !node.is_single_line()
        && body.first_line < body.last_line
    {
        body.check(cx);
    }
}

impl<'a> Body<'a> {
    fn check(&self, cx: &Cx<'a>) {
        let is_namespace = self
            .node
            .is_some_and(|n| n.is_any(&[Kind::Class, Kind::Module]));
        let (beginning, end) = match self.style {
            "empty_lines_except_namespace" => (!is_namespace, !is_namespace),
            "empty_lines_special" if is_namespace => (false, false),
            "empty_lines_special" => {
                if let Some(node) = self.node {
                    self.check_special(cx, node);
                }
                return;
            }
            "beginning_only" => (true, false),
            "ending_only" => (false, true),
            style => (style == "empty_lines", style == "empty_lines"),
        };
        self.check_beginning(cx, beginning);
        self.check_end(cx, end);
    }

    fn check_special(&self, cx: &Cx<'a>, node: Node<'a>) {
        let first = if node.is(Kind::Begin) {
            node.node(0)
        } else {
            Some(node)
        };
        if first.is_some_and(is_empty_line_required) {
            self.check_beginning(cx, true);
        } else {
            let deferred = node
                .is(Kind::Begin)
                .then(|| node.child_nodes().find(|&n| is_empty_line_required(n)))
                .flatten();
            let is_at_beginning = deferred.is_some_and(|child| {
                child.first_line() > self.first_line
                    && previous_line(cx, child) <= self.first_line + 1
            });
            if !is_at_beginning {
                self.check_beginning(cx, false);
            }
            if let Some(child) = deferred {
                check_deferred(cx, child);
            }
        }
        self.check_end(cx, true);
    }

    fn check_beginning(&self, cx: &Cx<'a>, wanted: bool) {
        let is_same_line = self.node.is_some_and(|node| {
            if wanted {
                node.first_line() == self.first_line
            } else {
                node.last_line() <= self.first_line
            }
        });
        if !is_same_line {
            self.check_line(cx, wanted, self.first_line + 1, Place::Beginning);
        }
    }

    fn check_end(&self, cx: &Cx<'a>, wanted: bool) {
        if !(wanted && self.node.is_some_and(|n| n.last_line() == self.last_line)) {
            self.check_line(cx, wanted, self.last_line - 1, Place::End);
        }
    }

    fn check_line(&self, cx: &Cx<'a>, wanted: bool, line: usize, place: Place) {
        let (state, location) = (
            if wanted {
                "Empty line missing"
            } else {
                "Extra empty line detected"
            },
            if place == Place::Beginning {
                "beginning"
            } else {
                "end"
            },
        );
        let message = format!("{state} at {} body {location}.", self.name);
        if wanted {
            let before = line + usize::from(place == Place::End);
            if !cx.line(line).is_empty() && !has_leading_dot(cx, before) {
                add_missing(cx, first_char(cx, before), message);
            }
        } else {
            check_extra(cx, line, message);
        }
    }
}

pub fn check_extra(cx: &Cx<'_>, line: usize, message: String) {
    if cx.line(line).is_empty() {
        let range = first_char(cx, line);
        cx.add(range, message, |fix| fix.remove(range));
    }
}

fn add_missing<'a>(cx: &Cx<'a>, range: Range<'a>, message: String) {
    cx.add(range, message, |fix| {
        fix.replace(range.begin().adjust(-1, 0), "\n\n");
    });
}

fn has_leading_dot(cx: &Cx<'_>, line: usize) -> bool {
    cx.first_token_of(cx.src.line_range(line))
        .is_some_and(|token| cx.token_line(token) == line && LEADING_DOTS.contains(&token.kind))
}

fn previous_line(cx: &Cx<'_>, node: Node<'_>) -> usize {
    previous_line_ignoring_comments(cx, node.first_line()).unwrap_or(1)
}

fn check_deferred<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let previous = node.left_sibling().node();
    if previous.is_some_and(|n| n.last_line() == node.first_line()) {
        return;
    }
    let line = previous_line(cx, node);
    if !cx.line(line).is_empty() {
        let kind = node.kind().name();
        let message = format!("Empty line missing before first {kind} definition");
        add_missing(cx, first_char(cx, line + 1), message);
    }
}

fn is_access_modifier(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.receiver().is_none()
        && node.is_method_in(&["private", "protected", "public"])
}

fn is_empty_line_required(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Def | Kind::Defs | Kind::Class | Kind::Module => true,
        Kind::If if node.is_modifier_form() => match (node.node(1), node.node(2)) {
            (Some(branch), None) | (None, Some(branch)) => is_access_modifier(branch),
            _ => false,
        },
        _ => is_access_modifier(node),
    }
}

#[must_use]
pub fn block_body_start_line(node: Node<'_>) -> Option<usize> {
    let begin = node.loc_begin()?.line();
    let arguments = node.args_node().filter(|args| args.child_count() > 0);
    Some(arguments.map_or(begin, |args| begin.max(args.last_line())))
}
