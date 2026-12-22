use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::OrAsgn, Kind::Defined],
    autocorrect: true,
    make: |cx| {
        Box::new(MemoizedInstanceVariableName {
            style: cx
                .config
                .str("EnforcedStyleForLeadingUnderscores")
                .unwrap_or_default(),
        })
    },
    ..CopDef::new("Naming/MemoizedInstanceVariableName")
};

const INITIALIZE_METHODS: &[&str] = &[
    "initialize",
    "initialize_clone",
    "initialize_copy",
    "initialize_dup",
];

crate::regexes! {
    NAMEABLE = r"\A[a-zA-Z_]\w*\z";
}

struct MemoizedInstanceVariableName<'a> {
    style: &'a str,
}

struct Definition<'a> {
    name: &'a str,
    base: String,
    body: Option<Node<'a>>,
}

fn defined_name(node: Node<'_>) -> Option<Child<'_>> {
    if node.is_any_def() {
        return Some(Child::Sym(node.method_name()));
    }
    let send = node.send_node().filter(|send| {
        send.is(Kind::Send)
            && send.is_method_in(&["define_method", "define_singleton_method"])
            && send.child_count() == 3
    })?;
    let name = send
        .node(2)
        .filter(|name| name.is_any(&[Kind::Sym, Kind::Str]))?;
    Some(name.child(0))
}

fn find_definition(node: Node<'_>) -> Option<Definition<'_>> {
    let (definition, name) = node
        .ancestors()
        .filter(|ancestor| ancestor.is_any_def() || ancestor.is(Kind::Block))
        .find_map(|ancestor| Some((ancestor, defined_name(ancestor)?)))?;
    if name
        .sym()
        .is_some_and(|name| INITIALIZE_METHODS.contains(&name))
    {
        return None;
    }
    let name = name.sym().or_else(|| name.str())?;
    let base = name.replace(['!', '?', '='], "");
    NAMEABLE.is_match(&base).then_some(Definition {
        name,
        base,
        body: definition.body(),
    })
}

fn is_result_of(node: Node<'_>, body: Node<'_>) -> bool {
    body == node || body.last_child().node().is_some_and(|last| last == node)
}

fn defined_memoization<'a>(body: Node<'a>, name: &str) -> Option<[Range<'a>; 3]> {
    if !body.is(Kind::Begin) || body.child_count() < 2 {
        return None;
    }
    let variable = |node: Node<'a>, kind: Kind| {
        let inner = node.node(0).filter(|_| node.child_count() == 1)?;
        (node.is(kind) && inner.is(Kind::Ivar) && inner.sym(0) == Some(name)).then(|| inner.range())
    };
    let guard = body.node(0).filter(|guard| guard.is(Kind::If))?;
    if !guard.child(2).is_none() {
        return None;
    }
    let assignment = body.last_child().node().filter(|last| {
        last.is(Kind::Ivasgn) && last.child_count() == 2 && last.sym(0) == Some(name)
    })?;
    Some([
        variable(guard.node(0)?, Kind::Defined)?,
        variable(guard.node(1)?, Kind::Return)?,
        assignment.loc_name()?,
    ])
}

impl MemoizedInstanceVariableName<'_> {
    fn is_matching(&self, definition: &Definition<'_>, variable: &str) -> bool {
        let variable = variable.replacen('@', "", 1);
        let base = definition.base.as_str();
        let is_plain = variable == base;
        let is_prefixed = variable.strip_prefix('_') == Some(base);
        let is_stripped = base.strip_prefix('_') == Some(variable.as_str());
        match self.style {
            "required" => is_prefixed || (is_plain && base.starts_with('_')),
            "disallowed" => is_plain || is_stripped,
            _ => is_plain || is_prefixed || is_stripped,
        }
    }

    fn check<'a>(
        &self,
        cx: &Cx<'a>,
        definition: &Definition<'a>,
        variable: &str,
        ranges: impl IntoIterator<Item = Range<'a>>,
    ) {
        if self.is_matching(definition, variable) {
            return;
        }
        let is_required = self.style == "required";
        let prefix = if is_required { "_" } else { "" };
        let suggestion = format!("@{prefix}{}", definition.base);
        let message = if is_required && !variable.replacen('@', "", 1).starts_with('_') {
            format!(
                "Memoized variable `{variable}` does not start with `_`. \
                 Use `{suggestion}` instead."
            )
        } else {
            format!(
                "Memoized variable `{variable}` does not match method name `{}`. \
                 Use `{suggestion}` instead.",
                definition.name
            )
        };
        for range in ranges {
            cx.add(range, message.clone(), |fix| {
                fix.replace(range, &suggestion)
            });
        }
    }
}

impl<'a> Cop<'a> for MemoizedInstanceVariableName<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let kind = if node.is(Kind::OrAsgn) {
            Kind::Ivasgn
        } else {
            Kind::Ivar
        };
        let Some(variable) = node.node(0).filter(|variable| variable.is(kind)) else {
            return;
        };
        let Some(name) = variable.sym(0) else {
            return;
        };
        let Some(definition) = find_definition(node) else {
            return;
        };
        let Some(body) = definition.body else {
            return;
        };
        if node.is(Kind::Defined) {
            let ranges = defined_memoization(body, name);
            self.check(cx, &definition, name, ranges.into_iter().flatten());
        } else if is_result_of(node, body) {
            self.check(cx, &definition, name, [variable.range()]);
        }
    }
}
