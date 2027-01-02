use rustc_hash::FxHashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::method_complexity::{
    RepeatedCsend, is_counted, is_non_iterating_block, method_to_check,
};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Def,
        Kind::Block,
    ],
    make: |cx| Box::new(AbcSize(AllowedPatterns::new(cx))),
    ..CopDef::new("Metrics/AbcSize")
};

struct AbcSize(AllowedPatterns);

#[derive(PartialEq, Eq, Hash)]
enum Key<'a> {
    Own,
    Variable(Kind, &'a str),
    Const(Node<'a>),
    Method(&'a str),
}

struct Attributes<'a>(Vec<FxHashMap<Key<'a>, usize>>);

fn is_attribute_call(node: Node<'_>) -> bool {
    node.is_call() && node.child_count() == 2
}

fn root_key(node: Option<Node<'_>>) -> Option<Key<'_>> {
    let Some(node) = node else {
        return Some(Key::Own);
    };
    match node.kind() {
        Kind::Self_ => Some(Key::Own),
        Kind::Const => Some(Key::Const(node)),
        kind if kind.is_variable() => Some(Key::Variable(kind, node.sym(0)?)),
        _ => None,
    }
}

impl<'a> Attributes<'a> {
    fn new() -> Self {
        Self(vec![
            FxHashMap::from_iter([(Key::Own, 1)]),
            FxHashMap::default(),
        ])
    }

    fn step(&self, node: Option<Node<'a>>) -> Option<(usize, Key<'a>)> {
        match node.filter(|node| is_attribute_call(*node)) {
            Some(call) => Some((self.find(call.receiver())?, Key::Method(call.method_name()))),
            None => Some((0, root_key(node)?)),
        }
    }

    fn find(&self, node: Option<Node<'a>>) -> Option<usize> {
        let (calls, key) = self.step(node)?;
        self.0[calls].get(&key).copied()
    }

    fn record(&mut self, node: Option<Node<'a>>) -> Option<(usize, bool)> {
        let (calls, key) = match node.filter(|node| is_attribute_call(*node)) {
            Some(call) => (
                self.record(call.receiver())?.0,
                Key::Method(call.method_name()),
            ),
            None => (0, root_key(node)?),
        };
        if let Some(&known) = self.0[calls].get(&key) {
            return Some((known, true));
        }
        self.0.push(FxHashMap::default());
        let created = self.0.len() - 1;
        self.0[calls].insert(key, created);
        Some((created, false))
    }

    fn clear(&mut self, key: &Key<'a>) {
        if let Some(&calls) = self.0[0].get(key) {
            self.0[calls].clear();
        }
    }

    fn delete(&mut self, receiver: Option<Node<'a>>, method: &'a str) {
        if let Some(calls) = self.find(receiver) {
            self.0[calls].remove(&Key::Method(method));
        }
    }

    fn update(&mut self, node: Node<'a>) {
        let getter = match node.kind() {
            Kind::Lvasgn => Kind::Lvar,
            Kind::Ivasgn => Kind::Ivar,
            Kind::Cvasgn => Kind::Cvar,
            Kind::Gvasgn => Kind::Gvar,
            kind if kind.is_shorthand_asgn() => {
                if let Some(target) = node.node(0)
                    && let Some(method) = target.sym(1)
                {
                    self.delete(target.node(0), method);
                }
                return;
            }
            _ => {
                if node.is_dispatch() && node.is_setter_method() {
                    let method = node.method_name();
                    self.delete(node.receiver(), method.strip_suffix('=').unwrap_or(method));
                }
                return;
            }
        };
        if let Some(name) = node.sym(0) {
            self.clear(&Key::Variable(getter, name));
        }
    }
}

struct Calculator<'a> {
    attributes: Option<Attributes<'a>>,
    repeated: RepeatedCsend<'a>,
    assignments: u32,
    branches: u32,
    conditions: u32,
}

fn is_capturing(node: Node<'_>) -> bool {
    node.sym(0).is_some_and(|name| !name.starts_with('_'))
}

impl<'a> Calculator<'a> {
    fn visit(&mut self, node: Node<'a>) {
        for child in node.child_nodes() {
            self.visit(child);
        }
        if let Some(attributes) = &mut self.attributes {
            attributes.update(node);
        }
        self.assignments += self.assignment_count(node);
        if node.is_any(&[Kind::Send, Kind::Csend, Kind::Yield]) {
            self.count_branch(node);
        } else if is_counted(node) && !is_non_iterating_block(node) {
            self.conditions += 1;
        }
        if node.is(Kind::If) && node.loc_else().is_some_and(|e| e.is("else")) {
            self.conditions += 1;
        }
    }

    fn assignment_count(&mut self, node: Node<'a>) -> u32 {
        let miscounted = |nodes: Vec<Node<'a>>| {
            let calls = nodes
                .iter()
                .filter(|child| child.is_dispatch() && !child.is_setter_method());
            u32::try_from(calls.count()).unwrap_or(u32::MAX)
        };
        match node.kind() {
            Kind::Masgn => miscounted(node.masgn_assignments()),
            kind if kind.is_shorthand_asgn() => miscounted(node.child_nodes().collect()),
            Kind::Lvasgn => {
                self.repeated.reset_on_lvasgn(node);
                u32::from(is_capturing(node))
            }
            Kind::For => 1,
            kind if kind.is_equals_asgn() => 1,
            kind if kind.is_argument() => u32::from(is_capturing(node)),
            _ => u32::from(node.is_dispatch() && node.is_setter_method()),
        }
    }

    fn count_branch(&mut self, node: Node<'a>) {
        if let Some(attributes) = &mut self.attributes
            && is_attribute_call(node)
            && let Some((_, true)) = attributes.record(Some(node))
        {
            return;
        }
        if node.is_comparison_method() {
            self.conditions += 1;
            return;
        }
        self.branches += 1;
        if node.is(Kind::Csend) && !self.repeated.is_repeated(node) {
            self.conditions += 1;
        }
    }
}

fn round_to_four_digits(number: f64) -> (String, i32) {
    let scientific = format!("{number:e}");
    let exponent: i32 = scientific
        .split_once('e')
        .and_then(|(_, exponent)| exponent.parse().ok())
        .unwrap_or(0);
    let scale = 10f64.powi(exponent.abs());
    let mut rest = if exponent > 0 {
        number / scale
    } else {
        number * scale
    };
    let tolerance = 2f64.mul_add(rest, 7.0) * f64::EPSILON * 1000.0;
    let mut digits = 0;
    for position in 0..4 {
        if position > 0 {
            rest *= 10.0;
        }
        digits = digits * 10 + rest as u32;
        rest = rest.fract();
    }
    let is_half = (rest - 0.5).abs() <= tolerance;
    let is_odd = digits % 2 == 1;
    if (is_half && is_odd) || (!is_half && rest > 0.5) {
        digits += 1;
    }
    let exponent = exponent + i32::from(digits == 10_000);
    let text = digits.to_string();
    let has_more_than_half = || {
        format!("{number:.60e}")
            .split_once('e')
            .and_then(|(mantissa, _)| mantissa.get(5..))
            .is_some_and(|rest| rest.trim_end_matches('0') > "5")
    };
    if is_half && !is_odd && (number.fract() == 0.0 || has_more_than_half()) {
        (text, exponent)
    } else {
        (text.trim_end_matches('0').to_owned(), exponent)
    }
}

fn four_digits(number: f64) -> String {
    if number <= 0.0 {
        return "0".to_owned();
    }
    let (digits, exponent) = round_to_four_digits(number);
    let with_point = |digits: &str, point: usize| match digits.split_at_checked(point) {
        Some((whole, fraction)) if !fraction.is_empty() => format!("{whole}.{fraction}"),
        _ => format!("{digits:0<point$}"),
    };
    let size = exponent.unsigned_abs() as usize;
    match exponent {
        0..4 => with_point(&digits, size + 1),
        -4..0 => with_point(&format!("{}{digits}", "0".repeat(size)), 1),
        _ => format!("{}e{exponent:+03}", with_point(&digits, 1)),
    }
}

impl<'a> Cop<'a> for AbcSize {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some((name, body, max)) = method_to_check(node, cx, &self.0) else {
            return;
        };
        let mut calculator = Calculator {
            attributes: (!cx.config.truthy("CountRepeatedAttributes")).then(Attributes::new),
            repeated: RepeatedCsend::default(),
            assignments: 0,
            branches: 0,
            conditions: 0,
        };
        calculator.visit(body);
        let Calculator {
            assignments,
            branches,
            conditions,
            ..
        } = calculator;
        let sum: f64 = [assignments, branches, conditions]
            .map(|part| f64::from(part).powi(2))
            .iter()
            .sum();
        let size = (sum.sqrt() * 100.0).round() / 100.0;
        if size > max {
            cx.offense(
                node,
                format!(
                    "Assignment Branch Condition size for `{name}` is too high. \
                     [<{assignments}, {branches}, {conditions}> {}/{}]",
                    four_digits(size),
                    four_digits(max)
                ),
            );
        }
    }
}
