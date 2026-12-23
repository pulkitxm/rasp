use std::collections::{HashMap, HashSet};

pub const ALL_RULES: &str = "ktlint";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Directive { at: usize },
    Declaration,
    Expression,
}

pub struct Suppression {
    pub rule: String,
    pub source: Source,
    pub start: usize,
    pub end: usize,
}

type Range = (usize, usize);

const WHOLE_FILE: Range = (0, usize::MAX);

#[derive(Default)]
struct Rule {
    directives: HashSet<Range>,
    declarations: HashSet<Range>,
    expressions: HashMap<usize, Vec<usize>>,
    annotated: Vec<Range>,
    protected: Vec<Range>,
    covers_file: bool,
}

impl Rule {
    fn add(&mut self, suppression: &Suppression) {
        let range = (suppression.start, suppression.end);
        match suppression.source {
            Source::Directive { at } => {
                self.directives.insert((at, suppression.end));
                self.protected.push(range);
                return;
            }
            Source::Declaration => _ = self.declarations.insert(range),
            Source::Expression => self.expressions.entry(range.0).or_default().push(range.1),
        }
        self.annotated.push(range);
    }

    fn index(&mut self, (header, total): Range) {
        self.annotated.sort_unstable();
        let mut last = 0;
        for (_, end) in &mut self.annotated {
            last = last.max(*end);
            *end = last;
        }
        self.protected.sort_unstable();
        let reach = self.protected.iter().fold(header, |reach, (start, end)| {
            if *start <= reach {
                reach.max(*end)
            } else {
                reach
            }
        });
        self.covers_file = !self.protected.is_empty() && reach >= total;
        let mut first = usize::MAX;
        for (_, end) in self.protected.iter_mut().rev() {
            first = first.min(*end);
            *end = first;
        }
    }

    fn has_annotation_around(&self, (start, end): Range) -> bool {
        let after = self.annotated.partition_point(|(first, _)| *first <= start);
        after
            .checked_sub(1)
            .and_then(|at| self.annotated.get(at))
            .is_some_and(|(_, last)| *last >= end)
    }

    fn has_directive_inside(&self, (start, end): Range) -> bool {
        let at = self.protected.partition_point(|(first, _)| *first < start);
        self.protected.get(at).is_some_and(|(_, last)| *last <= end)
    }

    fn has_expression(&self, start: usize, accepts: impl Fn(usize) -> bool) -> bool {
        let ends = self.expressions.get(&start);
        ends.is_some_and(|ends| ends.iter().any(|end| accepts(*end)))
    }
}

type Rules<'a> = HashMap<&'a str, Rule>;

fn rules(suppressions: &[Suppression], body: Range) -> Rules<'_> {
    let mut rules = Rules::new();
    for suppression in suppressions {
        rules
            .entry(suppression.rule.as_str())
            .or_default()
            .add(suppression);
    }
    for rule in rules.values_mut() {
        rule.index(body);
    }
    rules
}

fn is_kept(suppression: &Suppression, after: &Rules) -> bool {
    let range = (suppression.start, suppression.end);
    let is_ktlint = !suppression.rule.starts_with('"');
    let all = after.get(ALL_RULES).filter(|_| is_ktlint);
    [after.get(suppression.rule.as_str()), all]
        .into_iter()
        .flatten()
        .any(|rule| match suppression.source {
            Source::Directive { at } => {
                rule.directives.contains(&(at, range.1)) || rule.has_annotation_around(range)
            }
            Source::Declaration => rule.declarations.contains(&range),
            Source::Expression => rule.has_expression(range.0, |end| end >= range.1),
        })
}

fn is_known(suppression: &Suppression, before: &Rules) -> bool {
    let range = (suppression.start, suppression.end);
    before
        .get(suppression.rule.as_str())
        .is_some_and(|rule| match suppression.source {
            Source::Directive { at } => rule.directives.contains(&(at, range.1)),
            Source::Declaration if range == WHOLE_FILE => {
                rule.declarations.contains(&range) || rule.covers_file
            }
            Source::Declaration => {
                rule.declarations.contains(&range) || rule.has_directive_inside(range)
            }
            Source::Expression => {
                rule.has_expression(range.0, |end| end <= range.1)
                    || rule.has_directive_inside(range)
            }
        })
}

pub fn keeps_suppressions(before: &[Suppression], after: &[Suppression], body: Range) -> bool {
    let (known, kept) = (rules(before, body), rules(after, body));
    before.iter().all(|suppression| is_kept(suppression, &kept))
        && after
            .iter()
            .all(|suppression| is_known(suppression, &known))
}
