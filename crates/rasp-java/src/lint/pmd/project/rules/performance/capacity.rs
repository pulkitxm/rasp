use std::collections::BTreeMap;

use super::support::{call_on, is_concatenation, is_string, literal_kind, method_name};
use crate::ast::{Data, Id, LiteralKind};
use crate::lint::pmd::expressions::{constructor_call, variable_access};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::{Constant, Ty};
use crate::lint::pmd::{File, Violation, tree};

const RULE: Kind = ("InsufficientStringBufferDeclaration", 3);
const DEFAULT: i64 = 16;
const UNKNOWN: i64 = -1;

struct Broken;

#[derive(Debug)]
struct State {
    origin: Option<Id>,
    capacity: i64,
    length: i64,
    branches: BTreeMap<Id, BTreeMap<Id, i64>>,
}

impl State {
    const fn new(origin: Option<Id>, capacity: i64, length: i64) -> Self {
        Self {
            origin,
            capacity,
            length,
            branches: BTreeMap::new(),
        }
    }

    fn check(&mut self, file: &File<'_>, variable: Id, found: &mut Vec<Violation>) {
        for blocks in std::mem::take(&mut self.branches).into_values() {
            self.length += blocks.into_values().max().unwrap_or(0).max(0);
        }
        let Some(origin) = self.origin else {
            return;
        };
        if self.capacity >= 0 && self.length > self.capacity {
            let types = file.types();
            let symbol = types.symbol(types.type_of(variable));
            let message = format!(
                "{} has been initialized with size {}, but has at least {} characters appended.",
                symbol.map(|symbol| symbol.name).unwrap_or_default(),
                self.capacity,
                self.length
            );
            let span = tree::location(file, origin);
            report(file, found, RULE, span, message);
        }
    }

    fn call(&mut self, file: &File<'_>, call: Id) -> Result<(), Broken> {
        let Some((_, name, args)) = tree::called(file, call) else {
            return Ok(());
        };
        match name {
            "append" => self.append(file, call, args),
            "setLength" => {
                let length = size(file, args.first().copied())?;
                if self.capacity != UNKNOWN && length > self.capacity {
                    self.capacity = length;
                    self.origin = Some(call);
                }
                self.length = length;
            }
            "ensureCapacity" => {
                let capacity = size(file, args.first().copied())?;
                if capacity > self.capacity {
                    self.capacity = capacity;
                    self.origin = Some(call);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn append(&mut self, file: &File<'_>, call: Id, args: &[Id]) {
        let mut values = Vec::new();
        for arg in args {
            collect(file, tree::strip(file, *arg), &mut values);
        }
        let length: i64 = values.into_iter().map(|id| expected_length(file, id)).sum();
        match branch(file, call) {
            Branch::None => self.length += length,
            Branch::Other => {}
            Branch::In(block) => {
                if let Some(top) = outermost_choice(file, block) {
                    let blocks = self.branches.entry(top).or_default();
                    *blocks.entry(block).or_default() += length;
                }
            }
        }
    }
}

enum Branch {
    None,
    Other,
    In(Id),
}

fn branch(file: &File<'_>, call: Id) -> Branch {
    let mut case = None;
    let mut child = call;
    let mut is_hidden = false;
    for above in file.ancestors(call) {
        match file.data(above) {
            Data::If {
                then, otherwise, ..
            } => {
                return if *then == child && !is_hidden && child != call {
                    Branch::In(*then)
                } else {
                    otherwise.map_or(Branch::Other, Branch::In)
                };
            }
            Data::Case { .. } => case = case.or(Some(above)),
            _ => {}
        }
        is_hidden |= tree::is_boundary(file, above);
        child = above;
    }
    case.map_or(Branch::None, Branch::In)
}

fn outermost_choice(file: &File<'_>, block: Id) -> Option<Id> {
    let last = |is: fn(&Data<'_>) -> bool| {
        file.ancestors(block)
            .filter(|above| is(file.data(*above)))
            .last()
    };
    last(|data| matches!(data, Data::If { .. }))
        .or_else(|| last(|data| matches!(data, Data::Switch { .. })))
}

fn is_countable(file: &File<'_>, id: Id) -> bool {
    literal_kind(file, id).is_some() || variable_access(file, id).is_some()
}

fn collect(file: &File<'_>, arg: Id, values: &mut Vec<Id>) {
    match file.data(arg) {
        _ if is_countable(file, arg) => values.push(arg),
        Data::Binary { .. } if is_concatenation(file, arg) => {
            let inside = tree::descendants(file, arg, false).into_iter();
            values.extend(inside.filter(|id| {
                let is_operand = matches!(
                    tree::parent_data(file, *id),
                    Some(Data::Binary { .. } | Data::InstanceOf { .. })
                );
                is_operand && is_countable(file, *id)
            }));
        }
        Data::TypeCast { expr, .. } => {
            let expr = tree::strip(file, *expr);
            values.extend(is_countable(file, expr).then_some(expr));
        }
        Data::Conditional {
            then, otherwise, ..
        } => {
            let ends = [*then, *otherwise].map(|end| tree::strip(file, end));
            values.extend(ends.into_iter().filter(|end| is_countable(file, *end)));
        }
        _ => {}
    }
}

fn expected_length(file: &File<'_>, id: Id) -> i64 {
    if tree::is_literal(file, id, LiteralKind::Null) {
        return 4;
    }
    match tree::parent_data(file, id) {
        Some(Data::TypeCast { ty, .. }) if file.types().type_of(*ty) == Ty::CHAR => 1,
        Some(Data::Conditional {
            then, otherwise, ..
        }) => {
            let then = tree::strip(file, *then);
            let other = if then == id { *otherwise } else { then };
            let length = printed_length(file, id);
            if length > printed_length(file, other) {
                length
            } else {
                0
            }
        }
        _ => printed_length(file, id),
    }
}

fn printed_length(file: &File<'_>, id: Id) -> i64 {
    file.types().constant(id).map_or(0, |folded| {
        let units = folded.value.text().encode_utf16().count();
        i64::try_from(units).unwrap_or(i64::MAX)
    })
}

fn size(file: &File<'_>, arg: Option<Id>) -> Result<i64, Broken> {
    let arg = arg.ok_or(Broken)?;
    match file.types().constant(arg) {
        Some(folded) if folded.is_constant => match folded.value {
            Constant::Char(value) => Ok(i64::from(value)),
            Constant::Int(value) => Ok(i64::from(value)),
            _ => Err(Broken),
        },
        _ => Ok(UNKNOWN),
    }
}

pub fn insufficient(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, variable) in tree::variables(file) {
        let is_builder = !variable.enum_constant
            && (types.is_a(id, "java.lang.StringBuilder")
                || types.is_a(id, "java.lang.StringBuffer"));
        if is_builder {
            _ = check(file, id, variable.init, found);
        }
    }
}

fn check(
    file: &File<'_>,
    variable: Id,
    init: Option<Id>,
    found: &mut Vec<Violation>,
) -> Result<(), Broken> {
    let mut state = created(file, init)?;
    for usage in file.types().usages(variable).iter() {
        if let Some(call) = call_on(file, *usage) {
            let mut next = Some(call);
            while let Some(call) = next {
                state.call(file, call)?;
                next = call_on(file, call);
            }
            continue;
        }
        let Some(Data::Assignment { value, .. } | Data::CompoundAssignment { value, .. }) =
            tree::parent_data(file, *usage)
        else {
            continue;
        };
        let next = created(file, Some(*value))?;
        if next.origin.is_some() {
            state.check(file, variable, found);
            state = next;
        } else {
            state.length += next.length;
        }
    }
    state.check(file, variable, found);
    Ok(())
}

fn created(file: &File<'_>, value: Option<Id>) -> Result<State, Broken> {
    let mut state = State::new(None, UNKNOWN, 0);
    let Some(mut at) = value.map(|value| tree::strip(file, value)) else {
        return Ok(state);
    };
    while method_name(file, at).is_some() {
        state.call(file, at)?;
        let Some((Some(target), ..)) = tree::called(file, at) else {
            return Ok(state);
        };
        at = tree::strip(file, target);
    }
    let Some((_, args)) = constructor_call(file, at) else {
        return Ok(state);
    };
    let [arg] = args else {
        return Ok(State::new(Some(at), DEFAULT, state.length));
    };
    if !is_string(file, tree::strip(file, *arg)) {
        return Ok(State::new(Some(at), size(file, Some(*arg))?, state.length));
    }
    let text = file.types().constant(*arg).filter(|text| text.is_constant);
    Ok(match text {
        Some(_) => {
            let length = printed_length(file, *arg);
            State::new(Some(at), DEFAULT + length, length + state.length)
        }
        None => state,
    })
}
