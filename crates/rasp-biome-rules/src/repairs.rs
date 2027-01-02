use std::hash::{Hash, Hasher};

use biome_rowan::{BatchMutation, Language, SyntaxElement, SyntaxKind, SyntaxNode, TextRange};
use rustc_hash::FxHashMap;

use crate::Change;
use crate::analysis::{change_at, change_between};

const FEW: usize = 32;

#[derive(Clone)]
pub(crate) struct Repair<L: Language> {
    pub(crate) problem: usize,
    pub(crate) place: TextRange,
    pub(crate) mutation: BatchMutation<L>,
    pub(crate) is_safe: bool,
}

pub(crate) fn changes<L: Language>(
    text: &str,
    root: &SyntaxNode<L>,
    repairs: Vec<Repair<L>>,
    is_taken: impl FnMut(&Change) -> bool,
) -> Vec<(usize, Option<Change>)> {
    changes_by(text, root, repairs, FEW, is_taken)
}

fn changes_by<L: Language>(
    text: &str,
    root: &SyntaxNode<L>,
    repairs: Vec<Repair<L>>,
    few: usize,
    mut is_taken: impl FnMut(&Change) -> bool,
) -> Vec<(usize, Option<Change>)> {
    let alone = |repair: Repair<L>| {
        let after = repair.mutation.commit();
        let change = change_between(text, root, &after, repair.is_safe);
        (repair.problem, change)
    };
    let mut taken = |(problem, change): (usize, Option<Change>)| {
        (problem, change.filter(|change| is_taken(change)))
    };
    if repairs.len() < few {
        return repairs.into_iter().map(alone).map(taken).collect();
    }
    let mut left: Vec<(SyntaxNode<L>, Repair<L>)> = repairs
        .into_iter()
        .map(|repair| (home(root, repair.place), repair))
        .collect();
    left.sort_by_key(|(home, _)| {
        let range = home.text_range_with_trivia();
        (range.start(), std::cmp::Reverse(range.end()))
    });
    let mut found = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let mut end = None;
        let (apart, others): (Vec<_>, Vec<_>) = left.into_iter().partition(|(home, _)| {
            let range = home.text_range_with_trivia();
            let is_apart = end.is_none_or(|end| range.start() >= end) && !range.is_empty();
            if is_apart {
                end = Some(range.end());
            }
            is_apart
        });
        left = others;
        if apart.len() < few.max(1) {
            left.extend(apart);
            let left = left.into_iter().map(|(_, repair)| alone(repair));
            found.extend(left.map(&mut taken));
            break;
        }
        match together(text, root, &apart) {
            Some(changes) => found.extend(changes.into_iter().map(&mut taken)),
            None => {
                let apart = apart.into_iter().map(|(_, repair)| alone(repair));
                found.extend(apart.map(&mut taken));
            }
        }
    }
    found
}

fn home<L: Language>(root: &SyntaxNode<L>, place: TextRange) -> SyntaxNode<L> {
    let element = root.covering_element(place);
    let mut home = root.clone();
    let mut most = 0;
    for node in element.ancestors() {
        let Some(list) = node.parent().filter(|parent| parent.kind().is_list()) else {
            continue;
        };
        let width = list.slots().len();
        if width >= most {
            most = width;
            home = node;
        }
    }
    home
}

struct Key<L: Language>(SyntaxNode<L>);

impl<L: Language> PartialEq for Key<L> {
    fn eq(&self, other: &Self) -> bool {
        self.0.key() == other.0.key()
    }
}

impl<L: Language> Eq for Key<L> {}

impl<L: Language> Hash for Key<L> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.key().hash(state);
    }
}

type Homes<L> = FxHashMap<Key<L>, usize>;

fn together<L: Language>(
    text: &str,
    root: &SyntaxNode<L>,
    repairs: &[(SyntaxNode<L>, Repair<L>)],
) -> Option<Vec<(usize, Option<Change>)>> {
    let after = repaired(root, repairs, |_| true)?;
    let mut bit = 1;
    while bit < repairs.len() {
        for wanted in [0, bit] {
            _ = repaired(root, repairs, |at| at & bit == wanted)?;
        }
        bit <<= 1;
    }
    let changes = repairs.iter().enumerate().map(|(at, (home, repair))| {
        let start = home.text_range_with_trivia().start().into();
        let change = after.get(&at).and_then(|after| {
            let before = home.clone().detach();
            change_at(
                text,
                start,
                &before,
                &after.clone().detach(),
                repair.is_safe,
            )
        });
        (repair.problem, change)
    });
    Some(changes.collect())
}

fn repaired<L: Language>(
    root: &SyntaxNode<L>,
    repairs: &[(SyntaxNode<L>, Repair<L>)],
    is_wanted: impl Fn(usize) -> bool,
) -> Option<FxHashMap<usize, SyntaxNode<L>>> {
    let mut homes = Homes::default();
    let mut all: Option<BatchMutation<L>> = None;
    for (at, (home, repair)) in repairs.iter().enumerate().filter(|(at, _)| is_wanted(*at)) {
        _ = homes.insert(Key(home.clone()), at);
        let mutation = repair.mutation.clone();
        match &mut all {
            Some(all) => all.merge(mutation),
            None => all = Some(mutation),
        }
    }
    changed_homes(root, &all?.commit(), &homes)
}

fn changed_homes<L: Language>(
    before: &SyntaxNode<L>,
    after: &SyntaxNode<L>,
    homes: &Homes<L>,
) -> Option<FxHashMap<usize, SyntaxNode<L>>> {
    let mut found = FxHashMap::default();
    let mut left = vec![(before.clone(), after.clone())];
    while let Some((before, after)) = left.pop() {
        let before = Key(before);
        if let Some(home) = homes.get(&before) {
            _ = found.insert(*home, after);
            continue;
        }
        if before.0.kind() != after.kind() {
            return None;
        }
        let mut old = before.0.children_with_tokens();
        let mut new = after.children_with_tokens();
        loop {
            match (old.next(), new.next()) {
                (None, None) => break,
                (Some(old), Some(new))
                    if old.clone().detach().key() == new.clone().detach().key() => {}
                (Some(SyntaxElement::Node(old)), Some(SyntaxElement::Node(new))) => {
                    left.push((old, new));
                }
                _ => return None,
            }
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use biome_js_syntax::{AnyJsRoot, JsLanguage};
    use biome_rowan::AstNode;
    use camino::Utf8Path;
    use serde_json::json;

    use super::*;
    use crate::{JsFileSource, growth, rules, source_of};

    fn repairs_of(
        name: &str,
        root: &AnyJsRoot,
        path: &Utf8Path,
        source: JsFileSource,
    ) -> Vec<Repair<JsLanguage>> {
        let key = rules::key(name).unwrap();
        let options = rules::options(name, &json!({})).unwrap();
        let mut repairs = Vec::new();
        crate::analysis::analyzed(root, source, path, vec![(key, options)], |signal| {
            let place = signal.diagnostic().and_then(|told| told.get_span());
            let mut actions = signal.actions(biome_analyze::ActionFilter::rule_fix());
            repairs.extend(actions.next().map(|action| Repair {
                problem: repairs.len(),
                place: place.unwrap_or_default(),
                mutation: action.mutation,
                is_safe: false,
            }));
        });
        repairs
    }

    fn files(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files(&path, found);
            } else {
                found.push(path);
            }
        }
    }

    fn is_the_same_at_once(text: &str, path: &Utf8Path) -> usize {
        let Some(source) = source_of(path) else {
            return 0;
        };
        let Ok(root) = crate::analysis::parsed(text, source) else {
            return 0;
        };
        let mut seen = 0;
        for name in rules::NAMES {
            let repairs = repairs_of(name, &root, path, source);
            let one_by_one = changes_by(text, root.syntax(), repairs.clone(), usize::MAX, |_| true);
            let mut at_once = changes_by(text, root.syntax(), repairs, 1, |_| true);
            at_once.sort_by_key(|(problem, _)| *problem);
            assert_eq!(at_once, one_by_one, "{name} {path}");
            seen += one_by_one.len();
        }
        seen
    }

    #[test]
    fn many_repairs_at_once_change_what_each_of_them_changes() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/biome-rules");
        let mut all = Vec::new();
        files(&root, &mut all);
        let mut seen = 0;
        for path in &all {
            let text = std::fs::read_to_string(path).unwrap();
            seen += is_the_same_at_once(&text, Utf8Path::from_path(path).unwrap());
        }
        assert!(seen > 500, "{seen}");
        for text in [
            "a(process.b);\na(process.c, function () { return () => { while (1) { continue; } }; });\n",
            "if (a) { for (; a; ) { for (; b; ) {} } } else { for (; c; ) {} }\nfor (; d; ) {}\n",
            "function f() { if (a) { return 1; } else { for (; b; ) {} } }\nf();\n",
            "a([b[\"c\"], b[\"c\"][\"d\"], { e: b[\"c\"], f: [b[\"c\"]] }]);\n",
        ] {
            assert!(
                is_the_same_at_once(text, Utf8Path::new("a.js")) > 1,
                "{text}"
            );
        }
    }

    #[test]
    fn repairs_take_as_long_as_there_are_findings() {
        let path = Utf8Path::new("a.js");
        for (name, line) in [
            ("useWhile", "for (; x; ) {}\n"),
            ("useArrowFunction", "f(function () { return 1; });\n"),
            (
                "noUselessElse",
                "function f() { if (a) { return 1; } else { b(); } }\n",
            ),
            ("noProcessGlobal", "a(process.argv);\n"),
        ] {
            growth::in_a_straight_line(
                name,
                3_200,
                |count| line.repeat(count),
                |text| {
                    let source = source_of(path).unwrap();
                    let mut answer = crate::problems(text, source, path, &[(name, json!({}))]);
                    let found = answer.found.remove(name).unwrap();
                    assert!(found.iter().all(|problem| problem.fix.is_some()));
                },
            );
        }
    }

    #[test]
    fn an_import_that_many_findings_share_is_the_one_that_each_would_add() {
        let path = Utf8Path::new("a.js");
        let source = source_of(path).unwrap();
        for text in [
            "a(process.b, process);\nglobalThis.process;\nexport default process.c;\n",
            "a(process.b);\nimport d from \"d\";\n// c\nprocess.e;\nimport \"f\";\nprocess.g(process.h);\n",
            "// c\n\nprocess.b;\n{ process.c; }\n",
        ] {
            let root = crate::analysis::parsed(text, source).unwrap();
            let repairs = repairs_of("noProcessGlobal", &root, path, source);
            let mut alone: Vec<_> = changes_by(text, root.syntax(), repairs, usize::MAX, |_| true)
                .into_iter()
                .map(|(_, change)| change.unwrap())
                .collect();
            let mut answer = crate::problems(text, source, path, &[("noProcessGlobal", json!({}))]);
            let found = answer.found.remove("noProcessGlobal").unwrap();
            let mut shared: Vec<_> = found
                .into_iter()
                .filter_map(|problem| problem.fix)
                .collect();
            alone.sort_by_key(|change| (change.start, change.end));
            shared.sort_by_key(|change| (change.start, change.end));
            assert!(alone.len() > 1, "{text}");
            assert_eq!(shared, alone, "{text}");
        }
    }
}
