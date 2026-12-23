use super::super::super::tree::Kind;
use super::super::source::Source;
use super::document::{DOCUMENT, Document};
use super::parse::{Axis, Ending, Expr, Path, Relation, Search, Step, Test};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

const STEPS_PER_ITEM: usize = 200;
const STEPS: usize = 1_000_000;

#[expect(
    clippy::rc_buffer,
    reason = "the buffer is shared once built and never changed"
)]
pub(super) struct Run<'r, 's> {
    document: &'r Document,
    source: &'r Source<'r, 's>,
    left: Cell<usize>,
    round: Cell<u32>,
    seen: RefCell<Vec<u32>>,
    fixed: RefCell<HashMap<usize, Rc<Vec<u32>>>>,
    starts: RefCell<HashMap<usize, Rc<Vec<bool>>>>,
}

#[derive(Clone, Copy)]
struct Focus {
    at: u32,
    position: usize,
    size: usize,
}

impl<'r, 's> Run<'r, 's> {
    pub(super) fn new(document: &'r Document, source: &'r Source<'r, 's>) -> Self {
        Self {
            document,
            source,
            left: Cell::new(STEPS + STEPS_PER_ITEM * document.len()),
            round: Cell::new(0),
            seen: RefCell::new(vec![0; document.len()]),
            fixed: RefCell::default(),
            starts: RefCell::default(),
        }
    }

    fn spend(&self, steps: usize) -> Option<()> {
        self.left.set(self.left.get().checked_sub(steps)?);
        Some(())
    }

    pub(super) fn select(&self, paths: &[Path], at: u32) -> Option<Vec<u32>> {
        let mut found = Vec::new();
        for path in paths {
            if path.is_absolute {
                let fixed = self.fixed.borrow().get(&path.id).cloned();
                let fixed = if let Some(fixed) = fixed {
                    fixed
                } else {
                    let fixed = Rc::new(self.follow(path, DOCUMENT)?);
                    drop(self.fixed.borrow_mut().insert(path.id, Rc::clone(&fixed)));
                    fixed
                };
                self.spend(fixed.len())?;
                found.extend_from_slice(&fixed);
            } else {
                found.extend(self.follow(path, at)?);
            }
        }
        if paths.len() > 1 {
            found.sort_unstable();
            found.dedup();
        }
        Some(found)
    }

    fn follow(&self, path: &Path, at: u32) -> Option<Vec<u32>> {
        let mut found = vec![at];
        for step in &path.steps {
            found = self.step(step, &found)?;
        }
        if path.ending != Ending::Node {
            found.retain(|at| self.ends(path.ending, *at));
        }
        Some(found)
    }

    fn kept(&self, filter: &Expr, nodes: Vec<u32>) -> Option<Vec<u32>> {
        let size = nodes.len();
        let mut kept = Vec::new();
        for (index, at) in nodes.into_iter().enumerate() {
            let position = index + 1;
            if self.truth(filter, Focus { at, position, size })? {
                kept.push(at);
            }
        }
        Some(kept)
    }

    fn step(&self, step: &Step, from: &[u32]) -> Option<Vec<u32>> {
        self.spend(from.len() + 1)?;
        let mut found = Vec::new();
        if step.is_placed() {
            for at in from {
                let mut own = self.axis(step.axis, &[*at])?;
                if is_reverse(step.axis) {
                    own.reverse();
                }
                own.retain(|at| self.passes(&step.test, *at));
                for filter in &step.filters {
                    own = self.kept(filter, own)?;
                }
                found.extend(own);
            }
            found.sort_unstable();
            found.dedup();
            return Some(found);
        }
        for at in self.axis(step.axis, from)? {
            if self.is_step(step, at)? {
                found.push(at);
            }
        }
        Some(found)
    }

    fn is_step(&self, step: &Step, at: u32) -> Option<bool> {
        if !self.passes(&step.test, at) {
            return Some(false);
        }
        for filter in &step.filters {
            let (position, size) = (0, 0);
            if !self.truth(filter, Focus { at, position, size })? {
                return Some(false);
            }
        }
        Some(true)
    }

    fn passes(&self, test: &Test, at: u32) -> bool {
        match (test, self.document.item(at).kind) {
            (Test::Anything, _) | (Test::Element, Some(_)) => true,
            (Test::Kinds(kinds), Some(kind)) => kinds.contains(&kind),
            _ => false,
        }
    }

    fn axis(&self, axis: Axis, from: &[u32]) -> Option<Vec<u32>> {
        let document = self.document;
        let last = u32::try_from(document.len()).ok()?;
        let mut found = Vec::new();
        let round = self.round.get() + 1;
        self.round.set(round);
        let mut seen = self.seen.borrow_mut();
        let mut chain = |found: &mut Vec<u32>, first, next: &dyn Fn(u32) -> Option<u32>| {
            let mut at = first;
            while let Some(one) = at {
                if std::mem::replace(&mut seen[one as usize], round) == round {
                    break;
                }
                found.push(one);
                at = next(one);
            }
        };
        let parent = |at: u32| document.item(at).parent;
        let next = |at: u32| document.item(at).next;
        let previous = |at: u32| document.item(at).previous;
        match axis {
            Axis::Itself => found.extend(from),
            Axis::Child => {
                for at in from {
                    chain(&mut found, document.children(*at).next(), &next);
                }
            }
            Axis::Parent => {
                for at in from {
                    chain(&mut found, parent(*at), &|_| None);
                }
            }
            Axis::Ancestor | Axis::AncestorOrSelf => {
                for at in from {
                    let is_self = axis == Axis::AncestorOrSelf;
                    let first = if is_self { Some(*at) } else { parent(*at) };
                    chain(&mut found, first, &parent);
                }
            }
            Axis::Descendant | Axis::DescendantOrSelf => {
                let skipped = u32::from(axis == Axis::Descendant);
                let mut end = 0;
                for at in from {
                    let last = document.item(*at).last;
                    found.extend((at + skipped).max(end)..last.max(end));
                    end = end.max(last);
                }
            }
            Axis::Following => {
                let first = from.iter().map(|at| document.item(*at).last).min();
                found.extend(first.unwrap_or(last)..last);
            }
            Axis::Preceding => found.extend(1..from.iter().copied().max().unwrap_or(1).max(1)),
            Axis::FollowingSibling => {
                for at in from {
                    chain(&mut found, next(*at), &next);
                }
            }
            Axis::PrecedingSibling => {
                for at in from {
                    chain(&mut found, previous(*at), &previous);
                }
            }
        }
        self.spend(found.len())?;
        if !found.is_sorted() {
            found.sort_unstable();
        }
        Some(found)
    }

    fn exists(&self, path: &Path, at: u32) -> Option<bool> {
        if path.is_absolute || path.is_placed() {
            return Some(!self.select(std::slice::from_ref(path), at)?.is_empty());
        }
        let known = self.starts.borrow().get(&path.id).cloned();
        let known = if let Some(known) = known {
            known
        } else {
            let starts = Rc::new(self.starts(path)?);
            drop(self.starts.borrow_mut().insert(path.id, Rc::clone(&starts)));
            starts
        };
        known.get(at as usize).copied()
    }

    fn starts(&self, path: &Path) -> Option<Vec<bool>> {
        let ids = self.document.ids();
        let mut good: Vec<bool> = ids.map(|at| self.ends(path.ending, at)).collect();
        for step in path.steps.iter().rev() {
            self.spend(good.len())?;
            for at in self.document.ids() {
                let is_good = good[at as usize] && self.is_step(step, at)?;
                good[at as usize] = is_good;
            }
            good = self.reaching(step.axis, &good);
        }
        Some(good)
    }

    fn reaching(&self, axis: Axis, good: &[bool]) -> Vec<bool> {
        let document = self.document;
        let mut found = vec![false; good.len()];
        let is_good = |at: Option<u32>| at.is_some_and(|at| good[at as usize]);
        match axis {
            Axis::Itself => found.copy_from_slice(good),
            Axis::Child => {
                for at in document.ids().filter(|at| good[*at as usize]) {
                    if let Some(parent) = document.item(at).parent {
                        found[parent as usize] = true;
                    }
                }
            }
            Axis::Parent => {
                for at in document.ids() {
                    found[at as usize] = is_good(document.item(at).parent);
                }
            }
            Axis::Ancestor | Axis::AncestorOrSelf => {
                for at in document.ids() {
                    let parent = document.item(at).parent;
                    found[at as usize] =
                        is_good(parent) || parent.is_some_and(|parent| found[parent as usize]);
                }
            }
            Axis::Descendant | Axis::DescendantOrSelf => {
                for at in document.ids().rev() {
                    let is_found = good[at as usize] || found[at as usize];
                    if let Some(parent) = document.item(at).parent.filter(|_| is_found) {
                        found[parent as usize] = true;
                    }
                }
            }
            Axis::FollowingSibling => {
                for at in document.ids().rev() {
                    let next = document.item(at).next;
                    found[at as usize] =
                        is_good(next) || next.is_some_and(|next| found[next as usize]);
                }
            }
            Axis::PrecedingSibling => {
                for at in document.ids() {
                    let previous = document.item(at).previous;
                    found[at as usize] = is_good(previous)
                        || previous.is_some_and(|previous| found[previous as usize]);
                }
            }
            Axis::Following => {
                let last = document.ids().rev().find(|at| good[*at as usize]);
                for at in document.ids() {
                    let end = document.item(at).last;
                    found[at as usize] = last.is_some_and(|last| last >= end);
                }
            }
            Axis::Preceding => {
                let first = document.ids().skip(1).find(|at| good[*at as usize]);
                for at in document.ids() {
                    found[at as usize] = first.is_some_and(|first| first < at);
                }
            }
        }
        if matches!(axis, Axis::AncestorOrSelf | Axis::DescendantOrSelf) {
            for (found, good) in found.iter_mut().zip(good) {
                *found |= good;
            }
        }
        found
    }

    fn truth(&self, expr: &Expr, focus: Focus) -> Option<bool> {
        Some(match expr {
            Expr::Any(all) => {
                for one in all {
                    if self.truth(one, focus)? {
                        return Some(true);
                    }
                }
                false
            }
            Expr::All(all) => {
                for one in all {
                    if !self.truth(one, focus)? {
                        return Some(false);
                    }
                }
                true
            }
            Expr::Not(one) => !self.truth(one, focus)?,
            Expr::Fixed(is_true) => *is_true,
            Expr::Paths(paths) => {
                for path in paths {
                    if self.exists(path, focus.at)? {
                        return Some(true);
                    }
                }
                false
            }
            Expr::Compare(one, relation, other) => self.compare(one, *relation, other, focus)?,
            Expr::Search(search, one, other) => {
                let (text, part) = (self.text(one, focus.at)?, self.text(other, focus.at)?);
                match search {
                    Search::Contains => text.contains(&part),
                    Search::Starts => text.starts_with(&part),
                    Search::Ends => text.ends_with(&part),
                }
            }
            Expr::Matches(text, pattern) => pattern.finds(&self.text(text, focus.at)?),
            _ => return None,
        })
    }

    fn compare(&self, one: &Expr, relation: Relation, other: &Expr, focus: Focus) -> Option<bool> {
        if let (Some(one), Some(other)) = (self.number(one, focus), self.number(other, focus)) {
            return Some(relation.holds(one, other));
        }
        if let Some(number) = self.number(other, focus) {
            return self.any_number(one, focus.at, |own| relation.holds(own, number));
        }
        if let Some(number) = self.number(one, focus) {
            return self.any_number(other, focus.at, |own| relation.holds(number, own));
        }
        let (own, others) = (self.texts(one, focus.at)?, self.texts(other, focus.at)?);
        self.spend(own.len() + others.len())?;
        Some(if relation == Relation::Equal {
            let others: std::collections::HashSet<&String> = others.iter().collect();
            own.iter().any(|text| others.contains(text))
        } else {
            let first = own.first().or_else(|| others.first());
            let mut all = own.iter().chain(&others);
            !own.is_empty() && !others.is_empty() && all.any(|text| Some(text) != first)
        })
    }

    fn any_number(&self, expr: &Expr, at: u32, holds: impl Fn(f64) -> bool) -> Option<bool> {
        let mut is_found = false;
        for text in self.texts(expr, at)? {
            let is_plain = |byte: u8| byte.is_ascii_digit() || b".eE+-".contains(&byte);
            if !text.bytes().all(is_plain) {
                return None;
            }
            is_found |= holds(text.parse().ok()?);
        }
        Some(is_found)
    }

    fn number(&self, expr: &Expr, focus: Focus) -> Option<f64> {
        let number = match expr {
            Expr::Number(number) => return Some(*number),
            Expr::Position => focus.position,
            Expr::Last => focus.size,
            Expr::Count(paths) => self.select(paths, focus.at)?.len(),
            Expr::Length(text) => self.text(text, focus.at)?.chars().count(),
            _ => return None,
        };
        Some(f64::from(u32::try_from(number).ok()?))
    }

    fn texts(&self, expr: &Expr, at: u32) -> Option<Vec<String>> {
        match expr {
            Expr::Text(text) => Some(vec![text.clone()]),
            Expr::Paths(paths) => {
                let found = self.select(paths, at)?;
                Some(found.iter().filter_map(|at| self.own_text(*at)).collect())
            }
            _ => None,
        }
    }

    fn text(&self, expr: &Expr, at: u32) -> Option<String> {
        let mut texts = self.texts(expr, at)?.into_iter();
        let first = texts.next().unwrap_or_default();
        texts.next().is_none().then_some(first)
    }

    fn ends(&self, ending: Ending, at: u32) -> bool {
        match ending {
            Ending::Node => true,
            Ending::Text => self.document.item(at).kind.is_some_and(has_text),
            Ending::Unknown => false,
        }
    }

    fn own_text(&self, at: u32) -> Option<String> {
        let item = self.document.item(at);
        let kind = item.kind.filter(|kind| has_text(*kind))?;
        let text = self.source.file.text(item.start, item.end);
        let text = match kind {
            Kind::StringLiteral => text.strip_prefix('"')?.strip_suffix('"')?,
            _ => text,
        };
        Some(text.replace('\r', "\\r").replace('\n', "\\n"))
    }
}

impl Relation {
    fn holds(self, one: f64, other: f64) -> bool {
        match self {
            Self::Equal => one.total_cmp(&other).is_eq(),
            Self::Unequal => one.total_cmp(&other).is_ne(),
            Self::Less => one < other,
            Self::LessOrEqual => one <= other,
            Self::More => one > other,
            Self::MoreOrEqual => one >= other,
        }
    }
}

const fn is_reverse(axis: Axis) -> bool {
    matches!(
        axis,
        Axis::Ancestor | Axis::AncestorOrSelf | Axis::PrecedingSibling
    )
}

const fn has_text(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Ident
            | Kind::NumInt
            | Kind::NumLong
            | Kind::NumFloat
            | Kind::NumDouble
            | Kind::StringLiteral
            | Kind::CharLiteral
            | Kind::TextBlockContent
            | Kind::CommentContent
    )
}
