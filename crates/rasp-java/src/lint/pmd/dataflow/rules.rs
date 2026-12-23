use super::super::report::{Kind, report};
use super::super::tree::{self, Role, Visibility};
use super::super::typing::{is_annotated, is_collection};
use super::super::{Rule, Violation, comments};
use super::{Certainty, Dataflow, File, is_field};
use crate::ast::{Data, Flags, Id, LiteralKind};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::errorprone::list;
use crate::lint::pmd::project::Check;

const FALL_THROUGH: Kind = ("ImplicitSwitchFallThrough", 3);
const NULL_COLLECTION: Kind = ("ReturnEmptyCollectionRatherThanNull", 1);
const SINGULAR: Kind = ("SingularField", 3);

const GENERATING: &[&str] = &[
    "lombok.Builder",
    "lombok.EqualsAndHashCode",
    "lombok.Getter",
    "lombok.Setter",
    "lombok.Data",
    "lombok.Value",
];
const IGNORED: &[&str] = &[
    "lombok.Setter",
    "lombok.Getter",
    "java.lang.Deprecated",
    "lombok.experimental.Delegate",
    "javafx.fxml.FXML",
];

pub(crate) const RULES: &[Rule] = &[reports];

fn reports(file: &File<'_>, found: &mut Vec<Violation>) {
    let flow = Dataflow::new(file);
    fall_through(file, &flow, found);
    null_collection(file, &flow, found);
    singular_field(file, &flow, IGNORED, found);
}

fn fall_through(file: &File<'_>, flow: &Dataflow, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let (Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. }) = &node.data else {
            continue;
        };
        for pair in cases.windows(2) {
            let [case, next] = *pair else {
                continue;
            };
            let Data::Case {
                rule: false,
                statements,
                ..
            } = file.data(case)
            else {
                break;
            };
            let start = file.ast[next].start;
            let is_reported = flow.falls_through(case) != Certainty::No
                && !statements.is_empty()
                && !comments::before(file, start)
                    .iter()
                    .any(|comment| is_announced(file.text(comment.start, comment.end)));
            if is_reported {
                let end = label_end(file, next);
                let message =
                    "This switch case may be reached by fallthrough from the previous case";
                report(file, found, FALL_THROUGH, (start, end), message);
            }
        }
    }
}

fn label_end(file: &File<'_>, case: Id) -> u32 {
    let Data::Case { labels, guard, .. } = file.data(case) else {
        return file.ast[case].end;
    };
    guard
        .iter()
        .chain(labels.last())
        .map(|id| tree::span(file, tree::outermost(file, *id)).1)
        .max()
        .unwrap_or(file.ast[case].end)
}

fn is_announced(comment: &str) -> bool {
    let text = comment.to_ascii_lowercase();
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices("fall").any(|(at, word)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        let rest = text.get(at + word.len()..).unwrap_or_default();
        let rest = rest.strip_prefix('s').unwrap_or(rest);
        let rest = rest.strip_prefix([' ', '-']).unwrap_or(rest);
        let Some(rest) = rest.strip_prefix("thr") else {
            return false;
        };
        let ends = ["ough", "u"].iter().any(|end| {
            rest.strip_prefix(end)
                .is_some_and(|rest| !rest.starts_with(is_word))
        });
        at >= 2 && ends && !before.is_some_and(is_word)
    })
}

fn null_collection(file: &File<'_>, flow: &Dataflow, found: &mut Vec<Violation>) {
    let targets = tree::nearest(file, |_, data| {
        matches!(data, Data::Method(_) | Data::Lambda { .. } | Data::Class(_))
    });
    for (id, node) in file.nodes() {
        let Data::Return { expr: Some(expr) } = &node.data else {
            continue;
        };
        let target = tree::lookup(&targets, id);
        let ty = target.and_then(|target| {
            let ty = tree::method(file, target)?.return_type?;
            Some(tree::written_type(
                file,
                ty,
                tree::name_span(file, target).0,
            ))
        });
        let Some(ty) = ty else {
            continue;
        };
        let is_wanted = || is_array(file, ty) || is_collection(file, ty);
        let is_null = || {
            may_be_null(file, *expr) || {
                let access = tree::strip(file, *expr);
                let is_local = file.types().declaration(access).is_some_and(|variable| {
                    let role = tree::role(file, variable);
                    role != Role::Parameter && !is_field(role)
                });
                is_local
                    && flow.reaching(access).is_some_and(|reaching| {
                        !reaching.is_partial
                            && reaching
                                .values
                                .iter()
                                .any(|value| may_be_null(file, *value))
                    })
            }
        };
        if is_wanted() && is_null() {
            let message = "Return an empty collection rather than null.";
            report(file, found, NULL_COLLECTION, tree::span(file, id), message);
        }
    }
}

fn is_array(file: &File<'_>, ty: Id) -> bool {
    match file.data(ty) {
        Data::ArrayType { .. } => true,
        Data::AnnotatedType { ty, .. } => matches!(file.data(*ty), Data::ArrayType { .. }),
        _ => false,
    }
}

fn may_be_null(file: &File<'_>, expression: Id) -> bool {
    let mut pending = vec![expression];
    while let Some(id) = pending.pop() {
        match file.data(id) {
            Data::Literal {
                kind: LiteralKind::Null,
            } => return true,
            Data::Conditional {
                then, otherwise, ..
            } => pending.extend([*then, *otherwise]),
            Data::Parenthesized { expr } | Data::TypeCast { expr, .. } => pending.push(*expr),
            Data::Assignment { value, .. } => pending.push(*value),
            Data::SwitchExpression { cases, .. } => yielded(file, id, cases, &mut pending),
            _ => {}
        }
    }
    false
}

fn yielded(file: &File<'_>, switch: Id, cases: &[Id], values: &mut Vec<Id>) {
    for case in cases {
        if let Data::Case {
            body: Some(body), ..
        } = file.data(*case)
        {
            match file.data(*body) {
                Data::ExpressionStatement { expr } => values.push(*expr),
                data if data.is_expression() => values.push(*body),
                _ => {}
            }
        }
    }
    for id in tree::descendants(file, switch, false) {
        if let Data::Yield { expr } = file.data(id) {
            let owner = file
                .ancestors(id)
                .find(|above| matches!(file.data(*above), Data::SwitchExpression { .. }));
            if owner == Some(switch) {
                values.push(*expr);
            }
        }
    }
}

pub(crate) fn singular_fields(options: &mut Options<'_>) -> Check {
    let ignored = list(
        options,
        "ignoredAnnotations",
        "lombok.Setter,lombok.Getter,java.lang.Deprecated,lombok.experimental.Delegate,javafx.fxml.FXML",
    );
    Box::new(move |file, found| {
        let ignored: Vec<&str> = ignored.iter().map(String::as_str).collect();
        singular_field(file, &Dataflow::new(file), &ignored, found);
    })
}

fn singular_field(file: &File<'_>, flow: &Dataflow, ignored: &[&str], found: &mut Vec<Violation>) {
    let mut fields = Vec::new();
    for (id, variable) in tree::variables(file) {
        let is_candidate = tree::role(file, id) == Role::Field
            && !variable.enum_constant
            && !tree::effective(file, id).contains(Flags::FINAL)
            && is_private(file, id)
            && !is_annotated(file, id, ignored)
            && !tree::enclosing_class(file, id)
                .is_some_and(|owner| is_annotated(file, owner, GENERATING));
        if is_candidate {
            fields.push(id);
        }
    }
    for field in fields {
        let usages = file.types().usages(field);
        let is_read = usages.iter().any(|usage| is_read(file, *usage));
        if is_read
            && usages
                .iter()
                .all(|usage| is_local(file, flow, field, *usage))
        {
            let name = tree::variable(file, field).map_or("", |variable| variable.name);
            let message = format!("Perhaps '{name}' could be replaced by a local variable.");
            report(
                file,
                found,
                SINGULAR,
                tree::declared_span(file, field),
                message,
            );
        }
    }
}

pub(crate) fn is_private(file: &File<'_>, field: Id) -> bool {
    let is_hidden = |id: Id| tree::visibility(file, id) <= Visibility::Private;
    is_hidden(field)
        || file
            .ancestors(field)
            .any(|above| matches!(file.data(above), Data::Class(_)) && is_hidden(above))
}

pub(crate) fn is_read(file: &File<'_>, usage: Id) -> bool {
    if !tree::is_written(file, usage) {
        return true;
    }
    let Some(above) = tree::parent(file, usage) else {
        return false;
    };
    if matches!(file.data(above), Data::Assignment { .. }) {
        return false;
    }
    let Some(statement) = tree::parent(file, above) else {
        return false;
    };
    if !matches!(file.data(statement), Data::ExpressionStatement { .. }) {
        return true;
    }
    !tree::is_whole(file, statement)
}

fn is_local(file: &File<'_>, flow: &Dataflow, field: Id, usage: Id) -> bool {
    let owner = tree::enclosing_class(file, field);
    if tree::enclosing_class(file, usage) != owner {
        return false;
    }
    let is_static = tree::effective(file, field).contains(Flags::STATIC);
    let is_plain = match file.data(usage) {
        Data::MemberSelect { expr, .. } => {
            matches!(
                tree::stripped(file, *expr),
                Data::Identifier { name: "this" }
            )
        }
        _ => true,
    };
    if !is_static && !is_plain {
        return false;
    }
    for above in file.ancestors(usage) {
        match file.data(above) {
            Data::Lambda { .. } => return false,
            Data::Class(_) => break,
            _ => {}
        }
    }
    let is_strict_write = tree::is_written(file, usage)
        && matches!(
            tree::parent_data(file, usage),
            Some(Data::Assignment { .. })
        );
    is_strict_write
        || !flow
            .reaching(usage)
            .is_some_and(|reaching| reaching.has_initial_value)
}
