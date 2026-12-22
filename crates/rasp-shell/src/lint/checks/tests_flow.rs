use std::collections::HashMap;

pub(super) type Point = usize;

pub(super) struct Graph {
    before: Vec<Vec<Point>>,
    after: Vec<Vec<Point>>,
    weak: Vec<Vec<Point>>,
}

pub(super) struct Order {
    ranges: Vec<Option<(usize, usize)>>,
}

#[derive(Clone, Copy)]
pub(super) struct Function {
    pub(super) entry: Point,
    pub(super) back: Point,
    pub(super) exit: Point,
    pub(super) owner: Option<usize>,
    pub(super) kept: bool,
}

pub(super) struct CallSite {
    pub(super) maybe: bool,
    pub(super) at: Point,
    pub(super) functions: Vec<usize>,
    pub(super) exit: Option<Point>,
}

#[derive(Clone, Copy)]
pub(super) struct Program<'g> {
    pub(super) graph: &'g Graph,
    pub(super) functions: &'g [Function],
    pub(super) calls: &'g [CallSite],
    pub(super) end: Point,
}

pub(super) struct Live<'g> {
    program: Program<'g>,
    seen: Vec<bool>,
    called: Vec<bool>,
    stack: Vec<Point>,
}

impl<'g> Live<'g> {
    pub(super) fn new(program: Program<'g>, starts: &[Point]) -> Self {
        let mut live = Self {
            seen: vec![false; program.graph.after.len()],
            called: vec![false; program.functions.len()],
            stack: Vec::new(),
            program,
        };
        for start in starts {
            live.mark(*start);
        }
        live.spread();
        live
    }

    pub(super) fn reaches(&self, at: Point) -> bool {
        self.seen.get(at).copied().unwrap_or_default()
    }

    fn mark(&mut self, at: Point) {
        if let Some(seen) = self.seen.get_mut(at)
            && !*seen
        {
            *seen = true;
            self.stack.push(at);
        }
    }

    fn spread(&mut self) {
        let mut sites: HashMap<Point, Vec<&'g CallSite>> = HashMap::new();
        for call in self.program.calls {
            sites.entry(call.at).or_default().push(call);
            for function in &call.functions {
                if let Some(function) = self.program.functions.get(*function) {
                    sites.entry(function.back).or_default().push(call);
                    sites.entry(function.exit).or_default().push(call);
                }
            }
        }
        while let Some(at) = self.stack.pop() {
            let calls = sites.get(&at);
            for call in calls.into_iter().flatten() {
                self.call(call);
            }
            if calls.is_none_or(|calls| calls.iter().all(|call| call.at != at || call.maybe)) {
                self.follow(&self.program.graph.after, at);
            }
            self.follow(&self.program.graph.weak, at);
            if self.stack.is_empty() && self.reaches(self.program.end) {
                self.finish();
            }
        }
    }

    fn follow(&mut self, lists: &'g [Vec<Point>], at: Point) {
        for next in lists.get(at).into_iter().flatten() {
            self.mark(*next);
        }
    }

    fn call(&mut self, call: &CallSite) {
        if !self.reaches(call.at) {
            return;
        }
        for index in &call.functions {
            let Some(function) = self.program.functions.get(*index).copied() else {
                continue;
            };
            if let Some(called) = self.called.get_mut(*index) {
                *called = true;
            }
            self.mark(function.entry);
            if self.reaches(function.back) {
                self.follow(&self.program.graph.after, call.at);
            }
            if self.reaches(function.exit)
                && let Some(exit) = call.exit
            {
                self.mark(exit);
            }
        }
    }

    fn finish(&mut self) {
        for function in self.program.functions {
            let defined = function
                .owner
                .is_none_or(|owner| self.called.get(owner).copied().unwrap_or_default());
            if defined && function.kept {
                self.mark(function.entry);
            }
        }
    }
}

impl Order {
    pub(super) fn always_reaches(&self, from: Point, to: Point) -> bool {
        let range = |point: Point| self.ranges.get(point).copied().flatten();
        match (range(from), range(to)) {
            (Some(from), Some(to)) => to.0 <= from.0 && from.1 <= to.1,
            _ => false,
        }
    }
}

fn add(lists: &mut [Vec<Point>], at: Point, value: Point) {
    if let Some(list) = lists.get_mut(at) {
        list.push(value);
    }
}

fn next(lists: &[Vec<Point>], at: Point, turn: usize) -> Option<Point> {
    lists.get(at).and_then(|list| list.get(turn)).copied()
}

impl Graph {
    pub(super) const EXIT: Point = 0;

    pub(super) fn new() -> Self {
        Self {
            before: vec![Vec::new()],
            after: vec![Vec::new()],
            weak: vec![Vec::new()],
        }
    }

    pub(super) fn point(&mut self) -> Point {
        self.before.push(Vec::new());
        self.after.push(Vec::new());
        self.weak.push(Vec::new());
        self.before.len() - 1
    }

    pub(super) fn edge(&mut self, from: Point, to: Point) {
        add(&mut self.before, to, from);
        add(&mut self.after, from, to);
    }

    pub(super) fn enter(&mut self, from: Point, to: Point) {
        add(&mut self.weak, from, to);
    }

    fn postorder(&self) -> Vec<Point> {
        let mut seen = vec![false; self.before.len()];
        let mut order = Vec::new();
        let mut stack = vec![(Self::EXIT, 0)];
        while let Some((at, turn)) = stack.pop() {
            let Some(before) = next(&self.before, at, turn) else {
                order.push(at);
                continue;
            };
            stack.push((at, turn + 1));
            if let Some(seen) = seen.get_mut(before)
                && !*seen
                && before != Self::EXIT
            {
                *seen = true;
                stack.push((before, 0));
            }
        }
        order
    }

    pub(super) fn order(&self) -> Order {
        let order = self.postorder();
        let mut rank = vec![None; self.before.len()];
        for (at, point) in order.iter().enumerate() {
            if let Some(rank) = rank.get_mut(*point) {
                *rank = Some(at);
            }
        }
        let top = order.len().saturating_sub(1);
        let mut above: Vec<Option<usize>> = vec![None; order.len()];
        if let Some(above) = above.get_mut(top) {
            *above = Some(top);
        }
        let mut changed = true;
        while changed {
            changed = false;
            for (at, point) in order.iter().enumerate().rev().skip(1) {
                let found = self
                    .after
                    .get(*point)
                    .into_iter()
                    .flatten()
                    .filter_map(|after| rank.get(*after).copied().flatten())
                    .filter(|after| above.get(*after).copied().flatten().is_some())
                    .reduce(|x, y| meet(&above, x, y));
                if let Some(above) = above.get_mut(at)
                    && *above != found
                {
                    *above = found;
                    changed = true;
                }
            }
        }
        let ranges = ranges(&above);
        Order {
            ranges: rank
                .into_iter()
                .map(|rank| rank.and_then(|rank| ranges.get(rank).copied()))
                .collect(),
        }
    }
}

fn meet(above: &[Option<usize>], mut x: usize, mut y: usize) -> usize {
    let up = |at: usize| above.get(at).copied().flatten().unwrap_or(at);
    while x != y {
        let from = (x, y);
        while x < y {
            x = up(x);
        }
        while y < x {
            y = up(y);
        }
        if from == (x, y) {
            break;
        }
    }
    x
}

fn ranges(above: &[Option<usize>]) -> Vec<(usize, usize)> {
    let mut below = vec![Vec::new(); above.len()];
    for (at, up) in above.iter().enumerate() {
        if let Some(up) = up.filter(|up| *up != at) {
            add(&mut below, up, at);
        }
    }
    let mut found = vec![(0, 0); above.len()];
    let mut clock = 0;
    let mut stack = vec![(above.len().saturating_sub(1), 0)];
    while let Some((at, turn)) = stack.pop() {
        if turn == 0 {
            clock += 1;
            if let Some(range) = found.get_mut(at) {
                range.0 = clock;
            }
        }
        if let Some(child) = next(&below, at, turn) {
            stack.push((at, turn + 1));
            stack.push((child, 0));
        } else if let Some(range) = found.get_mut(at) {
            range.1 = clock;
        }
    }
    found
}
