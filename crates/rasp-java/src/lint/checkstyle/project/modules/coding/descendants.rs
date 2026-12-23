use std::collections::HashMap;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

const COMMENTS: [Kind; 4] = [
    Kind::BlockCommentEnd,
    Kind::BlockCommentBegin,
    Kind::SingleLineComment,
    Kind::CommentContent,
];

const UNBOUNDED: usize = 2_147_483_647;

#[derive(Clone, Copy)]
struct Depths {
    minimum: usize,
    maximum: usize,
}

pub(super) fn descendant_token(options: &mut Options<'_>) -> Check {
    let owners = options.any_kinds("tokens", "");
    let limited = options.any_kinds("limitedTokens", "");
    let maximum = options.number("maximumNumber", UNBOUNDED);
    let minimum = options.number("minimumNumber", 0);
    let is_sum = options.flag("sumTokenCounts", false);
    let depths = Depths {
        minimum: options.number("minimumDepth", 0),
        maximum: options.number("maximumDepth", UNBOUNDED),
    };
    let above = options.text("maximumMessage", "").to_owned();
    let below = options.text("minimumMessage", "").to_owned();
    let kinds = limited.all().to_vec();
    let is_repeat = |(index, kind)| kinds.iter().take(index).any(|other| other == kind);
    if kinds.iter().enumerate().any(is_repeat) {
        options.refuse("limitedTokens");
    }
    for kind in COMMENTS {
        if owners.has(kind) || limited.has(kind) {
            options.refuse("tokens");
        }
    }
    Box::new(move |source, found| {
        let order = Order::new(source, &kinds);
        for (index, place) in order.places.iter().enumerate() {
            let kind = source.kind(place.at);
            if !owners.has(kind) {
                continue;
            }
            let name = kind.name();
            let counts = kinds.iter().map(|kind| {
                let count = order.count(*kind, index, depths);
                (format!("{count} `{}`", kind.name()), count)
            });
            let counts: Vec<(String, usize)> = if is_sum {
                let sum = counts.map(|(_, count)| count).sum();
                vec![(format!("{sum} limited tokens"), sum)]
            } else {
                counts.collect()
            };
            for (counted, count) in counts {
                if count < minimum {
                    let message = or(&below, format!("{counted} under `{name}` are too few"));
                    found.node(source, place.at, message);
                }
                if count > maximum {
                    let message = or(&above, format!("{counted} under `{name}` are too many"));
                    found.node(source, place.at, message);
                }
            }
        }
    })
}

fn or(given: &str, own: String) -> String {
    if given.is_empty() {
        own
    } else {
        given.to_owned()
    }
}

struct Place {
    at: Ref,
    depth: usize,
    end: usize,
}

struct Order {
    places: Vec<Place>,
    all: HashMap<Kind, Vec<usize>>,
    by_depth: HashMap<(Kind, usize), Vec<usize>>,
    deepest: usize,
}

impl Order {
    fn new(source: &Source<'_, '_>, kinds: &[Kind]) -> Self {
        let mut order = Self {
            places: Vec::new(),
            all: HashMap::new(),
            by_depth: HashMap::new(),
            deepest: 0,
        };
        let mut rest = vec![(source.tree.root(), 0)];
        let mut open: Vec<usize> = Vec::new();
        while let Some((at, depth)) = rest.pop() {
            let index = order.places.len();
            for closed in open.drain(depth.min(open.len())..) {
                if let Some(place) = order.places.get_mut(closed) {
                    place.end = index;
                }
            }
            open.push(index);
            order.places.push(Place { at, depth, end: 0 });
            order.deepest = order.deepest.max(depth);
            let kind = source.kind(at);
            if kinds.contains(&kind) {
                order.all.entry(kind).or_default().push(index);
                let same = order.by_depth.entry((kind, depth)).or_default();
                same.push(index);
            }
            let first = rest.len();
            rest.extend(source.children(at).map(|child| (child, depth + 1)));
            if let Some(added) = rest.get_mut(first..) {
                added.reverse();
            }
        }
        let last = order.places.len();
        for closed in open {
            if let Some(place) = order.places.get_mut(closed) {
                place.end = last;
            }
        }
        order
    }

    fn count(&self, kind: Kind, owner: usize, depths: Depths) -> usize {
        let Some(place) = self.places.get(owner) else {
            return 0;
        };
        let within = |all: Option<&Vec<usize>>| {
            all.map_or(0, |all| {
                let first = all.partition_point(|index| *index < owner);
                all.partition_point(|index| *index < place.end) - first
            })
        };
        let at_depth = |depth| within(self.by_depth.get(&(kind, place.depth + depth)));
        let deepest = self.deepest - place.depth;
        if depths.maximum < deepest {
            return (depths.minimum..=depths.maximum).map(at_depth).sum();
        }
        let too_near: usize = (0..depths.minimum.min(deepest + 1)).map(at_depth).sum();
        within(self.all.get(&kind)) - too_near
    }
}
