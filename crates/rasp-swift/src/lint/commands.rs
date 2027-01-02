use std::cmp::Reverse;
use std::collections::BinaryHeap;

use rustc_hash::{FxHashMap, FxHashSet};

use super::file::{File, Location};
use super::options::Severity;
use super::report::Violation;
use super::rules::{SUPERFLUOUS_DISABLE_COMMAND, is_known};
use crate::syntax::TriviaPiece;

pub const ALL: &str = "all";
const PREFIX: &str = "swiftlint:";
const COMMENT_DELIMITER: &str = " - ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Enable,
    Disable,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Previous,
    This,
    Next,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command<'a> {
    pub action: Action,
    pub rules: Vec<&'a str>,
    pub line: usize,
    pub range: Option<(usize, usize)>,
    pub modifier: Option<Modifier>,
    pub follows_word: bool,
}

impl<'a> Command<'a> {
    pub fn all(file: &File<'a>) -> Vec<Self> {
        file.comments
            .iter()
            .filter_map(|comment| {
                let TriviaPiece::LineComment(text) = comment.piece else {
                    return None;
                };
                let (before, command) = text.split_once(PREFIX)?;
                let end = file.location(comment.end());
                let range = (
                    file.location(comment.start + before.len()).character?,
                    end.character?,
                );
                let follows_word = before
                    .ends_with(|character: char| !character.is_whitespace() && character != '/');
                Some(Self {
                    follows_word,
                    ..Self::parse(command, end.line, range)
                })
            })
            .collect()
    }

    fn parse(text: &'a str, line: usize, range: (usize, usize)) -> Self {
        let text = text.trim_start();
        let (head, tail) = text.split_once(' ').unwrap_or((text, ""));
        let mut parts = head.split(':');
        let action = match parts.next() {
            Some("enable") => Action::Enable,
            Some("disable") => Action::Disable,
            _ => Action::Invalid,
        };
        let modifier = parts.next().map(|name| match (name, parts.next()) {
            ("previous", None) => Modifier::Previous,
            ("this", None) => Modifier::This,
            ("next", None) => Modifier::Next,
            _ => Modifier::Invalid,
        });
        let names = tail
            .split_once(COMMENT_DELIMITER)
            .map_or(tail, |(names, _)| names);
        Self {
            action,
            rules: names.split_whitespace().collect(),
            line,
            range: Some(range),
            modifier,
            follows_word: false,
        }
    }

    fn expand(&self) -> Vec<Self> {
        let line = match self.modifier {
            None => return vec![self.clone()],
            Some(Modifier::Previous) => self.line.saturating_sub(1),
            Some(Modifier::This) => self.line,
            Some(Modifier::Next) => self.line + 1,
            Some(Modifier::Invalid) => return Vec::new(),
        };
        let inverse = match self.action {
            Action::Enable => Action::Disable,
            Action::Disable => Action::Enable,
            Action::Invalid => Action::Invalid,
        };
        let command = |action, range| Self {
            action,
            rules: self.rules.clone(),
            line,
            range,
            modifier: None,
            follows_word: self.follows_word,
        };
        vec![
            command(self.action, None),
            command(inverse, Some((usize::MAX, usize::MAX))),
        ]
    }

    fn start(&self) -> Location {
        Location {
            line: self.line,
            character: self.range.map(|(_, end)| end),
        }
    }

    fn end_of_previous_region(&self) -> Location {
        match self.range {
            Some((_, end)) => Location {
                line: self.line,
                character: Some(end - 1),
            },
            None => Location {
                line: self.line.saturating_sub(1),
                character: Some(usize::MAX),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region<'a> {
    pub start: Location,
    pub end: Location,
    pub disabled: FxHashSet<&'a str>,
}

const END: Location = Location {
    line: usize::MAX,
    character: Some(usize::MAX),
};

impl<'a> Region<'a> {
    pub fn contains(&self, location: Location) -> bool {
        self.start <= location && self.end >= location
    }

    fn reported_start(&self) -> Location {
        Location {
            line: self.start.line,
            character: self
                .start
                .character
                .filter(|character| *character < usize::MAX),
        }
    }

    pub fn disables(&self, identifiers: &[&str]) -> bool {
        self.disabled.contains(ALL)
            || identifiers
                .iter()
                .any(|identifier| self.disabled.contains(identifier))
    }

    fn of<'c>(commands: impl Iterator<Item = &'c Command<'a>>) -> Vec<Self>
    where
        'a: 'c,
    {
        let commands: Vec<_> = commands.collect();
        let mut regions: Vec<Self> = Vec::new();
        let mut known: FxHashMap<(Location, Location), usize> = FxHashMap::default();
        let mut disabled = FxHashSet::default();
        for (index, command) in commands.iter().enumerate() {
            match command.action {
                Action::Disable => disabled.extend(command.rules.iter().copied()),
                Action::Enable => disabled.retain(|rule| !command.rules.contains(rule)),
                Action::Invalid => {}
            }
            let start = command.start();
            let end = commands
                .get(index + 1)
                .map_or(END, |next| next.end_of_previous_region());
            if start >= end {
                continue;
            }
            let place = *known.entry((start, end)).or_insert(regions.len());
            if let Some(region) = regions.get_mut(place) {
                region.disabled.extend(disabled.iter().copied());
            } else {
                regions.push(Self {
                    start,
                    end,
                    disabled: disabled.clone(),
                });
            }
        }
        regions
    }
}

struct FirstRegions {
    steps: Vec<((Location, bool), Option<usize>)>,
}

impl FirstRegions {
    fn of(regions: &[&Region<'_>]) -> Self {
        let ends: Vec<_> = regions.iter().map(|region| (region.end, true)).collect();
        let mut starts: Vec<_> = regions
            .iter()
            .enumerate()
            .map(|(index, region)| ((region.start, false), index))
            .collect();
        starts.sort_unstable();
        let mut places: Vec<_> = starts.iter().map(|(start, _)| *start).collect();
        places.extend(&ends);
        places.sort_unstable();
        places.dedup();
        let mut starts = starts.into_iter().peekable();
        let mut open = BinaryHeap::new();
        let step = |place| {
            while let Some((_, index)) = starts.next_if(|(start, _)| *start <= place) {
                open.push(Reverse(index));
            }
            while let Some(Reverse(first)) = open.peek().copied() {
                if ends.get(first).is_some_and(|end| *end > place) {
                    return (place, Some(first));
                }
                _ = open.pop();
            }
            (place, None)
        };
        Self {
            steps: places.into_iter().map(step).collect(),
        }
    }

    fn at(&self, location: Location) -> Option<usize> {
        let next = self
            .steps
            .partition_point(|(place, _)| *place <= (location, false));
        self.steps.get(next.checked_sub(1)?)?.1
    }
}

pub struct Commands<'a> {
    expanded: Vec<Command<'a>>,
    regions: Vec<Region<'a>>,
    first_regions: FirstRegions,
}

impl<'a> Commands<'a> {
    pub fn new(file: &File<'a>) -> Self {
        let expanded: Vec<_> = Command::all(file)
            .iter()
            .flat_map(Command::expand)
            .collect();
        let regions = Region::of(expanded.iter());
        Self {
            expanded,
            first_regions: FirstRegions::of(&regions.iter().collect::<Vec<_>>()),
            regions,
        }
    }

    pub fn is_enabled(&self, identifiers: &[&str], location: Location) -> bool {
        self.first_regions
            .at(location)
            .and_then(|index| self.regions.get(index))
            .is_none_or(|region| !region.disables(identifiers))
    }

    pub fn superfluous(
        &self,
        identifiers: &[&str],
        violations: &[Violation],
        severity: Severity,
    ) -> Vec<Violation> {
        if self.regions.is_empty() {
            return Vec::new();
        }
        let disabling: Vec<_> = self
            .regions
            .iter()
            .filter(|region| region.disables(&[SUPERFLUOUS_DISABLE_COMMAND]))
            .collect();
        let disabling = FirstRegions::of(&disabling);
        let mut places: Vec<_> = violations
            .iter()
            .map(|violation| violation.location)
            .collect();
        places.sort_unstable();
        let relevant = Region::of(self.expanded.iter().filter(|command| {
            command
                .rules
                .iter()
                .any(|rule| *rule == ALL || identifiers.contains(rule))
        }));
        let mut found = Vec::new();
        for (rule, region) in per_identifier(&relevant) {
            let is_ours = identifiers.contains(&rule);
            let is_allowed = disabling.at(region.start).is_some();
            let is_used = places
                .get(places.partition_point(|place| *place < region.start))
                .is_some_and(|place| region.contains(*place));
            if is_ours && !is_allowed && !is_used {
                found.push(Violation {
                    rule: SUPERFLUOUS_DISABLE_COMMAND.into(),
                    severity,
                    location: region.reported_start(),
                    reason: format!(
                        "SwiftLint rule '{rule}' did not trigger a violation in the disabled region; remove the disable command"
                    ),
                });
            }
        }
        found
    }

    pub fn unknown_rules(&self, custom_rules: &[&str], severity: Severity) -> Vec<Violation> {
        self.regions
            .iter()
            .filter(|region| !region.disables(&[SUPERFLUOUS_DISABLE_COMMAND]))
            .flat_map(|region| {
                region
                    .disabled
                    .iter()
                    .filter(|rule| !is_known(rule) && !custom_rules.contains(rule))
                    .map(|rule| Violation {
                        rule: SUPERFLUOUS_DISABLE_COMMAND.into(),
                        severity,
                        location: region.reported_start(),
                        reason: format!(
                            "'{rule}' is not a valid SwiftLint rule; remove it from the disable command"
                        ),
                    })
            })
            .collect()
    }
}

fn per_identifier<'a>(regions: &[Region<'a>]) -> Vec<(&'a str, Region<'a>)> {
    let mut converted = Vec::new();
    let mut open: Vec<(&'a str, Location)> = Vec::new();
    let mut previous_end = END;
    for region in regions {
        open.retain(|(rule, start)| {
            let continues = region.disabled.contains(rule);
            if !continues {
                converted.push((*rule, *start, previous_end));
            }
            continues
        });
        for rule in &region.disabled {
            if !open.iter().any(|(name, _)| name == rule) {
                open.push((rule, region.start));
            }
        }
        previous_end = region.end;
    }
    converted.extend(open.into_iter().map(|(rule, start)| (rule, start, END)));
    converted
        .into_iter()
        .map(|(rule, start, end)| {
            let region = Region {
                start,
                end,
                disabled: std::iter::once(rule).collect(),
            };
            (rule, region)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::{END, FirstRegions, Location, Region};
    use crate::lint::tests::findings;

    #[test]
    fn many_commands_take_little_time() {
        let text = |count| {
            (0..count).fold(String::new(), |mut text, number| {
                let (command, call) = if number % 2 == 0 {
                    ("// swiftlint:disable:next force_cast", "")
                } else {
                    ("", " // swiftlint:disable:this force_cast")
                };
                writeln!(text, "{command}\nlet a{number} = b as! C{call}").unwrap();
                text
            })
        };
        crate::growth::in_a_straight_line("commands", 24_000, text, |text| {
            assert!(findings("force_cast", "{}", text).is_empty());
            let rules = "force_cast, superfluous_disable_command, blanket_disable_command";
            let config = format!("only_rules: [{rules}]\n");
            let config = crate::lint::Configuration::from_yaml(&config).unwrap();
            let found = crate::lint::lint(std::path::Path::new("a.swift"), text, &config);
            assert_eq!(found, Ok(Vec::new()));
        });
    }

    #[test]
    fn the_first_region_with_a_place_counts() {
        let place = |line: usize, character: usize| Location {
            line,
            character: (character > 0).then_some(character),
        };
        let places: Vec<Location> = (0..7)
            .flat_map(|line| (0..4).map(move |character| place(line, character)))
            .chain([END])
            .collect();
        let mut seed = 7_usize;
        let mut next = |limit: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % limit
        };
        for _ in 0..500 {
            let count = next(6);
            let regions: Vec<Region<'_>> = (0..count)
                .map(|_| {
                    let (one, other) = (places[next(29)], places[next(29)]);
                    Region {
                        start: one.min(other),
                        end: one.max(other),
                        disabled: rustc_hash::FxHashSet::default(),
                    }
                })
                .collect();
            let first = FirstRegions::of(&regions.iter().collect::<Vec<_>>());
            for at in &places {
                let expected = regions.iter().position(|region| region.contains(*at));
                assert_eq!(first.at(*at), expected, "{at:?} {regions:?}");
            }
        }
    }
}
