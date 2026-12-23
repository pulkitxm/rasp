use std::collections::BTreeMap;
use std::rc::Rc;

use crate::source::{Range, Source, to_u32};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewriteError {
    CrossingInsertions,
    DifferentReplacements,
    SwallowedInsertions,
    OutOfBounds,
}

type Outcome<T> = Result<T, RewriteError>;
type Actions = Vec<Rc<Action>>;
type Span = (i64, i64);

#[derive(Clone, Debug, Default)]
struct Action {
    range: Span,
    insert_before: Rc<str>,
    replacement: Option<Rc<str>>,
    insert_after: Rc<str>,
    children: Actions,
}

#[derive(Default)]
struct Family {
    parent: Option<Rc<Action>>,
    left: Actions,
    right: Actions,
    fusible: Actions,
    child: Option<Actions>,
}

impl Action {
    fn is_empty(&self) -> bool {
        self.insert_before.is_empty()
            && self.insert_after.is_empty()
            && self.children.is_empty()
            && self
                .replacement
                .as_ref()
                .is_none_or(|text| text.is_empty() && self.range.0 == self.range.1)
    }

    fn is_insertion(&self) -> bool {
        !self.insert_before.is_empty()
            || !self.insert_after.is_empty()
            || self
                .replacement
                .as_ref()
                .is_some_and(|text| !text.is_empty())
    }

    fn combine(self: &Rc<Self>, action: &Rc<Self>) -> Outcome<Rc<Self>> {
        if action.is_empty() {
            return Ok(Rc::clone(self));
        }
        self.do_combine(action)
    }

    fn do_combine(self: &Rc<Self>, action: &Rc<Self>) -> Outcome<Rc<Self>> {
        if action.range == self.range {
            self.merge(action)
        } else {
            self.place_in_hierarchy(action)
        }
    }

    fn with_children(&self, children: Actions) -> Outcome<Rc<Self>> {
        Ok(Rc::new(Self {
            children: Self::swallow(self.replacement.is_some(), children)?,
            ..self.clone()
        }))
    }

    fn swallow(replaced: bool, children: Actions) -> Outcome<Actions> {
        if !replaced {
            return Ok(children);
        }
        if children.iter().any(|child| child.is_insertion()) {
            return Err(RewriteError::SwallowedInsertions);
        }
        Ok(Vec::new())
    }

    fn place_in_hierarchy(self: &Rc<Self>, action: &Rc<Self>) -> Outcome<Rc<Self>> {
        let family = self.analyse_hierarchy(action)?;
        let mut children = family.left;
        if !family.fusible.is_empty() {
            children.extend(family.child.into_iter().flatten());
            children.extend(family.right);
            return self.fuse_deletions(action, &family.fusible, children);
        }
        let sibling = if let Some(parent) = family.parent {
            parent.do_combine(action)?
        } else if let Some(child) = family.child {
            action
                .with_children(child)?
                .combine_children(&action.children)?
        } else {
            Rc::clone(action)
        };
        children.push(sibling);
        children.extend(family.right);
        self.with_children(children)
    }

    fn combine_children(self: Rc<Self>, more: &[Rc<Self>]) -> Outcome<Rc<Self>> {
        more.iter()
            .try_fold(self, |parent, child| parent.place_in_hierarchy(child))
    }

    fn fuse_deletions(
        &self,
        action: &Rc<Self>,
        fusible: &[Rc<Self>],
        others: Actions,
    ) -> Outcome<Rc<Self>> {
        let without = self.with_children(others)?;
        let range = fusible.iter().fold(action.range, |range, child| {
            (range.0.min(child.range.0), range.1.max(child.range.1))
        });
        without.do_combine(&Rc::new(Self {
            range,
            ..Self::clone(action)
        }))
    }

    fn overlapping(&self, (begin, end): Span) -> (usize, usize) {
        let children = &self.children;
        let left = children.partition_point(|child| child.range.1 <= begin);
        let start = left.saturating_sub(1);
        let right = start + children[start..].partition_point(|child| child.range.0 < end);
        (left, right)
    }

    fn is_free(&self, action: &Self) -> bool {
        let (left, right) = self.overlapping(action.range);
        left == right
    }

    fn container(&self, action: &Self) -> Option<usize> {
        let (left, right) = self.overlapping(action.range);
        let index = left.min(right);
        let (begin, end) = self.children.get(index)?.range;
        (left.abs_diff(right) == 1 && begin <= action.range.0 && end >= action.range.1)
            .then_some(index)
    }

    fn absorb(self: &mut Rc<Self>, actions: &[&Rc<Self>]) -> Outcome<()> {
        if self.replacement.is_some() {
            for action in actions {
                *self = self.place_in_hierarchy(action)?;
            }
            return Ok(());
        }
        let (free, bound): (Vec<&Rc<Self>>, Vec<&Rc<Self>>) = actions
            .iter()
            .copied()
            .partition(|action| self.is_free(action));
        let mut crossing = Vec::new();
        let mut contained: BTreeMap<usize, Vec<_>> = BTreeMap::new();
        for action in bound {
            match self.container(action) {
                Some(index) => contained.entry(index).or_default().push(action),
                None => crossing.push(action),
            }
        }
        if !contained.is_empty() {
            let children = &mut Rc::make_mut(self).children;
            for (index, group) in contained {
                let child = &mut children[index];
                match group[..] {
                    [action] if action.range == child.range => *child = child.merge(action)?,
                    _ => child.absorb(&group)?,
                }
            }
        }
        for action in crossing {
            *self = self.place_in_hierarchy(action)?;
        }
        Rc::make_mut(self).insert_free(&free);
        Ok(())
    }

    fn insert_free(&mut self, actions: &[&Rc<Self>]) {
        let Some(first) = actions.first() else {
            return;
        };
        let at = self.overlapping(first.range).0;
        let mut rest = self.children.split_off(at).into_iter().peekable();
        for &action in actions {
            let is_before = |child: &Rc<Self>| child.range.1 <= action.range.0;
            while let Some(child) = rest.next_if(is_before) {
                self.children.push(child);
            }
            self.children.push(Rc::clone(action));
        }
        self.children.extend(rest);
    }

    fn analyse_hierarchy(&self, action: &Self) -> Outcome<Family> {
        let children = &self.children;
        let (begin, end) = action.range;
        let (mut left, mut right) = self.overlapping(action.range);
        let mut family = Family::default();
        if right < left {
            left -= 1;
            right += 1;
            family.parent = Some(Rc::clone(&children[left]));
        } else if right > left {
            let first = children[left].range.0;
            let last = children[right - 1].range.1;
            if right - left == 1 && first <= begin && last >= end {
                family.parent = Some(Rc::clone(&children[left]));
            } else {
                let mut contained = children[left..right].to_vec();
                if first < begin {
                    family.fusible.push(contained.remove(0));
                }
                if last > end
                    && let Some(child) = contained.pop()
                {
                    family.fusible.push(child);
                }
                if family
                    .fusible
                    .iter()
                    .any(|child| action.is_insertion() || child.is_insertion())
                {
                    return Err(RewriteError::CrossingInsertions);
                }
                family.child = Some(contained);
            }
        }
        family.left = children[..left].to_vec();
        family.right = children[right..].to_vec();
        Ok(family)
    }

    fn merge(&self, action: &Self) -> Outcome<Rc<Self>> {
        if let (Some(old), Some(new)) = (&self.replacement, &action.replacement)
            && old != new
        {
            return Err(RewriteError::DifferentReplacements);
        }
        let replacement = action
            .replacement
            .clone()
            .or_else(|| self.replacement.clone());
        Rc::new(Self {
            range: self.range,
            insert_before: concat(&action.insert_before, &self.insert_before),
            insert_after: concat(&self.insert_after, &action.insert_after),
            children: Self::swallow(replacement.is_some(), self.children.clone())?,
            replacement,
        })
        .combine_children(&action.children)
    }

    fn collect(&self, out: &mut Vec<(Span, Rc<str>)>) {
        let (begin, end) = self.range;
        if !self.insert_before.is_empty() {
            out.push(((begin, begin), Rc::clone(&self.insert_before)));
        }
        if let Some(text) = &self.replacement {
            out.push((self.range, Rc::clone(text)));
        }
        for child in &self.children {
            child.collect(out);
        }
        if !self.insert_after.is_empty() {
            out.push(((end, end), Rc::clone(&self.insert_after)));
        }
    }
}

fn concat(first: &Rc<str>, second: &Rc<str>) -> Rc<str> {
    if first.is_empty() {
        Rc::clone(second)
    } else if second.is_empty() {
        Rc::clone(first)
    } else {
        Rc::from([&**first, &**second].concat())
    }
}

pub trait Ranged<'a> {
    fn as_range(&self) -> Range<'a>;
}

impl<'a> Ranged<'a> for Range<'a> {
    fn as_range(&self) -> Self {
        *self
    }
}

impl<'a> Ranged<'a> for crate::ast::Node<'a> {
    fn as_range(&self) -> Range<'a> {
        self.range()
    }
}

#[derive(Clone, Debug)]
pub struct Corrector<'a> {
    src: &'a Source,
    root: Rc<Action>,
    error: Option<RewriteError>,
}

impl<'a> Corrector<'a> {
    #[must_use]
    pub fn new(src: &'a Source) -> Self {
        Self {
            src,
            root: Rc::new(Action {
                range: (-1, i64::from(to_u32(src.len())) + 1),
                ..Action::default()
            }),
            error: None,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.root.is_empty()
    }

    #[must_use]
    pub const fn error(&self) -> Option<RewriteError> {
        self.error
    }

    pub fn merge(&mut self, other: &Self) -> Result<(), RewriteError> {
        let actions: Vec<_> = other.root.children.iter().collect();
        if actions.iter().all(|action| self.root.is_free(action)) {
            Rc::make_mut(&mut self.root).insert_free(&actions);
        } else {
            let mut root = Rc::clone(&self.root);
            root.absorb(&actions)?;
            self.root = root;
        }
        Ok(())
    }

    fn combine(&mut self, range: Range<'_>, action: Action) {
        if self.error.is_some() {
            return;
        }
        let range = (i64::from(range.begin), i64::from(range.end));
        self.combine_at(range, action);
    }

    fn combine_at(&mut self, range: Span, action: Action) {
        if range.0 < 0 || range.1 > i64::from(to_u32(self.src.len())) || range.0 > range.1 {
            self.error = Some(RewriteError::OutOfBounds);
            return;
        }
        let action = Rc::new(Action { range, ..action });
        if !action.is_empty() && self.root.is_free(&action) {
            Rc::make_mut(&mut self.root).insert_free(&[&action]);
            return;
        }
        match self.root.combine(&action) {
            Ok(root) => self.root = root,
            Err(error) => self.error = Some(error),
        }
    }

    pub fn replace(&mut self, at: impl Ranged<'a>, text: impl AsRef<str>) {
        self.combine(
            at.as_range(),
            Action {
                replacement: Some(Rc::from(text.as_ref())),
                ..Action::default()
            },
        );
    }

    pub fn wrap(&mut self, at: impl Ranged<'a>, before: impl AsRef<str>, after: impl AsRef<str>) {
        self.combine(
            at.as_range(),
            Action {
                insert_before: Rc::from(before.as_ref()),
                insert_after: Rc::from(after.as_ref()),
                ..Action::default()
            },
        );
    }

    pub fn remove(&mut self, at: impl Ranged<'a>) {
        self.replace(at, "");
    }

    pub fn insert_before(&mut self, at: impl Ranged<'a>, text: impl AsRef<str>) {
        self.wrap(at, text, "");
    }

    pub fn insert_after(&mut self, at: impl Ranged<'a>, text: impl AsRef<str>) {
        self.wrap(at, "", text);
    }

    pub fn remove_preceding(&mut self, at: impl Ranged<'a>, size: usize) {
        let begin = i64::from(at.as_range().begin);
        self.remove_at(begin - i64::from(to_u32(size)), begin);
    }

    pub fn remove_leading(&mut self, at: impl Ranged<'a>, size: usize) {
        let begin = i64::from(at.as_range().begin);
        self.remove_at(begin, begin + i64::from(to_u32(size)));
    }

    pub fn remove_trailing(&mut self, at: impl Ranged<'a>, size: usize) {
        let end = i64::from(at.as_range().end);
        self.remove_at(end - i64::from(to_u32(size)), end);
    }

    fn remove_at(&mut self, begin: i64, end: i64) {
        if self.error.is_none() {
            self.combine_at(
                (begin, end),
                Action {
                    replacement: Some(Rc::from("")),
                    ..Action::default()
                },
            );
        }
    }

    pub fn swap(&mut self, first: impl Ranged<'a>, second: impl Ranged<'a>) {
        let (first, second) = (first.as_range(), second.as_range());
        if first.end == second.begin {
            self.insert_before(first, second.source());
            self.remove(second);
        } else if second.end == first.begin {
            self.insert_before(second, first.source());
            self.remove(first);
        } else {
            self.replace(first, second.source());
            self.replace(second, first.source());
        }
    }

    #[must_use]
    pub fn edits(&self) -> Vec<(usize, usize, String)> {
        let mut out = Vec::new();
        self.root.collect(&mut out);
        out.into_iter()
            .map(|((begin, end), text)| {
                (
                    usize::try_from(begin).unwrap_or(0),
                    usize::try_from(end).unwrap_or(0),
                    text.to_string(),
                )
            })
            .collect()
    }

    #[must_use]
    pub fn process(&self) -> String {
        let mut out = String::with_capacity(self.src.text.len());
        let last = self.write_edits(0, &mut out);
        out.push_str(self.src.from(last));
        out
    }

    #[must_use]
    pub fn process_within(&self, range: Range<'_>) -> String {
        let mut out = String::with_capacity(range.source().len());
        let last = self.write_edits(range.begin_pos(), &mut out);
        out.push_str(self.src.slice(last, range.end_pos().max(last)));
        out
    }

    fn write_edits(&self, start: usize, out: &mut String) -> usize {
        let mut last = start;
        for (begin, end, text) in self.edits() {
            out.push_str(self.src.slice(last, begin.max(last)));
            out.push_str(&text);
            last = end;
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{Action, Corrector, RewriteError};
    use crate::source::Source;

    fn source() -> Source {
        Source::new("a.rb", "puts(:hello, :world)".to_owned())
    }

    #[test]
    fn nested_edits_apply_inside_out() {
        let src = source();
        let mut fix = Corrector::new(&src);
        fix.wrap(src.range(5, 11), "[", "]");
        fix.replace(src.range(6, 11), "bye");
        fix.insert_before(src.range(5, 11), "!");
        fix.wrap(src.whole(), "(", ")");
        assert_eq!(fix.process(), "(puts(![:bye], :world))");
        assert_eq!(fix.error(), None);
    }

    #[test]
    fn overlapping_deletions_fuse() {
        let src = source();
        let mut fix = Corrector::new(&src);
        fix.remove(src.range(4, 12));
        fix.remove(src.range(11, 20));
        assert_eq!(fix.process(), "puts");
    }

    #[test]
    fn conflicts_are_reported_and_leave_the_edits() {
        let src = source();
        for (range, error) in [
            ((5, 11), RewriteError::DifferentReplacements),
            ((3, 8), RewriteError::CrossingInsertions),
            ((0, 20), RewriteError::SwallowedInsertions),
        ] {
            let mut fix = Corrector::new(&src);
            fix.replace(src.range(5, 11), "x");
            fix.replace(src.range(range.0, range.1), "y");
            assert_eq!(fix.error(), Some(error));
            assert_eq!(fix.process(), "puts(x, :world)");
        }
    }

    #[test]
    fn merging_in_place_gives_the_same_edits_as_rebuilding_the_tree() {
        let src = source();
        let mut state = 1_u64;
        let mut random = |below: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            usize::try_from(state >> 33).unwrap() % below
        };
        let mut merges = 0;
        for _ in 0..20_000 {
            let mut correctors = [Corrector::new(&src), Corrector::new(&src)];
            for corrector in &mut correctors {
                for _ in 0..random(5) {
                    let begin = random(21);
                    let range = src.range(begin, begin + random(21 - begin));
                    let mut next = corrector.clone();
                    match random(4) {
                        0 => next.remove(range),
                        1 => next.replace(range, "x"),
                        2 => next.insert_before(range, "<"),
                        _ => next.wrap(range, "(", ")"),
                    }
                    if next.error().is_none() {
                        *corrector = next;
                    }
                }
            }
            let [first, second] = correctors;
            let mut merged = first.clone();
            let outcome = merged.merge(&second);
            match first.root.combine(&second.root) {
                Ok(root) => {
                    let rebuilt = Corrector { root, ..first };
                    assert_eq!(outcome, Ok(()));
                    assert_eq!(merged.edits(), rebuilt.edits());
                    merges += 1;
                }
                Err(_) => {
                    assert!(outcome.is_err());
                    assert_eq!(merged.edits(), first.edits());
                }
            }
        }
        assert!(merges > 1000, "{merges}");
    }
    #[test]
    fn an_edit_added_in_place_gives_the_same_edits_as_rebuilding_the_tree() {
        let src = source();
        let mut fast = Corrector::new(&src);
        let mut state = 1_u64;
        for step in 0..50_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let random = |shift: u32, below: i64| i64::from((state >> shift) as u8) % below;
            let begin = random(33, 20);
            let range = (begin, begin + random(41, 21 - begin));
            let text = |bit: u32, text: &str| Rc::from(if random(bit, 3) == 0 { text } else { "" });
            let action = Action {
                insert_before: text(45, "<"),
                replacement: (random(49, 3) == 0).then(|| text(51, "x")),
                insert_after: text(54, ">"),
                ..Action::default()
            };
            let before = fast.clone();
            let slow = before.root.combine(&Rc::new(Action {
                range,
                ..action.clone()
            }));
            fast.combine_at(range, action);
            match slow {
                Ok(root) => {
                    assert_eq!(fast.error(), None);
                    assert_eq!(fast.edits(), Corrector { root, ..before }.edits());
                }
                Err(error) => assert_eq!(fast.error(), Some(error)),
            }
            if fast.error().is_some() || step % 8 == 0 {
                fast = Corrector::new(&src);
            }
        }
    }
}
