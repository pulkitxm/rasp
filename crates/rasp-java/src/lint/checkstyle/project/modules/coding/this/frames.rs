use std::collections::{HashMap, HashSet};

use super::super::super::super::super::tree::{Kind, Ref};
use super::super::super::super::source::Source;
use super::super::unnamed::parameters;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Shared,
    Final,
    Open,
}

#[derive(Default)]
pub(super) struct Members<'s> {
    pub fields: HashMap<&'s str, Field>,
    pub methods: HashMap<(&'s str, usize), bool>,
}

pub(super) enum Names<'s> {
    Type(Members<'s>),
    Routine(HashMap<&'s str, u32>),
    Block(HashMap<&'s str, u32>),
    Hidden(HashMap<&'s str, u32>),
    Lambda(HashMap<&'s str, u32>),
}

pub(super) struct Frame<'s> {
    pub at: Ref,
    pub above: Option<usize>,
    pub names: Names<'s>,
    pub is_static: bool,
    pub is_constructor: bool,
    pub is_compact: bool,
    pub base: Option<&'s str>,
}

pub(super) struct Use {
    pub at: Ref,
    pub frame: usize,
}

#[expect(
    clippy::struct_field_names,
    reason = "the names follow what the fields hold"
)]
#[derive(Default)]
pub(super) struct Frames<'s> {
    pub frames: Vec<Frame<'s>>,
    pub uses: Vec<Use>,
    pub names: HashMap<&'s str, Vec<u32>>,
    pub returned: HashMap<&'s str, Vec<u32>>,
    pub direct: HashMap<&'s str, Vec<u32>>,
    pub inherited: HashMap<&'s str, Members<'s>>,
}

#[derive(Clone, Copy)]
struct Step {
    at: Ref,
    frame: Option<usize>,
    returns: Option<u32>,
}

impl<'s> Frames<'s> {
    pub(super) fn new(source: &Source<'_, 's>) -> Self {
        let mut frames = Self::default();
        let mut steps = vec![Step {
            at: source.tree.root(),
            frame: None,
            returns: None,
        }];
        while let Some(step) = steps.pop() {
            frames.enter(source, step, &mut steps);
        }
        let all = [&mut frames.names, &mut frames.returned, &mut frames.direct];
        for places in all.into_iter().flat_map(HashMap::values_mut) {
            places.sort_unstable();
        }
        frames.inherit(source);
        frames
    }

    fn inherit(&mut self, source: &Source<'_, 's>) {
        let mut types: HashMap<&str, Vec<&Frame<'s>>> = HashMap::new();
        for frame in &self.frames {
            if let Names::Type(_) = frame.names
                && source.kind(frame.at) != Kind::Objblock
            {
                types.entry(source.name(frame.at)).or_default().push(frame);
            }
        }
        let bases: HashSet<&str> = self.frames.iter().filter_map(|at| at.base).collect();
        let inherited = bases
            .into_iter()
            .filter(|base| types.contains_key(base))
            .map(|base| (base, all_of(source, &types, base)));
        self.inherited = inherited.collect();
    }

    fn enter(&mut self, source: &Source<'_, 's>, step: Step, steps: &mut Vec<Step>) {
        let kind = source.kind(step.at);
        if kind == Kind::Ident {
            self.note(source, step);
            return;
        }
        let returns = match kind {
            Kind::LiteralReturn => Some(source.start(step.at)),
            _ => step.returns,
        };
        let inner =
            names(source, step.at).map_or(step.frame, |names| Some(self.open(source, step, names)));
        for at in source.children(step.at) {
            let is_inside = kind != Kind::LiteralTry
                || matches!(source.kind(at), Kind::ResourceSpecification | Kind::Slist);
            let frame = if is_inside { inner } else { step.frame };
            steps.push(Step { at, frame, returns });
        }
    }

    fn note(&mut self, source: &Source<'_, 's>, step: Step) {
        let name = source.text(step.at);
        let start = source.start(step.at);
        self.names.entry(name).or_default().push(start);
        if let Some(returns) = step.returns {
            self.returned.entry(name).or_default().push(returns);
        }
        if source.is(source.previous(step.at), Kind::LiteralThis) {
            self.direct.entry(name).or_default().push(start);
        }
        if let Some(frame) = step.frame
            && is_use(source, step.at)
        {
            self.uses.push(Use { at: step.at, frame });
        }
    }

    fn open(&mut self, source: &Source<'_, 's>, step: Step, names: Names<'s>) -> usize {
        let above = step.frame.and_then(|frame| self.frames.get(frame));
        let mut is_static = above.is_some_and(|above| above.is_static);
        let mut is_constructor = above.is_some_and(|above| above.is_constructor);
        let mut is_compact = above.is_some_and(|above| above.is_compact);
        match source.kind(step.at) {
            Kind::MethodDef => {
                is_static = source.has_modifier(step.at, Kind::LiteralStatic);
                is_constructor = false;
            }
            Kind::CtorDef => is_constructor = true,
            Kind::CompactCtorDef => {
                is_constructor = true;
                is_compact = true;
            }
            Kind::StaticInit => {
                is_static = true;
                is_constructor = false;
            }
            Kind::InstanceInit => is_constructor = false,
            _ => {}
        }
        let creation = source.parent(step.at);
        let base = creation.filter(|_| source.kind(step.at) == Kind::Objblock);
        let base = base.and_then(|creation| base_names(source, creation).next());
        self.frames.push(Frame {
            at: step.at,
            above: step.frame,
            names,
            is_static,
            is_constructor,
            is_compact,
            base,
        });
        self.frames.len() - 1
    }
}

fn all_of<'s>(
    source: &Source<'_, 's>,
    types: &HashMap<&str, Vec<&Frame<'s>>>,
    base: &'s str,
) -> Members<'s> {
    let mut all = Members::default();
    let mut seen = HashSet::from([base]);
    let mut open = vec![base];
    while let Some(name) = open.pop() {
        for frame in types.get(name).into_iter().flatten() {
            if let Names::Type(members) = &frame.names {
                all.fields.extend(&members.fields);
                all.methods.extend(&members.methods);
            }
            for clause in [Kind::ExtendsClause, Kind::ImplementsClause] {
                let clause = source.child(frame.at, clause).into_iter();
                let above = clause.flat_map(|clause| base_names(source, clause));
                open.extend(above.filter(|name| seen.insert(name)));
            }
        }
    }
    all
}

#[expect(
    clippy::similar_names,
    reason = "the names follow the terms of the grammar"
)]
fn base_names<'s>(source: &Source<'_, 's>, list: Ref) -> impl Iterator<Item = &'s str> {
    source
        .children(list)
        .filter_map(|at| match source.kind(at) {
            Kind::Ident => Some(source.text(at)),
            Kind::Dot => {
                let parts = source.children(at);
                let last = parts
                    .filter(|part| source.kind(*part) == Kind::Ident)
                    .last();
                last.map(|last| source.text(last))
            }
            _ => None,
        })
}

fn names<'s>(source: &Source<'_, 's>, at: Ref) -> Option<Names<'s>> {
    let names = match source.kind(at) {
        Kind::CompactCompilationUnit
        | Kind::ClassDef
        | Kind::InterfaceDef
        | Kind::EnumDef
        | Kind::RecordDef
        | Kind::AnnotationDef => members(source, at),
        Kind::Objblock if source.parent_kind(at) == Some(Kind::LiteralNew) => members(source, at),
        Kind::MethodDef | Kind::CtorDef => {
            Names::Routine(declared(source, children_of(source, at, Kind::Parameters)))
        }
        Kind::CompactCtorDef | Kind::StaticInit | Kind::InstanceInit => {
            Names::Routine(HashMap::new())
        }
        Kind::Slist => Names::Block(declared(source, variables(source, Some(at)))),
        Kind::LiteralFor => {
            let clause = [Kind::ForInit, Kind::ForEachClause]
                .into_iter()
                .find_map(|kind| source.child(at, kind));
            Names::Hidden(declared(source, variables(source, clause)))
        }
        Kind::LiteralCatch => {
            let parameter = source.child(at, Kind::ParameterDef);
            Names::Hidden(declared(source, parameter.into_iter()))
        }
        Kind::LiteralTry => {
            let list = source.child(at, Kind::ResourceSpecification)?;
            let resources = children_of(source, list, Kind::Resources);
            let resources = resources.filter(|at| source.has(*at, Kind::Type));
            Names::Hidden(declared(source, resources))
        }
        Kind::Lambda => {
            let parameters = parameters(source, at).into_iter();
            let parameters = parameters.map(|(at, name)| (name, source.start(at)));
            Names::Lambda(parameters.collect())
        }
        _ => return None,
    };
    Some(names)
}

fn children_of(source: &Source<'_, '_>, at: Ref, kind: Kind) -> impl Iterator<Item = Ref> {
    let list = source.child(at, kind);
    list.into_iter().flat_map(|list| source.children(list))
}

fn variables(source: &Source<'_, '_>, list: Option<Ref>) -> impl Iterator<Item = Ref> {
    list.into_iter()
        .flat_map(|list| source.children(list))
        .filter(|at| source.kind(*at) == Kind::VariableDef)
}

fn declared<'s>(
    source: &Source<'_, 's>,
    declarations: impl Iterator<Item = Ref>,
) -> HashMap<&'s str, u32> {
    let mut places = HashMap::new();
    for name in declarations.filter_map(|at| source.child(at, Kind::Ident)) {
        _ = places
            .entry(source.text(name))
            .or_insert_with(|| source.start(name));
    }
    places
}

fn members<'s>(source: &Source<'_, 's>, owner: Ref) -> Names<'s> {
    let kind = source.kind(owner);
    let is_interface = matches!(kind, Kind::InterfaceDef | Kind::AnnotationDef);
    let mut fields = HashMap::new();
    let mut methods = HashMap::new();
    for component in children_of(source, owner, Kind::RecordComponents) {
        if let Some(name) = source.child(component, Kind::Ident) {
            _ = fields.insert(source.text(name), Field::Final);
        }
    }
    for member in all_members(source, owner) {
        let is_static = source.has_modifier(member, Kind::LiteralStatic);
        let name = source.name(member);
        match source.kind(member) {
            Kind::EnumConstantDef => {
                _ = fields.entry(name).or_insert(Field::Shared);
            }
            Kind::VariableDef if is_static || is_interface => {
                _ = fields.entry(name).or_insert(Field::Shared);
            }
            Kind::VariableDef if source.has_modifier(member, Kind::Final) => {
                _ = fields.insert(name, Field::Final);
            }
            Kind::VariableDef => {
                let field = fields.entry(name).or_insert(Field::Open);
                if *field == Field::Shared {
                    *field = Field::Open;
                }
            }
            Kind::MethodDef => {
                let list = source.child(member, Kind::Parameters);
                let count = list.map_or(0, |list| source.count(list, Kind::ParameterDef));
                *methods.entry((name, count)).or_insert(false) |= is_static;
            }
            _ => {}
        }
    }
    Names::Type(Members { fields, methods })
}

fn all_members(source: &Source<'_, '_>, owner: Ref) -> Vec<Ref> {
    let is_body = matches!(
        source.kind(owner),
        Kind::Objblock | Kind::CompactCompilationUnit
    );
    let body = source.child(owner, Kind::Objblock).filter(|_| !is_body);
    let own: Vec<Ref> = source.children(body.unwrap_or(owner)).collect();
    let constants = own.iter().copied();
    let mut members: Vec<Ref> = constants
        .filter(|at| source.kind(*at) == Kind::EnumConstantDef)
        .flat_map(|constant| children_of(source, constant, Kind::Objblock))
        .collect();
    members.extend(own);
    members
}

fn is_use(source: &Source<'_, '_>, name: Ref) -> bool {
    let Some(above) = source.parent(name) else {
        return false;
    };
    match source.kind(above) {
        Kind::Dot | Kind::MethodRef => {
            let mut owners = source.tree.ancestors(above).map(|at| source.kind(at));
            source.previous(name).is_none()
                && owners.find(|kind| *kind != Kind::Dot) != Some(Kind::Annotation)
        }
        Kind::AnnotationMemberValuePair => source.previous(name).is_some(),
        Kind::Type
        | Kind::TypeArgument
        | Kind::LiteralNew
        | Kind::Annotation
        | Kind::VariableDef
        | Kind::MethodDef
        | Kind::CtorDef
        | Kind::CompactCtorDef
        | Kind::ClassDef
        | Kind::InterfaceDef
        | Kind::EnumDef
        | Kind::RecordDef
        | Kind::AnnotationDef
        | Kind::EnumConstantDef
        | Kind::ParameterDef
        | Kind::AnnotationFieldDef
        | Kind::RecordComponentDef
        | Kind::Resource => false,
        _ => true,
    }
}
