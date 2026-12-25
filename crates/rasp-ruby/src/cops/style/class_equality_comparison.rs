use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==", "equal?", "eql?"],
    autocorrect: true,
    make: |cx| Box::new(ClassEqualityComparison(AllowedPatterns::new(cx))),
    ..CopDef::new("Style/ClassEqualityComparison")
};

const CLASS_NAME_METHODS: &[&str] = &["name", "to_s", "inspect"];

struct ClassEqualityComparison(AllowedPatterns);

fn is_class_call(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.child_count() == 2 && node.is_method("class")
}

fn class_call(receiver: Node<'_>) -> Option<Node<'_>> {
    if is_class_call(receiver) {
        return Some(receiver);
    }
    let is_name_call = receiver.is(Kind::Send)
        && receiver.child_count() == 2
        && receiver.is_method_in(CLASS_NAME_METHODS);
    receiver
        .receiver()
        .filter(|inner| is_name_call && is_class_call(*inner))
}

fn class_name(class: Node<'_>, is_compared_by_name: bool) -> Option<String> {
    if !is_compared_by_name {
        return (!class.is(Kind::Str)).then(|| class.source().to_owned());
    }
    if let Some(receiver) = class.receiver()
        && class.is_method_in(CLASS_NAME_METHODS)
    {
        return Some(receiver.source().to_owned());
    }
    if class.is(Kind::Str) {
        let name = class.source().replace(['"', '\''], "");
        let needs_cbase =
            !name.starts_with("::") && class.ancestor_of(&[Kind::Class, Kind::Module]).is_some();
        return Some(if needs_cbase {
            format!("::{name}")
        } else {
            name
        });
    }
    (!class.kind().is_variable() && !class.is_call()).then(|| class.source().to_owned())
}

impl<'a> Cop<'a> for ClassEqualityComparison {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if let Some(def) = node.ancestor_of(&[Kind::Def, Kind::Defs])
            && (is_allowed_method(cx.config, def.method_name())
                || self.0.matches(cx, def.method_name()))
        {
            return;
        }
        let (Some(receiver), &[class]) = (node.receiver(), node.arguments().as_slice()) else {
            return;
        };
        let Some(class_call) = class_call(receiver).filter(|_| !class.is(Kind::Dstr)) else {
            return;
        };
        let Some(selector) = class_call.loc_selector() else {
            return;
        };
        let range = cx.range(selector.begin_pos(), node.end_pos());
        let name = class_name(class, !class_call.same(receiver));
        let argument = name
            .as_ref()
            .map_or_else(String::new, |name| format!("({name})"));
        let message = format!("Use `instance_of?{argument}` instead of comparing classes.");
        cx.add(range, message, |fix| {
            if name.is_some() {
                fix.replace(range, format!("instance_of?{argument}"));
            }
        });
    }
}
