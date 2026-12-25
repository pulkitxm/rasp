use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Side, with_surrounding_comma};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Yield],
    autocorrect: true,
    incompatible: &[
        "Style/LambdaCall",
        "Style/MethodCallWithArgsParentheses",
        "Style/NestedParenthesizedCalls",
        "Style/TrailingCommaInArguments",
    ],
    make: |_| Box::new(ExplicitBlockArgument::default()),
    ..CopDef::new("Style/ExplicitBlockArgument")
};

#[derive(Default)]
struct ExplicitBlockArgument {
    changed: Vec<u32>,
}

const MSG: &str = "Consider using explicit block argument in the surrounding method's signature \
                   over `yield`.";

fn is_yielding_arguments(block: Node<'_>, node: Node<'_>) -> bool {
    let (parameters, arguments) = (block.arguments(), node.arguments());
    parameters.len() == arguments.len()
        && parameters
            .iter()
            .zip(&arguments)
            .all(|(parameter, argument)| parameter.child(0) == argument.child(0))
}

fn is_block_name_taken(definition: Node<'_>, name: &str) -> bool {
    !definition.has_block_argument()
        && definition
            .descendants()
            .any(|n| (n.kind().is_argument() || n.is(Kind::Lvasgn)) && n.sym(0) == Some(name))
}

fn is_zsuper_forwardable(cx: &Cx<'_>, definition: Node<'_>) -> bool {
    !definition.arguments().iter().any(|arg| {
        arg.is(Kind::Mlhs)
            || (arg.is_any(&[Kind::Restarg, Kind::Kwrestarg])
                && arg.child(0).is_none()
                && cx.ruby < 32)
    })
}

const CHANGING_SELF: &[&str] = &[
    "class_eval",
    "class_exec",
    "define_method",
    "define_singleton_method",
    "instance_eval",
    "instance_exec",
    "module_eval",
    "module_exec",
    "new",
];

fn is_command_call(node: Node<'_>) -> bool {
    node.is_call() && node.is_command_call()
}

fn insert_argument<'a>(fix: &mut Corrector<'a>, last: Node<'a>, name: &str) -> Option<()> {
    if is_command_call(last) {
        let selector = last.loc_selector()?;
        let first = last.first_argument()?;
        fix.replace(selector.end().with_end(first.begin_pos()), "(");
        fix.insert_after(last.last_argument()?, ")");
    }
    let range = with_surrounding_comma(last, Side::Right);
    let comma = if range.source().ends_with(',') {
        ""
    } else {
        ","
    };
    if !last.is(Kind::Blockarg) {
        fix.insert_after(range, format!("{comma} &{name}"));
    }
    Some(())
}

fn zsuper_arguments(definition: Node<'_>) -> Vec<String> {
    definition
        .arguments()
        .iter()
        .filter_map(|arg| {
            let name = arg.sym(0).unwrap_or_default();
            match arg.kind() {
                Kind::Arg | Kind::Optarg => Some(name.to_owned()),
                Kind::Kwarg | Kind::Kwoptarg => Some(format!("{name}: {name}")),
                Kind::Restarg | Kind::Kwrestarg => Some(arg.source().to_owned()),
                _ => None,
            }
        })
        .collect()
}

fn correct_call<'a>(
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    definition: Node<'a>,
    name: &str,
) -> Option<()> {
    if let Some(last) = node.last_argument() {
        return insert_argument(fix, last, name);
    }
    if node.is(Kind::Send) && node.is_method("[]") && node.loc_dot().is_none() {
        fix.replace(node.loc_selector()?, format!("[&{name}]"));
        return Some(());
    }
    let mut arguments = if node.is(Kind::Zsuper) {
        zsuper_arguments(definition)
    } else {
        Vec::new()
    };
    arguments.push(format!("&{name}"));
    let arguments = format!("({})", arguments.join(", "));
    if node.is_parenthesized() {
        fix.replace(node.loc_begin()?.join(node.loc_end()?), arguments);
    } else {
        fix.insert_after(node, arguments);
    }
    Some(())
}

fn correct_definition<'a>(fix: &mut Corrector<'a>, node: Node<'a>, name: &str) -> Option<()> {
    if let Some(last) = node.last_argument() {
        return insert_argument(fix, last, name);
    }
    let args = node.args_node()?;
    if args.loc_begin().is_some() {
        fix.replace(args, format!("(&{name})"));
    } else {
        fix.insert_after(node.loc_name()?, format!("(&{name})"));
    }
    Some(())
}

impl ExplicitBlockArgument {
    fn correct<'a>(
        &mut self,
        fix: &mut Corrector<'a>,
        block: Node<'a>,
        definition: Node<'a>,
        name: &str,
    ) -> Option<()> {
        let send = block.send_node()?;
        fix.remove(send.range().end().with_end(block.loc_end()?.end_pos()));
        correct_call(fix, send, definition, name)?;
        if !self.changed.contains(&definition.id()) {
            self.changed.push(definition.id());
            correct_definition(fix, definition, name)?;
        }
        Some(())
    }
}

impl<'a> Cop<'a> for ExplicitBlockArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(block) = node.parent().filter(|parent| {
            parent.is(Kind::Block)
                && parent.body().is_some_and(|body| body.same(node))
                && is_yielding_arguments(*parent, node)
        }) else {
            return;
        };
        let Some(definition) = block.ancestors().find(|n| n.is_any_def()) else {
            return;
        };
        if definition.is_argument_forwarding() {
            return;
        }
        let name = if definition.has_block_argument() {
            definition
                .last_argument()
                .and_then(|arg| arg.sym(0))
                .unwrap_or_default()
        } else {
            "block"
        };
        cx.add(block, MSG, |fix| {
            let changes_self = block
                .send_node()
                .is_some_and(|send| send.is_method_in(CHANGING_SELF));
            if cx.keeps_code() && changes_self {
                return;
            }
            let is_zsuper = block.send_node().is_some_and(|send| send.is(Kind::Zsuper));
            if !is_block_name_taken(definition, name)
                && (!is_zsuper || is_zsuper_forwardable(cx, definition))
                && self.correct(fix, block, definition, name).is_none()
            {
                cx.abort();
            }
        });
    }
}
