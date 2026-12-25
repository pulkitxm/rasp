use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;
use crate::ruby_regex::Regexp;
use crate::source::Range;

mod omit_parentheses;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Yield],
    autocorrect: true,
    incompatible: &[
        "Layout/HeredocArgumentClosingParenthesis",
        "Style/NestedParenthesizedCalls",
        "Style/ParenthesesAroundCondition",
        "Style/RedundantParentheses",
        "Style/RescueModifier",
        "Style/TernaryParentheses",
        "Style/TrailingCommaInArguments",
    ],
    make: |cx| {
        Box::new(MethodCallWithArgsParentheses {
            allowed_patterns: AllowedPatterns::new(cx),
            included_macros: cx.config.strings("IncludedMacros"),
            included_macro_patterns: cx
                .config
                .strings("IncludedMacroPatterns")
                .iter()
                .map(|pattern| Regexp::compile(pattern, ""))
                .collect(),
            pending: Vec::new(),
        })
    },
    ..CopDef::new("Style/MethodCallWithArgsParentheses")
};

struct MethodCallWithArgsParentheses<'a> {
    allowed_patterns: AllowedPatterns,
    included_macros: Vec<String>,
    included_macro_patterns: Result<Vec<Regexp>, String>,
    pending: Vec<Node<'a>>,
}

fn args_begin<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Range<'a>> {
    let size = if is_args_parenthesized(cx, node) {
        2
    } else {
        1
    };
    Some(node.selector()?.end().resize(size))
}

fn is_args_parenthesized<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let [group] = *node.arguments() else {
        return false;
    };
    group.is(Kind::Begin)
        && group.is_parenthesized_call()
        && group.child_count() == 1
        && group.node(0).is_some_and(|expression| {
            has_mergeable_parentheses(expression)
                && !has_semicolon_around(cx, group, expression.range())
        })
}

fn has_mergeable_parentheses(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::And | Kind::Or => !node.is_semantic_operator(),
        Kind::If | Kind::While | Kind::Until => !node.is_modifier_form(),
        Kind::Send => !node.is_keyword(),
        Kind::Rescue | Kind::Masgn | Kind::MatchPattern | Kind::MatchPatternP => false,
        _ => true,
    }
}

fn has_semicolon_around<'a>(cx: &Cx<'a>, group: Node<'a>, expression: Range<'a>) -> bool {
    cx.tokens_within(group)
        .iter()
        .any(|token| token.is_semicolon() && !expression.contains(token.range(cx.src)))
}

fn is_argument_of(node: Node<'_>, child: Node<'_>) -> bool {
    node.arguments().iter().any(|argument| argument.same(child))
}

fn is_command_argument(node: Node<'_>, child: Node<'_>) -> bool {
    (node.is_call() || node.is_any(&[Kind::Super, Kind::Yield]))
        && !node.is_operator_method()
        && !node.is_setter_method()
        && is_argument_of(node, child)
}

fn is_index_argument(node: Node<'_>, child: Node<'_>) -> bool {
    node.is_call()
        && is_argument_of(node, child)
        && (node.is_method("[]")
            || (node.is_method("[]=")
                && !node.last_argument().is_some_and(|value| value.same(child))))
}

fn is_command_arguments_boundary(node: Node<'_>, child: Node<'_>) -> bool {
    match node.kind() {
        Kind::Block
        | Kind::Numblock
        | Kind::Itblock
        | Kind::Def
        | Kind::Defs
        | Kind::Class
        | Kind::Module
        | Kind::Sclass
        | Kind::Kwbegin
        | Kind::Break
        | Kind::Next
        | Kind::Return => true,
        Kind::Begin | Kind::Array | Kind::Hash => node.loc_begin().is_some(),
        _ => is_index_argument(node, child),
    }
}

fn has_do_end_block_in_command_arguments(node: Node<'_>) -> bool {
    let Some(block) = node.block_node().filter(|block| block.is_keywords()) else {
        return false;
    };
    let mut child = block;
    for ancestor in block.ancestors() {
        if is_command_argument(ancestor, child) {
            return !ancestor.is_parenthesized();
        }
        if is_command_arguments_boundary(ancestor, child) {
            return false;
        }
        child = ancestor;
    }
    false
}

impl<'a> MethodCallWithArgsParentheses<'a> {
    fn is_ignored_macro(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        if !cx.config.truthy("IgnoreMacros") || !node.is_macro() {
            return false;
        }
        let name = node.method_name();
        if self
            .included_macros
            .iter()
            .any(|macro_name| macro_name == name)
        {
            return false;
        }
        match &self.included_macro_patterns {
            Ok(patterns) => !patterns.iter().any(|pattern| pattern.is_match(name)),
            Err(_) => {
                cx.abort();
                true
            }
        }
    }

    fn require_parentheses(&self, cx: &Cx<'a>, node: Node<'a>) {
        let name = node.method_name();
        if !node.has_arguments()
            || node.is_parenthesized()
            || is_allowed_method(cx.config, name)
            || self.allowed_patterns.matches(cx, name)
            || node.is_operator_method()
            || node.is_setter_method()
            || has_do_end_block_in_command_arguments(node)
            || self.is_ignored_macro(cx, node)
        {
            return;
        }
        let Some(begin) = args_begin(cx, node) else {
            return;
        };
        let message = "Use parentheses for method calls with arguments.";
        cx.add(node, message, |fix| {
            fix.replace(begin, "(");
            if !is_args_parenthesized(cx, node) {
                fix.insert_after(node.range().end(), ")");
            }
        });
    }
}

impl<'a> Cop<'a> for MethodCallWithArgsParentheses<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !cx.is_style("omit_parentheses") {
            self.require_parentheses(cx, node);
        } else if omit_parentheses::is_omittable(cx, node) {
            self.pending.push(node);
        }
    }

    fn on_investigation_end(&mut self, cx: &Cx<'a>) {
        omit_parentheses::check(cx, &self.pending);
    }
}
