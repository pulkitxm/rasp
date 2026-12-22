use crate::lint::checkstyle::project::source::{Source, is_space};
use crate::lint::checkstyle::tree::{Kind, Ref};
use std::collections::BTreeSet;

const MEMBERS: [Kind; 5] = [
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::CompactCtorDef,
    Kind::StaticInit,
    Kind::InstanceInit,
];

#[derive(Clone, Copy)]
enum Item {
    Node(Ref),
    Comment(u32, u32),
}

pub fn inside_members(source: &Source<'_, '_>, listed: &[Kind]) -> BTreeSet<u32> {
    let mut places = BTreeSet::new();
    let gaps = gaps(source);
    if gaps.is_empty() {
        return places;
    }
    let is_member = |kind: Kind| MEMBERS.contains(&kind) && listed.contains(&kind);
    let members = source.tree.walk().filter(|at| is_member(source.kind(*at)));
    for member in members.filter(|at| source.has(*at, Kind::Slist)) {
        let last = source.line(source.deep_last(member));
        let from = gaps.partition_point(|gap| *gap < source.line(member));
        let to = gaps.partition_point(|gap| *gap < last);
        if let Some(gaps) = gaps.get(from..to) {
            find(source, member, gaps, &mut places);
        }
    }
    places
}

fn gaps(source: &Source<'_, '_>) -> Vec<u32> {
    let mut gaps = Vec::new();
    let mut blank = 0;
    for (line, text) in source.lines() {
        blank = if text.chars().all(is_space) {
            blank + 1
        } else {
            0
        };
        if blank == 2 {
            gaps.push(line);
        }
    }
    gaps
}

fn find(source: &Source<'_, '_>, member: Ref, gaps: &[u32], places: &mut BTreeSet<u32>) {
    let mut open = vec![(member, gaps)];
    while let Some((node, mut gaps)) = open.pop() {
        let items = items(source, node);
        let mut taken = 0;
        while let Some(gap) = gaps.first() {
            while items
                .get(taken)
                .is_some_and(|item| is_above(source, *item, taken == 0, *gap))
            {
                taken += 1;
            }
            let below = items.get(taken).copied();
            let count = gaps.partition_point(|gap| {
                below.is_none_or(|item| !is_above(source, item, taken == 0, *gap))
            });
            let (own, rest) = gaps.split_at(count);
            gaps = rest;
            match taken.checked_sub(1).and_then(|last| items.get(last)) {
                None => _ = places.insert(source.start(node)),
                Some(Item::Node(at)) => open.extend(inner(source, *at, own)),
                Some(Item::Comment(start, end)) => {
                    let places_in = own.iter().map(|gap| in_comment(source, *start, *end, *gap));
                    places.extend(places_in);
                }
            }
        }
    }
}

fn is_above(source: &Source<'_, '_>, item: Item, is_first: bool, gap: u32) -> bool {
    match item {
        Item::Comment(start, _) => source.file.line(start) < gap,
        Item::Node(at) => {
            source.line(at) < gap
                || !is_first
                    && chain(source, at)
                        .and_then(|dot| items(source, dot).first().copied())
                        .is_some_and(|item| is_above(source, item, true, gap))
        }
    }
}

fn inner<'g>(
    source: &Source<'_, '_>,
    at: Ref,
    gaps: &'g [u32],
) -> impl Iterator<Item = (Ref, &'g [u32])> {
    let line = source.line(at);
    let (before, after) = gaps.split_at(gaps.partition_point(|gap| *gap <= line));
    let dot = chain(source, at).unwrap_or(at);
    let all = [(dot, before), (at, after)];
    all.into_iter().filter(|(_, gaps)| !gaps.is_empty())
}

fn chain(source: &Source<'_, '_>, at: Ref) -> Option<Ref> {
    if source.kind(at) != Kind::Expr {
        return None;
    }
    let first = |at: Ref, kind: Kind| match items(source, at).first() {
        Some(Item::Node(child)) if source.kind(*child) == kind => Some(*child),
        _ => None,
    };
    first(first(at, Kind::MethodCall)?, Kind::Dot)
}

fn items(source: &Source<'_, '_>, node: Ref) -> Vec<Item> {
    let mut items = Vec::new();
    for child in source.children(node) {
        let start = source.start(child);
        if start < source.end(child) {
            items.extend(comments_before(source, start));
        }
        items.push(Item::Node(child));
    }
    items
}

fn comments_before(source: &Source<'_, '_>, at: u32) -> impl Iterator<Item = Item> {
    let comments = &source.file.lexed.comments;
    let from = match comments.is_empty() {
        true => 0,
        false => source.file.previous(at).map_or(0, |token| token.end),
    };
    let first = comments.partition_point(|comment| comment.start < from);
    let last = comments.partition_point(|comment| comment.start < at);
    let comments = comments.get(first..last).unwrap_or_default();
    comments
        .iter()
        .map(|comment| Item::Comment(comment.start, comment.end))
}

fn in_comment(source: &Source<'_, '_>, start: u32, end: u32, gap: u32) -> u32 {
    let is_block = source.file.text(start, end).starts_with("/*");
    let last = source.file.line(end);
    if !is_block || last > gap {
        start + 2
    } else if last == source.file.line(start) {
        end - 3
    } else {
        end - 2
    }
}
