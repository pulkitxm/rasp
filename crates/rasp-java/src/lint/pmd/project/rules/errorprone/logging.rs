use super::shared::receiver;
use crate::ast::{Data, Flags, Id};
use crate::lint::pmd::dataflow::Dataflow;
use crate::lint::pmd::expressions::accessed;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{Constant, Ty};
use crate::lint::pmd::{File, Violation};
use std::cell::OnceCell;

const FORMAT: Kind = ("InvalidLogMessageFormat", 5);
const THROWABLE: &str = "java.lang.Throwable";
const STRUCTURED: [&str; 13] = [
    "a", "array", "defer", "e", "entries", "f", "fields", "keyValue", "kv", "r", "raw", "v",
    "value",
];

#[expect(
    clippy::similar_names,
    reason = "the names follow the terms of the grammar"
)]
pub(super) fn formats(file: &File<'_>, found: &mut Vec<Violation>) {
    let flow = OnceCell::new();
    for (id, _) in file.nodes() {
        let Some((Some(target), name, args)) = tree::called(file, id) else {
            continue;
        };
        let target = tree::strip(file, target);
        let is_logged = |owner: &str| file.types().is_a(target, owner);
        let is_logger = match name {
            "trace" | "debug" | "info" | "warn" | "error" => {
                is_logged("org.slf4j.Logger") || is_logged("org.apache.logging.log4j.Logger")
            }
            "fatal" | "all" => is_logged("org.apache.logging.log4j.Logger"),
            _ => false,
        };
        if !is_logger {
            continue;
        }
        let args: Vec<Id> = args.iter().map(|arg| tree::strip(file, *arg)).collect();
        if let Some((provided, expected)) = counts(file, &args, &flow)
            && provided != expected
        {
            let problem = if provided < expected {
                "Missing arguments"
            } else {
                "Too many arguments"
            };
            let noun = if expected > 1 {
                "arguments"
            } else {
                "argument"
            };
            let message = format!("{problem}, expected {expected} {noun} but found {provided}");
            report(file, found, FORMAT, tree::location(file, id), message);
        }
    }
}

fn counts(file: &File<'_>, args: &[Id], flow: &OnceCell<Dataflow>) -> Option<(usize, usize)> {
    let types = file.types();
    let at = args
        .iter()
        .position(|arg| types.is_exactly(types.type_of(*arg), "java.lang.String"))?;
    let expected = expected(file, *args.get(at)?, flow)?;
    let given = args.get(at + 1..)?;
    let mut provided = given.len();
    let last = *args.last()?;
    if let Data::NewArray {
        initializers: Some(values),
        ..
    } = file.data(last)
        && provided == 1
    {
        provided = values.len();
    } else if provided > expected && is_throwable(file, last) {
        provided -= 1;
    }
    if provided > expected {
        let most = provided - expected;
        let structured = args.iter().rev().take(most);
        provided -= structured
            .take_while(|arg| is_structured(file, **arg))
            .count();
    }
    Some((provided, expected))
}

fn text(file: &File<'_>, expression: Id) -> Option<usize> {
    let folded = file.types().constant(expression)?;
    match folded.value {
        Constant::Text(text) if folded.is_constant => Some(placeholders(&text)),
        _ => None,
    }
}

fn expected(file: &File<'_>, message: Id, flow: &OnceCell<Dataflow>) -> Option<usize> {
    if let Some(count) = text(file, message) {
        return Some(count);
    }
    _ = accessed(file, message)?;
    let variable = file.types().declaration(message)?;
    let is_final_field = tree::role(file, variable) == Role::Field
        && tree::effective(file, variable).contains(Flags::FINAL);
    let values = if is_final_field {
        written_values(file, variable)
    } else {
        let reaching = flow.get_or_init(|| Dataflow::new(file)).reaching(message)?;
        if reaching.is_partial {
            return None;
        }
        reaching.values
    };
    match values.as_slice() {
        [value] if file.data(*value).is_expression() => text(file, *value),
        _ => None,
    }
}

fn written_values(file: &File<'_>, field: Id) -> Vec<Id> {
    let usages = file.types().usages(field);
    let written = usages
        .iter()
        .filter(|usage| tree::is_written(file, **usage));
    let mut values: Vec<Id> = written
        .filter_map(|usage| {
            let above = tree::parent(file, *usage)?;
            Some(match file.data(above) {
                Data::Assignment { value, .. } | Data::CompoundAssignment { value, .. } => {
                    tree::strip(file, *value)
                }
                _ => above,
            })
        })
        .collect();
    let init = tree::variable(file, field).and_then(|variable| variable.init);
    values.extend(init.map(|init| tree::strip(file, init)));
    values
}

fn is_throwable(file: &File<'_>, last: Id) -> bool {
    let types = file.types();
    if types.is_a(last, THROWABLE) {
        return true;
    }
    let is_caught = accessed(file, last).is_some()
        && types
            .declaration(last)
            .is_some_and(|declaration| tree::role(file, declaration) == Role::CatchParameter);
    is_caught || types.is_a(last, "java.util.function.Supplier") && supplies(file, last)
}

fn supplies(file: &File<'_>, supplier: Id) -> bool {
    let types = file.types();
    let Data::Lambda { body, .. } = file.data(supplier) else {
        return matches!(file.data(supplier), Data::MemberReference { .. })
            && has_throwable_argument(file, types.function(supplier).ret);
    };
    if !file.data(*body).is_expression() {
        return tree::descendants(file, *body, false)
            .into_iter()
            .filter_map(|id| match file.data(id) {
                Data::Return { expr } => Some(*expr),
                _ => None,
            })
            .all(|expr| expr.is_some_and(|expr| types.is_a(tree::strip(file, expr), THROWABLE)));
    }
    let body = tree::strip(file, *body);
    if tree::called(file, body).is_some() {
        has_throwable_argument(file, types.type_of(body))
    } else {
        types.is_a(body, THROWABLE)
    }
}

fn has_throwable_argument(file: &File<'_>, ty: Ty) -> bool {
    let types = file.types();
    types.class_of(ty).is_some()
        && matches!(*types.arguments(ty), [only] if types.is_subtype_of(only, THROWABLE))
}

fn is_structured(file: &File<'_>, argument: Id) -> bool {
    let owner = "net.logstash.logback.argument.StructuredArguments";
    tree::called(file, argument).is_some_and(|(_, name, _)| {
        STRUCTURED.contains(&name)
            || receiver(file, argument).is_some_and(|target| file.types().is_a(target, owner))
    })
}

fn placeholders(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let end = match byte {
            b'{' if bytes.get(at + 1) == Some(&b'}') => at + 2,
            b'%' => specifier(bytes, at + 1).unwrap_or(at),
            _ => at,
        };
        if end > at {
            count += usize::from(bytes.get(at..end) != Some(b"%n"));
        }
        at = end.max(at + 1);
    }
    count
}

fn specifier(bytes: &[u8], at: usize) -> Option<usize> {
    let is_indexed =
        bytes.get(at).is_some_and(u8::is_ascii_digit) && bytes.get(at + 1) == Some(&b'$');
    let indexed = is_indexed.then(|| conversion(bytes, at + 2)).flatten();
    indexed.or_else(|| conversion(bytes, at))
}

fn conversion(bytes: &[u8], at: usize) -> Option<usize> {
    let run = |from: usize, is: fn(u8) -> bool| {
        let rest = bytes.get(from..).unwrap_or_default();
        from + rest.iter().take_while(|byte| is(**byte)).count()
    };
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let word = run(at, is_word);
    if bytes.get(word) == Some(&b'.') {
        let digits = run(word + 1, |byte| byte.is_ascii_digit());
        let has_digits = digits > word + 1;
        if has_digits && bytes.get(digits).copied().is_some_and(is_word) {
            return Some(digits + 1);
        }
        if digits > word + 2 {
            return Some(digits);
        }
    }
    (word > at).then_some(word)
}
