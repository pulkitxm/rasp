mod frames;

use self::frames::{Field, Frame, Frames, Members, Names, Use};
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::assignments::is_assignment;

pub(super) fn require_this(options: &mut Options<'_>) -> Check {
    let fields = options.flag("checkFields", true);
    let methods = options.flag("checkMethods", true);
    let is_narrow = options.flag("validateOnlyOverlapping", true);
    Box::new(move |source, found| {
        let frames = Frames::new(source);
        let names = Usage {
            source,
            frames,
            is_narrow,
        };
        for name in &names.frames.uses {
            let is_call = names.is_call(name.at);
            let is_bare = if is_call {
                methods && !is_narrow && names.calls_own_method(name)
            } else {
                fields && names.is_bare_field(name)
            };
            if is_bare {
                let what = if is_call { "method" } else { "field" };
                let name_text = source.text(name.at);
                let message = format!("Write `this.` before the {what} `{name_text}`");
                found.node(source, name.at, message);
            }
        }
    })
}

struct Usage<'a, 'f, 's> {
    source: &'a Source<'f, 's>,
    frames: Frames<'s>,
    is_narrow: bool,
}

struct Owner<'a, 's> {
    at: usize,
    is_far: bool,
    is_base: bool,
    members: &'a Members<'s>,
}

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
enum Origin {
    Field(Field),
    Variable(usize),
}

impl<'s> Usage<'_, '_, 's> {
    fn above(&self, frame: usize) -> impl Iterator<Item = (usize, &Frame<'s>)> {
        let next = |at: usize| self.frames.frames.get(at).map(|frame| (at, frame));
        std::iter::successors(next(frame), move |(_, frame)| frame.above.and_then(next))
    }

    fn types(&self, frame: usize) -> impl Iterator<Item = Owner<'_, 's>> {
        let mut is_inside = false;
        let mut is_nested = false;
        let own = self.above(frame).filter_map(move |(at, frame)| {
            let is_anonymous = self.source.kind(frame.at) == Kind::Objblock;
            let Names::Type(members) = &frame.names else {
                is_inside |= matches!(frame.names, Names::Routine(_) | Names::Block(_));
                return None;
            };
            if is_anonymous && !is_inside {
                return None;
            }
            let is_file = self.source.kind(frame.at) == Kind::CompactCompilationUnit;
            let is_far = is_nested && (is_anonymous || is_file);
            is_inside = true;
            is_nested = true;
            let own = Owner {
                at,
                is_far,
                is_base: false,
                members,
            };
            Some((own, frame.base))
        });
        own.flat_map(|(own, base)| {
            let members = base.and_then(|base| self.frames.inherited.get(base));
            let base = members.map(|members| Owner {
                at: own.at,
                is_far: true,
                is_base: true,
                members,
            });
            [Some(own), base].into_iter().flatten()
        })
    }

    fn is_call(&self, name: Ref) -> bool {
        let source = self.source;
        source.parent_kind(name) == Some(Kind::MethodCall) && source.previous(name).is_none()
    }

    fn calls_own_method(&self, name: &Use) -> bool {
        let source = self.source;
        let list = source
            .parent(name.at)
            .and_then(|call| source.child(call, Kind::Elist));
        let count = list.map_or(0, |list| {
            let values = source.children(list);
            values.filter(|at| source.kind(*at) != Kind::Comma).count()
        });
        let text = source.text(name.at);
        let is_shared = self.types(name.frame).find_map(|owner| {
            let method = owner.members.methods.get(&(text, count));
            let is_hidden = !owner.is_base && owner.members.fields.contains_key(text);
            match method {
                Some(is_static) => Some(owner.is_far || *is_static),
                None => is_hidden.then_some(true),
            }
        });
        is_shared == Some(false)
    }

    fn is_bare_field(&self, name: &Use) -> bool {
        let Some(frame) = self.frames.frames.get(name.frame) else {
            return false;
        };
        match self.origin(name).filter(|_| !frame.is_compact) {
            Some(Origin::Field(field)) => {
                !self.is_narrow && !frame.is_static && field != Field::Shared
            }
            Some(Origin::Variable(owner)) => self.is_confused(name, owner, frame.is_static),
            None => false,
        }
    }

    fn origin(&self, name: &Use) -> Option<Origin> {
        let text = self.source.text(name.at);
        let start = self.source.start(name.at);
        let is_before = |place: Option<&u32>| place.is_some_and(|place| *place < start);
        let mut is_lambda = true;
        let field = self.field(name.frame, text);
        for (at, frame) in self.above(name.frame) {
            if let Some((owner, field)) = field
                && owner == at
            {
                return Some(Origin::Field(field));
            }
            match &frame.names {
                Names::Routine(names) | Names::Block(names) if is_before(names.get(text)) => {
                    return Some(Origin::Variable(at));
                }
                Names::Hidden(names) if is_before(names.get(text)) => return None,
                Names::Lambda(names) => {
                    if is_lambda && names.contains_key(text) {
                        return None;
                    }
                    is_lambda = false;
                }
                Names::Type(_) => is_lambda = false,
                _ => {}
            }
        }
        None
    }

    fn field(&self, frame: usize, name: &str) -> Option<(usize, Field)> {
        self.types(frame).find_map(|owner| {
            let field = owner.members.fields.get(name)?;
            let field = if owner.is_far { Field::Shared } else { *field };
            Some((owner.at, field))
        })
    }

    fn is_confused(&self, name: &Use, owner: usize, is_static: bool) -> bool {
        let source = self.source;
        let text = source.text(name.at);
        let Some(frame) = self.frames.frames.get(owner) else {
            return false;
        };
        let is_open = match self.field(owner, text) {
            Some((_, Field::Open)) => true,
            Some((_, Field::Final)) => frame.is_constructor,
            _ => false,
        };
        let Some(assignment) = self.assignment(name.at).filter(|_| is_open) else {
            return false;
        };
        let is_parameter = matches!(frame.names, Names::Routine(_));
        if is_static && !(is_parameter && frame.is_constructor) {
            return false;
        }
        let subject = if is_parameter {
            frame.at
        } else {
            source.parent(frame.at).unwrap_or(frame.at)
        };
        let area = (source.leftmost(subject), self.end(subject));
        let has = |places: Option<&Vec<u32>>, (from, to)| {
            places.is_some_and(|places| {
                let first = places.partition_point(|at| *at < from);
                places.get(first).is_some_and(|at| *at < to)
            })
        };
        if has(self.frames.direct.get(text), area) {
            return false;
        }
        let end = source.end(source.deep_last(assignment));
        let value = (source.end(name.at), end);
        let kind = source.kind(assignment);
        let is_own = has(self.frames.names.get(text), value);
        if is_own || (is_parameter && kind != Kind::Assign) {
            return (is_parameter && frame.is_constructor)
                || !has(self.frames.returned.get(text), area);
        }
        let is_plain = kind == Kind::Assign && source.previous(name.at).is_none();
        is_plain && is_parameter && !frame.is_constructor && !self.is_narrow
    }

    fn end(&self, subject: Ref) -> u32 {
        let source = self.source;
        let last = source.parent(subject).and_then(|above| source.last(above));
        source.end(source.deep_last(last.unwrap_or(subject)))
    }

    fn assignment(&self, name: Ref) -> Option<Ref> {
        let source = self.source;
        let assignment = source.parent(name)?;
        let before = source.previous(name);
        let kind = source.kind(assignment);
        let is_counted =
            is_assignment(kind) && !matches!(kind, Kind::MinusAssign | Kind::BorAssign);
        let is_target = before.is_none() || source.is(before, Kind::Lparen);
        (is_target && is_counted).then_some(assignment)
    }
}
