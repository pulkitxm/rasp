use std::mem::swap;
use std::ops::Range;

use crate::{prefix, suffix};

const SMALL_SIDE: usize = 64;
const LARGE_SIDE: usize = 512;
const MAX_EXACT_WORK: usize = 64_000_000;
const MIN_ANCHOR: usize = 96;
const LONG_ANCHOR: usize = 8 * MIN_ANCHOR;
const MAX_SKIPPED: usize = 4;
const MIN_COST: usize = 256;
const MIN_SNAKE: u32 = 20;
const PROGRESS_FACTOR: usize = 4;

struct Part {
    old: Range<usize>,
    new: Range<usize>,
    is_exact: bool,
}

struct Split {
    old: usize,
    new: usize,
    is_exact_before: bool,
    is_exact_after: bool,
}

#[derive(Clone, Copy)]
struct Point {
    progress: usize,
    old: usize,
    new: usize,
}

#[derive(Default)]
struct Paths {
    reached: Vec<u32>,
    before: Vec<u32>,
}

struct Search<'a> {
    old: &'a [u32],
    new: &'a [u32],
    old_from_end: Vec<u32>,
    new_from_end: Vec<u32>,
    forward: Paths,
    backward: Paths,
}

pub(crate) fn common(old: &[u32], new: &[u32]) -> usize {
    let mut search = Search {
        old,
        new,
        old_from_end: old.iter().rev().copied().collect(),
        new_from_end: new.iter().rev().copied().collect(),
        forward: Paths::default(),
        backward: Paths::default(),
    };
    let mut parts = vec![Part {
        old: 0..old.len(),
        new: 0..new.len(),
        is_exact: false,
    }];
    let mut common = 0;
    while let Some(part) = parts.pop() {
        common += search.part(part, &mut parts);
    }
    common
}

impl Search<'_> {
    fn part(&mut self, mut part: Part, parts: &mut Vec<Part>) -> usize {
        let start = prefix(&self.old[part.old.clone()], &self.new[part.new.clone()]);
        part.old.start += start;
        part.new.start += start;
        let end = suffix(&self.old[part.old.clone()], &self.new[part.new.clone()]);
        part.old.end -= end;
        part.new.end -= end;
        let mut common = start + end;
        while let Some((skipped, long)) =
            anchor(&self.old[part.old.clone()], &self.new[part.new.clone()])
        {
            if part.old.len() > part.new.len() {
                part.old.start += skipped;
            } else {
                part.new.start += skipped;
            }
            part.old.start += long;
            part.new.start += long;
            common += long;
        }
        let (old, new) = (&self.old[part.old.clone()], &self.new[part.new.clone()]);
        if old.is_empty() || new.is_empty() {
            return common;
        }
        let (small, large) = by_size(old, new);
        if small.len() <= SMALL_SIDE
            && large.len() >= LARGE_SIDE
            && small.len().saturating_mul(large.len()) <= MAX_EXACT_WORK
        {
            return common + longest_common(small, large);
        }
        if let Some(split) = self.split(&part) {
            parts.push(Part {
                old: split.old..part.old.end,
                new: split.new..part.new.end,
                is_exact: split.is_exact_after,
            });
            parts.push(Part {
                old: part.old.start..split.old,
                new: part.new.start..split.new,
                is_exact: split.is_exact_before,
            });
        }
        common
    }

    fn split(&mut self, part: &Part) -> Option<Split> {
        let (old, new) = (&self.old[part.old.clone()], &self.new[part.new.clone()]);
        let from_end = |all: usize, range: &Range<usize>| all - range.end..all - range.start;
        let old_from_end = &self.old_from_end[from_end(self.old.len(), &part.old)];
        let new_from_end = &self.new_from_end[from_end(self.new.len(), &part.new)];
        let (width, height) = (old.len(), new.len());
        let ahead = |point: Point, is_exact_after| Split {
            old: part.old.start + point.old,
            new: part.new.start + point.new,
            is_exact_before: true,
            is_exact_after,
        };
        let behind = |point: Point, is_exact_before| Split {
            old: part.old.end - point.old,
            new: part.new.end - point.new,
            is_exact_before,
            is_exact_after: true,
        };
        let max_cost = (width + height).isqrt().max(MIN_COST);
        let difference = width as isize - height as isize;
        let is_odd = difference % 2 != 0;
        self.forward.reached.clear();
        self.backward.reached.clear();
        for cost in 0..=(width + height).div_ceil(2) {
            self.forward.advance(cost, old, new);
            if is_odd {
                let sum = (difference - 1) / 2 + cost as isize;
                if let Some(index) = self.forward.meeting(&self.backward, sum, width) {
                    let start = self.forward.start(index);
                    return Some(ahead(Point::new(cost, index, start), true));
                }
            }
            self.backward.advance(cost, old_from_end, new_from_end);
            if !is_odd {
                let sum = difference / 2 + cost as isize;
                if let Some(index) = self.backward.meeting(&self.forward, sum, width) {
                    let end = self.backward.reached[index];
                    return Some(behind(Point::new(cost, index, end), true));
                }
            }
            if part.is_exact {
                continue;
            }
            if cost > MIN_COST {
                let forward = self.forward.long_snake(cost, width, height, true);
                let backward = self.backward.long_snake(cost, width, height, false);
                if let Some(point) = further(forward, backward) {
                    return Some(behind(point, false));
                } else if let Some(point) = forward {
                    return Some(ahead(point, false));
                }
            }
            if cost >= max_cost {
                let forward = self.forward.furthest(cost, width, height);
                let backward = self.backward.furthest(cost, width, height);
                return if let Some(point) = further(backward, forward) {
                    Some(ahead(point, false))
                } else {
                    backward.map(|point| behind(point, false))
                };
            }
        }
        None
    }
}

impl Point {
    fn new(cost: usize, index: usize, old: u32) -> Self {
        let old = old as usize;
        let new = old + cost - 2 * index;
        Self {
            progress: old + new,
            old,
            new,
        }
    }

    fn is_inside(&self, width: usize, height: usize) -> bool {
        (self.old, self.new) != (0, 0) && (self.old, self.new) != (width, height)
    }
}

fn further(than: Option<Point>, point: Option<Point>) -> Option<Point> {
    point.filter(|point| than.is_none_or(|than| point.progress > than.progress))
}

impl Paths {
    fn advance(&mut self, cost: usize, old: &[u32], new: &[u32]) {
        swap(&mut self.reached, &mut self.before);
        self.before.resize(cost, 0);
        self.before.push(0);
        self.reached.resize(cost + 1, 0);
        let mut low = 0;
        let mut shift = cost;
        for (reached, high) in self.reached.iter_mut().zip(&self.before) {
            let mut at = low.max(*high) as usize;
            while let (Some(line), Some(other)) = (old.get(at), new.get(at.wrapping_add(shift)))
                && line == other
            {
                at += 1;
            }
            *reached = at as u32;
            low = *high + 1;
            shift = shift.wrapping_sub(2);
        }
    }

    fn start(&self, index: usize) -> u32 {
        let low = index.checked_sub(1).map_or(0, |low| self.before[low] + 1);
        low.max(self.before[index])
    }

    fn meeting(&self, others: &Self, sum: isize, width: usize) -> Option<usize> {
        let others = &others.reached;
        let first = (sum + 1).saturating_sub_unsigned(others.len()).max(0) as usize;
        let end = (sum + 1).clamp(0, self.reached.len() as isize) as usize;
        if first >= end {
            return None;
        }
        let sum = sum as usize;
        let paths = &self.reached[first..end];
        let others = &others[sum + 1 - end..=sum - first];
        let meets = |(path, other): (&u32, &u32)| (path + other) as usize >= width;
        let any = paths
            .iter()
            .zip(others.iter().rev())
            .fold(false, |any, pair| any | meets(pair));
        let last = any.then(|| paths.iter().zip(others.iter().rev()).rposition(meets));
        last.flatten().map(|index| first + index)
    }

    fn long_snake(
        &self,
        cost: usize,
        width: usize,
        height: usize,
        at_start: bool,
    ) -> Option<Point> {
        let paths = self.reached.iter().enumerate().rev();
        let points = paths.filter_map(|(index, reached)| {
            let start = self.start(index);
            if reached - start < MIN_SNAKE {
                return None;
            }
            let end = Point::new(cost, index, *reached);
            let progress = end.progress.saturating_sub((2 * index).abs_diff(cost));
            let point = if at_start {
                Point::new(cost, index, start)
            } else {
                end
            };
            (end.old < width
                && end.new < height
                && progress > PROGRESS_FACTOR * cost
                && point.is_inside(width, height))
            .then_some(Point { progress, ..point })
        });
        points.fold(None, |best, point| further(best, Some(point)).or(best))
    }

    fn furthest(&self, cost: usize, width: usize, height: usize) -> Option<Point> {
        let paths = self.reached.iter().enumerate().rev();
        let points = paths.filter_map(|(index, reached)| {
            let least = (2 * index).saturating_sub(cost);
            let most = width.min((height + 2 * index).checked_sub(cost)?);
            let old = (least <= most).then(|| (*reached as usize).clamp(least, most))?;
            let point = Point::new(cost, index, old as u32);
            point.is_inside(width, height).then_some(point)
        });
        points.fold(None, |best, point| further(best, Some(point)).or(best))
    }
}

fn by_size<'a>(old: &'a [u32], new: &'a [u32]) -> (&'a [u32], &'a [u32]) {
    if old.len() <= new.len() {
        (old, new)
    } else {
        (new, old)
    }
}

fn anchor(old: &[u32], new: &[u32]) -> Option<(usize, usize)> {
    let (small, large) = by_size(old, new);
    if small.len() <= MIN_ANCHOR || large.len() < small.len() * 2 {
        return None;
    }
    let mut best = None;
    for skipped in 1..=MAX_SKIPPED {
        let long = prefix(small, &large[skipped..]);
        if long >= LONG_ANCHOR {
            return Some((skipped, long));
        }
        if long >= MIN_ANCHOR && best.is_none_or(|(_, longest)| long > longest) {
            best = Some((skipped, long));
        }
    }
    best
}

fn longest_common(small: &[u32], large: &[u32]) -> usize {
    let mut free = u64::MAX;
    for line in large {
        let equal = small
            .iter()
            .rev()
            .fold(0, |bits, other| (bits << 1) | u64::from(line == other));
        let hits = free & equal;
        free = free.wrapping_add(hits) | (free - hits);
    }
    let unused = u64::MAX.checked_shl(small.len() as u32).unwrap_or(0);
    (!(free | unused)).count_ones() as usize
}
