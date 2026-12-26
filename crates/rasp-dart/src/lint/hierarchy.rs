use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::Linter;
use super::inheritance::UNARY_MINUS;
use super::scope::Declaration;
use crate::ast::{Node, NodeId};

const FEW_TYPES: usize = 16;
const MOST_CLASSES: usize = 16;
const MOST_STOPS: usize = 64;

type Closure = Option<Rc<[NodeId]>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    Declares(NodeId),
    Inherits(NodeId),
}

#[derive(Clone, Copy, Debug)]
struct Place {
    enter: usize,
    leave: usize,
    depth: usize,
    top: NodeId,
}

#[derive(Debug, Default)]
struct Types {
    others: Vec<usize>,
    declaring: HashMap<NodeId, Vec<usize>>,
}

#[derive(Debug, Default)]
pub(super) struct Hierarchy {
    closures: HashMap<NodeId, Closure>,
    places: HashMap<NodeId, Place>,
    users: HashMap<NodeId, Vec<NodeId>>,
    large_lists: HashMap<NodeId, Types>,
}

impl Hierarchy {
    fn is_below(&self, class: NodeId, other: NodeId) -> bool {
        match (self.places.get(&class), self.places.get(&other)) {
            (Some(class), Some(other)) => other.enter <= class.enter && class.leave <= other.leave,
            _ => false,
        }
    }

    fn number(&mut self, tops: Vec<NodeId>, subclasses: &HashMap<NodeId, Vec<NodeId>>) {
        let mut count = 0;
        for top in tops {
            let mut open = vec![(top, 0, false)];
            while let Some((class, depth, is_done)) = open.pop() {
                count += 1;
                if is_done {
                    if let Some(place) = self.places.get_mut(&class) {
                        place.leave = count;
                    }
                    continue;
                }
                let place = Place {
                    enter: count,
                    leave: count,
                    depth,
                    top,
                };
                _ = self.places.insert(class, place);
                open.push((class, depth, true));
                let below = subclasses.get(&class).into_iter().flatten();
                open.extend(below.map(|&class| (class, depth + 1, false)));
            }
        }
    }
}

impl<'a> Linter<'a> {
    fn class_in_file(&self, ty: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        let Node::NamedType(named) = ast.node(ty) else {
            return None;
        };
        if named.import_prefix.is_some() {
            return None;
        }
        match self.resolve(ty, ast.lexeme(named.name))? {
            Declaration::TopLevel(declaration, _) => matches!(
                ast.node(declaration),
                Node::ClassDeclaration(_) | Node::MixinDeclaration(_) | Node::ClassTypeAlias(_)
            )
            .then_some(declaration),
            _ => None,
        }
    }

    fn closure(&self, hierarchy: &mut Hierarchy, class: NodeId) -> Closure {
        if let Some(known) = hierarchy.closures.get(&class) {
            return known.clone();
        }
        _ = hierarchy.closures.insert(class, None);
        let mut found = Some(HashSet::from([class]));
        for ty in self.supertypes(class) {
            let above = self
                .class_in_file(ty)
                .and_then(|class| self.closure(hierarchy, class));
            found = found.zip(above).map(|(mut found, above)| {
                found.extend(above.iter().copied());
                found
            });
            if found
                .as_ref()
                .is_none_or(|found| found.len() > MOST_CLASSES)
            {
                found = None;
                break;
            }
        }
        let found: Closure = found.map(|found| found.into_iter().collect());
        _ = hierarchy.closures.insert(class, found.clone());
        found
    }

    pub(super) fn hierarchy(&self) -> &Hierarchy {
        self.hierarchy.get_or_init(|| self.read_hierarchy())
    }

    fn read_hierarchy(&self) -> Hierarchy {
        let ast = self.ast;
        let mut hierarchy = Hierarchy::default();
        let mut tops = Vec::new();
        let mut subclasses: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        let Node::CompilationUnit(unit) = ast.node(ast.root) else {
            return hierarchy;
        };
        for &class in ast.list(unit.declarations) {
            for list in self.type_lists(class) {
                self.add_list(&mut hierarchy, list);
            }
            let superclass = match ast.node(class) {
                Node::ClassDeclaration(_) | Node::ClassTypeAlias(_) => self.superclass_of(class),
                _ => continue,
            };
            let mut above = superclass.and_then(|ty| self.class_in_file(ty));
            let mut used = HashSet::new();
            for &ty in self.type_lists(class).into_iter().flatten() {
                let closure = self
                    .class_in_file(ty)
                    .and_then(|class| self.closure(&mut hierarchy, class));
                match closure {
                    Some(closure) => used.extend(closure.iter().copied()),
                    None => above = None,
                }
            }
            for used in used {
                hierarchy.users.entry(used).or_default().push(class);
            }
            match above {
                Some(above) => subclasses.entry(above).or_default().push(class),
                None => tops.push(class),
            }
        }
        hierarchy.number(tops, &subclasses);
        hierarchy
    }

    fn add_list(&self, hierarchy: &mut Hierarchy, list: &[NodeId]) {
        let Some(&first) = list.first().filter(|_| list.len() > FEW_TYPES) else {
            return;
        };
        let mut types = Types::default();
        for (place, &ty) in list.iter().enumerate() {
            let closure = self
                .class_in_file(ty)
                .and_then(|class| self.closure(hierarchy, class));
            match closure {
                Some(closure) => {
                    for &class in closure.iter() {
                        types.declaring.entry(class).or_default().push(place);
                    }
                }
                None => types.others.push(place),
            }
        }
        _ = hierarchy.large_lists.insert(first, types);
    }

    pub(super) fn types_with(&self, list: &'a [NodeId], name: &str) -> Cow<'a, [NodeId]> {
        let types = list
            .first()
            .filter(|_| list.len() > FEW_TYPES)
            .and_then(|first| self.hierarchy().large_lists.get(first));
        let Some(types) = types else {
            return Cow::Borrowed(list);
        };
        let declaring = self
            .classes_with(name)
            .iter()
            .filter_map(|class| types.declaring.get(class));
        let mut places: Vec<usize> = declaring.flatten().chain(&types.others).copied().collect();
        places.sort_unstable();
        places.dedup();
        places
            .iter()
            .filter_map(|&place| list.get(place).copied())
            .collect()
    }

    fn classes_with(&self, name: &str) -> &[NodeId] {
        let name = if name == UNARY_MINUS { "-" } else { name };
        self.index().classes_with(name)
    }

    pub(super) fn next_above(&self, class: NodeId, name: &str) -> Option<Next> {
        let hierarchy = self.hierarchy();
        let place = hierarchy
            .places
            .get(&class)
            .filter(|place| place.depth > 0)?;
        let declaring = self.classes_with(name);
        let users = |class: &NodeId| hierarchy.users.get(class).map_or(&[][..], Vec::as_slice);
        let mut count = declaring.len();
        for class in declaring {
            count += users(class).len();
            if count > MOST_STOPS {
                return None;
            }
        }
        let own = declaring.iter().map(|&found| Next::Declares(found));
        let used = declaring.iter().flat_map(users);
        let stops = used.map(|&found| Next::Inherits(found)).chain(own);
        let nearest = stops
            .filter_map(|next| {
                let (Next::Declares(found) | Next::Inherits(found)) = next;
                let is_above = hierarchy.is_below(class, found) && next != Next::Declares(class);
                let place = hierarchy.places.get(&found).filter(|_| is_above)?;
                Some((place.depth, next))
            })
            .max_by_key(|(depth, _)| *depth);
        match nearest {
            None => Some(Next::Inherits(place.top)),
            Some((_, next)) => Some(next).filter(|next| *next != Next::Inherits(class)),
        }
    }
}
