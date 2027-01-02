use std::ops::Range;

use super::code;
use super::manifests;

const FOR_OTHERS: [&str; 6] = [
    "afterProject",
    "allprojects",
    "beforeProject",
    "childProjects",
    "configure",
    "subprojects",
];

const CHOOSES: [&str; 6] = [
    "filter",
    "filterNot",
    "find",
    "findAll",
    "first",
    "matching",
];

const OF_ITSELF: [&str; 4] = ["buildscript", "project", "rootProject", "this"];

const GOES_ON: [char; 9] = ['.', ',', '=', '+', '-', '&', '|', '?', ':'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aim {
    Nobody,
    Blocks,
    Everything,
}

#[derive(Debug, Default)]
struct Block {
    from: usize,
    chooses: bool,
    depth: usize,
    start: Option<usize>,
    head: String,
    inner: Vec<Range<usize>>,
    is_broken: bool,
}

const fn is_of_a_name(sign: char) -> bool {
    sign.is_ascii_alphanumeric() || sign == '_'
}

fn last_name(text: &str) -> &str {
    let text = text.trim_end();
    let start = text.trim_end_matches(is_of_a_name).len();
    text.get(start..).unwrap_or_default()
}

fn words(head: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    let mut end = 0;
    head.split_inclusive(|sign| !is_of_a_name(sign))
        .filter_map(move |piece| {
            let word = piece.trim_end_matches(|sign| !is_of_a_name(sign));
            let at = end;
            end += piece.len();
            let (before, rest) = head.split_at_checked(at)?;
            Some((before, word, rest.get(word.len()..)?))
        })
        .filter(|(_, word, _)| !word.is_empty())
}

fn may_call(rest: &str, own: &str) -> bool {
    let rest = rest.trim_start();
    let Some(inner) = rest
        .strip_prefix('(')
        .or_else(|| rest.starts_with(['"', '\'']).then_some(rest))
    else {
        return false;
    };
    let first = inner.split([',', ')']).next().unwrap_or_default().trim();
    let path = first.strip_prefix("path").map(str::trim_start);
    let path = path.and_then(|rest| rest.strip_prefix([':', '=']));
    let first = path.unwrap_or(first).trim();
    let name = ['"', '\''].into_iter().find_map(|quote| {
        let name = first.strip_prefix(quote)?.strip_suffix(quote)?;
        (!name.contains([quote, '$', '\\'])).then_some(name)
    });
    let Some(name) = name.filter(|_| !own.is_empty()) else {
        return true;
    };
    name.strip_prefix(':').map_or_else(
        || {
            own.strip_suffix(name)
                .is_some_and(|above| above.is_empty() || above.ends_with(':'))
        },
        |name| name == own,
    )
}

fn aim(head: &str, own: &str) -> Aim {
    let mut found = Aim::Nobody;
    for (before, word, rest) in words(head) {
        let is_for_others = FOR_OTHERS.contains(&word)
            || ["findProject", "project"].contains(&word) && may_call(rest, own);
        if is_for_others {
            return Aim::Blocks;
        }
        if word == "dependencies"
            && let Some(owner) = before.trim_end().strip_suffix('.')
        {
            let owner = last_name(owner.trim_end_matches('?'));
            if !owner.is_empty() && !OF_ITSELF.contains(&owner) {
                found = Aim::Everything;
            }
        }
    }
    found
}

impl Block {
    fn end(&mut self, at: usize, own: &str, found: &mut Vec<Range<usize>>) {
        let head = std::mem::take(&mut self.head);
        let inner = std::mem::take(&mut self.inner);
        let start = self.start.take();
        self.depth = 0;
        self.is_broken = false;
        match aim(&head, own) {
            Aim::Nobody => {}
            Aim::Blocks => found.extend(inner),
            Aim::Everything => found.extend(start.map(|start| start..at)),
        }
    }

    fn goes_on(&self, next: char) -> bool {
        matches!(next, '.' | '?' | '{') || self.head.trim_end().ends_with(GOES_ON)
    }
}

fn ranges(text: &str, own: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut above: Vec<Block> = Vec::new();
    let mut block = Block::default();
    for (at, sign) in text.char_indices() {
        if sign == '\n' && block.depth == 0 {
            block.is_broken = true;
        }
        if sign.is_whitespace() {
            block.head.push(' ');
            continue;
        }
        if std::mem::take(&mut block.is_broken) && !block.goes_on(sign) {
            block.end(at, own, &mut found);
        }
        _ = block.start.get_or_insert(at);
        match sign {
            '{' => {
                let inner = Block {
                    from: at + 1,
                    chooses: CHOOSES.contains(&last_name(&block.head)),
                    ..Block::default()
                };
                above.push(std::mem::replace(&mut block, inner));
            }
            '}' => {
                block.end(at, own, &mut found);
                if let Some(outer) = above.pop() {
                    let inner = std::mem::replace(&mut block, outer);
                    block.head.push(' ');
                    if !inner.chooses {
                        block.inner.push(inner.from..at);
                    }
                }
            }
            ';' if block.depth == 0 => block.end(at, own, &mut found),
            _ => {
                match sign {
                    '(' | '[' => block.depth += 1,
                    ')' | ']' => block.depth = block.depth.saturating_sub(1),
                    _ => {}
                }
                block.head.push(sign);
            }
        }
    }
    block.end(text.len(), own, &mut found);
    while let Some(mut outer) = above.pop() {
        outer.inner.push(block.from..text.len());
        outer.end(text.len(), own, &mut found);
        block = outer;
    }
    found
}

pub(super) fn given_to(text: &str, own: &str) -> String {
    let text = code::bare(text, manifests::GRADLE);
    let mut ranges = ranges(&text, own);
    ranges.sort_unstable_by_key(|range| (range.start, std::cmp::Reverse(range.end)));
    let mut end = 0;
    let mut found = String::new();
    for range in ranges {
        if range.end > end {
            found.push_str(
                text.get(range.start.max(end)..range.end)
                    .unwrap_or_default(),
            );
            found.push('\n');
            end = range.end;
        }
    }
    found
}
