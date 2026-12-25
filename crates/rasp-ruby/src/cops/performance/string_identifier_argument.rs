use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |_| Box::new(StringIdentifierArgument),
    ..CopDef::new("Performance/StringIdentifierArgument")
};

struct StringIdentifierArgument;

const COMMANDS: &[&str] = &[
    "attr_accessor",
    "attr_reader",
    "attr_writer",
    "private",
    "private_constant",
    "protected",
    "public",
    "public_constant",
    "module_function",
];
const RECEIVERLESS: &[&str] = &["alias_method", "autoload", "autoload?"];
const METHODS: &[&str] = &[
    "class_variable_defined?",
    "const_set",
    "define_method",
    "instance_method",
    "method_defined?",
    "private_class_method?",
    "private_method_defined?",
    "protected_method_defined?",
    "public_class_method",
    "public_instance_method",
    "public_method_defined?",
    "remove_class_variable",
    "remove_method",
    "undef_method",
    "class_variable_get",
    "class_variable_set",
    "deprecate_constant",
    "remove_const",
    "ruby2_keywords",
    "define_singleton_method",
    "instance_variable_defined?",
    "instance_variable_get",
    "instance_variable_set",
    "method",
    "public_method",
    "public_send",
    "remove_instance_variable",
    "respond_to?",
    "send",
    "singleton_method",
    "__send__",
];

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let is_command = node.is_method_in(COMMANDS);
    if !(node.is_method_in(METHODS)
        || (node.receiver().is_none() && (is_command || node.is_method_in(RECEIVERLESS))))
    {
        return None;
    }
    let count = if is_command {
        usize::MAX
    } else if node.is_method("alias_method") {
        2
    } else {
        1
    };
    let arguments = node.arguments().into_iter().take(count);
    for argument in arguments.filter(|argument| argument.is(Kind::Str)) {
        let Some(name) = argument.str_value() else {
            continue;
        };
        if name.contains(' ') || name.contains("::") {
            continue;
        }
        let is_other_object = node
            .receiver()
            .is_some_and(|receiver| !receiver.is(Kind::Self_));
        let may_send_text = node.is_method_in(&["method", "send"])
            && (is_other_object || node.arguments().len() > 1);
        let symbol = Value::Sym(name.to_owned()).inspect();
        cx.add(
            argument,
            format!("Use `{symbol}` instead of `{}`.", argument.source()),
            |fix| {
                if !cx.keeps_code() || !may_send_text {
                    fix.replace(argument, &symbol);
                }
            },
        );
    }
    Some(())
}

impl<'a> Cop<'a> for StringIdentifierArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
