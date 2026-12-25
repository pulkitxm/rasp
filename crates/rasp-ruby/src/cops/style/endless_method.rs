use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::endless_method::{
    ambiguous_operation, correct_to_multiline, is_ambiguous_enclosing_operation, receiver_text,
};
use crate::cops::shared::endless_method_body_help::is_endless_method_body;
use crate::cops::shared::line_length::line_length;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};
use crate::util::signed;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 30,
    autocorrect: true,
    incompatible: &[
        "Lint/LiteralAsCondition",
        "Lint/UselessTimes",
        "Style/GuardClause",
        "Style/IdenticalConditionalBranches",
        "Style/IfUnlessModifier",
        "Style/MethodCallWithArgsParentheses",
        "Style/MethodDefParentheses",
        "Style/RaiseArgs",
        "Style/WhileUntilModifier",
    ],
    make: |_| Box::new(EndlessMethod),
    ..CopDef::new("Style/EndlessMethod")
};

struct EndlessMethod;

const MULTI_LINE: &str = "Avoid endless method definitions with multiple lines.";

struct Definition<'a> {
    node: Node<'a>,
    name: Range<'a>,
    arguments: Option<Node<'a>>,
    body: Node<'a>,
    end: Range<'a>,
}

impl<'a> Definition<'a> {
    fn new(node: Node<'a>) -> Option<Self> {
        Some(Self {
            node,
            name: node.loc_name()?,
            arguments: node.args_node().filter(|_| node.has_arguments()),
            body: node.body()?,
            end: node.loc_end()?,
        })
    }

    fn unparenthesized_arguments(&self) -> Option<Node<'a>> {
        self.arguments.filter(|args| args.loc_begin().is_none())
    }

    fn signature_to_body(&self) -> Range<'a> {
        let begin = self
            .arguments
            .map_or_else(|| self.name.end_pos(), Node::end_pos);
        self.name.src.range(begin, self.body.begin_pos())
    }

    fn body_to_end(&self) -> Range<'a> {
        self.end.with_begin(self.body.end_pos())
    }

    fn arguments_text(&self, cx: &Cx<'a>) -> String {
        let Some(arguments) = self.unparenthesized_arguments() else {
            return self.arguments.map_or("", Node::source).to_owned();
        };
        let cop = "Layout/SpaceInsideParens";
        let has_space =
            cx.all.cop_enabled(cop) && cx.all.for_cop(cop).str("EnforcedStyle") != Some("no_space");
        let padding = if has_space { " " } else { "" };
        format!("({padding}{}{padding})", arguments.source())
    }

    fn replacement(&self, cx: &Cx<'a>) -> String {
        format!(
            "def {}{}{} = {}",
            receiver_text(self.node),
            self.node.method_name(),
            self.arguments_text(cx),
            self.body.source()
        )
        .strip_ws()
        .to_owned()
    }

    fn has_discarded_comment(&self, cx: &Cx<'a>) -> bool {
        let discarded = [self.signature_to_body(), self.body_to_end()];
        cx.comments_in_lines(self.node.first_line(), self.node.last_line())
            .iter()
            .any(|comment| discarded.iter().any(|range| range.contains(comment.range)))
    }

    fn is_too_long(&self, cx: &Cx<'a>) -> bool {
        let Some(max) = cx.max_line_length() else {
            return false;
        };
        let src = self.end.src;
        let before = src.slice(
            src.line_start(self.node.first_line()),
            self.node.begin_pos(),
        );
        let after = src.slice(self.end.end_pos(), src.line_end(self.end.last_line()));
        let line = format!("{before}{}{after}", self.replacement(cx));
        line_length(cx, &line) > signed(max)
    }

    fn is_convertible(&self, cx: &Cx<'a>) -> bool {
        !self.has_discarded_comment(cx)
            && is_endless_method_body(cx, self.body, false)
            && !self.is_too_long(cx)
            && !ambiguous_operation(self.node).is_some_and(is_ambiguous_enclosing_operation)
    }

    fn correct(&self, fix: &mut Corrector<'a>) {
        let signature = self.signature_to_body();
        if let Some(arguments) = self.unparenthesized_arguments() {
            fix.replace(self.name.end().with_end(arguments.begin_pos()), "(");
            fix.replace(signature, ") = ");
        } else {
            fix.replace(signature, " = ");
        }
        fix.remove(self.body_to_end());
    }
}

fn has_heredoc(node: Node<'_>) -> bool {
    node.body()
        .is_some_and(|body| body.each_node().any(Node::is_heredoc))
}

fn is_corrected_to_multiline(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.is_endless()
        && !has_heredoc(node)
        && match cx.style() {
            "disallow" => true,
            "allow_single_line" | "require_single_line" => node.is_multiline(),
            _ => false,
        }
}

fn is_nested(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.ancestors()
        .any(|n| n.is_any_def() && is_corrected_to_multiline(cx, n))
}

fn reject_endless<'a>(cx: &Cx<'a>, node: Node<'a>, message: &str) {
    cx.add(node, message, |fix| {
        if !is_nested(cx, node) {
            correct_to_multiline(cx, fix, node);
        }
    });
}

fn require_endless<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(definition) = Definition::new(node).filter(|d| d.is_convertible(cx)) else {
        return;
    };
    if cx.is_style("require_always") {
        cx.add(node, "Use endless method definitions.", |fix| {
            definition.correct(fix);
        });
    } else if !definition.replacement(cx).contains('\n') {
        cx.add(
            node,
            "Use endless method definitions for single line methods.",
            |fix| {
                if !is_nested(cx, node) {
                    definition.correct(fix);
                }
            },
        );
    }
}

impl<'a> Cop<'a> for EndlessMethod {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_assignment_method() || has_heredoc(node) {
            return;
        }
        match (cx.style(), node.is_endless()) {
            ("allow_single_line" | "require_single_line", true) if node.is_multiline() => {
                reject_endless(cx, node, MULTI_LINE);
            }
            ("disallow", true) => reject_endless(cx, node, "Avoid endless method definitions."),
            ("require_single_line" | "require_always", false) => require_endless(cx, node),
            _ => {}
        }
    }
}
