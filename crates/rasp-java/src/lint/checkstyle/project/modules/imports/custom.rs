use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::Source;
use super::{Import, imports, utf16_order};
use crate::lint::checkstyle::tree::Kind;
use std::cmp::Ordering;
use std::collections::HashSet;

enum Rule {
    Static,
    SamePackage(usize),
    Matching(Pattern),
    ThirdParty(Pattern),
}

pub(super) fn build(options: &mut Options<'_>) -> Check {
    let kinds = [Kind::Import, Kind::StaticImport, Kind::PackageDef];
    let given = options.tokens(&kinds, &[]);
    if !kinds.iter().all(|kind| given.has(*kind)) {
        options.refuse("tokens");
    }
    let rules = rules(options);
    let is_separated = options.flag("separateLineBetweenGroups", true);
    let is_sorted = options.flag("sortImportsInGroupAlphabetically", false);
    Box::new(move |source, found| {
        let mut imports = imports(source);
        imports.retain(|import| import.kind != Kind::ModuleImport);
        let package = package(source);
        let groups: Vec<usize> = imports
            .iter()
            .map(|import| group(&rules, &package, import))
            .collect();
        let known: HashSet<usize> = groups.iter().copied().collect();
        let other = rules.len();
        let next = |group: usize| (group + 1..other).find(|next| known.contains(next));
        let mut last: Option<(usize, &Import)> = None;
        let mut before = 0;
        let mut blanks = 0;
        for (import, group) in imports.iter().zip(groups) {
            let line = source.file.line_index(source.start(import.at));
            let gap = (before + 1..line)
                .filter(|index| source.file.line_text(*index).trim().is_empty())
                .count();
            before = source
                .file
                .line_index(source.end(source.deepest(import.at)) - 1);
            blanks += gap;
            let name = &import.name;
            let Some((current, sorted)) = last else {
                last = Some((group, import));
                blanks = 0;
                continue;
            };
            if group == current {
                let gap = if group == other { blanks } else { gap };
                if gap > 0 {
                    let message = format!("Do not separate the import `{name}` from its group");
                    found.node(source, import.at, message);
                }
                if is_sorted && utf16_order(&sorted.name, name) == Ordering::Greater {
                    let message = format!("Sort the import `{name}` before `{}`", sorted.name);
                    found.node(source, import.at, message);
                } else {
                    last = Some((group, import));
                }
                blanks = 0;
            } else if next(current).unwrap_or(other) == group {
                if is_separated && gap != 1 {
                    let message = format!("Put one blank line before the import `{name}`");
                    found.node(source, import.at, message);
                }
                last = Some((group, import));
                blanks = 0;
            } else {
                let message = format!("The import `{name}` is in the wrong group");
                found.node(source, import.at, message);
            }
        }
    })
}

fn rules(options: &mut Options<'_>) -> Vec<Rule> {
    let standard = options.pattern("standardPackageRegExp", "^(java|javax)\\.");
    let special = options.pattern("specialImportsRegExp", "^$");
    let third = options.pattern("thirdPartyPackageRegExp", ".*");
    let text = options.text("customImportOrderRules", "");
    let words: Vec<&str> = text
        .split("###")
        .flat_map(|words| words.split(','))
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .collect();
    let mut rules = Vec::new();
    for (index, word) in words.iter().enumerate() {
        let depth = word
            .strip_prefix("SAME_PACKAGE(")
            .and_then(|rest| rest.strip_suffix(')'))
            .and_then(|depth| depth.parse().ok())
            .filter(|depth| *depth > 0);
        let rule = match (*word, depth) {
            ("STATIC", _) => Rule::Static,
            ("STANDARD_JAVA_PACKAGE", _) => Rule::Matching(standard.clone()),
            ("SPECIAL_IMPORTS", _) => Rule::Matching(special.clone()),
            ("THIRD_PARTY_PACKAGE", _) => Rule::ThirdParty(third.clone()),
            (_, Some(depth)) => Rule::SamePackage(depth),
            _ => {
                options.refuse("customImportOrderRules");
                continue;
            }
        };
        let kind = |word: &str| word.split('(').next().map(str::to_owned);
        if words
            .iter()
            .take(index)
            .any(|other| kind(other) == kind(word))
        {
            options.refuse("customImportOrderRules");
        }
        rules.push(rule);
    }
    rules
}

fn package(source: &Source<'_, '_>) -> Vec<String> {
    let mut children = source.tree.children(source.tree.root());
    let package = children.find(|at| source.kind(*at) == Kind::PackageDef);
    let parts = package.map_or_else(Vec::new, |at| source.full_name(at));
    if parts.len() < 2 {
        return Vec::new();
    }
    let parts = parts.iter().map(|part| source.text(*part).to_owned());
    parts.collect()
}

fn group(rules: &[Rule], package: &[String], import: &Import) -> usize {
    let find = |accept: &dyn Fn(&Rule) -> bool| rules.iter().position(accept);
    let is_static = import.kind == Kind::StaticImport;
    if let Some(group) = find(&|rule| is_static && matches!(rule, Rule::Static)) {
        return group;
    }
    let is_same = |rule: &Rule| {
        let Rule::SamePackage(depth) = rule else {
            return false;
        };
        let name = import.name.split('.').take(*depth);
        package.len() >= *depth && package.iter().take(*depth).map(String::as_str).eq(name)
    };
    find(&is_same)
        .or_else(|| best_match(rules, &import.name))
        .or_else(|| {
            find(&|rule| matches!(rule, Rule::ThirdParty(pattern) if pattern.finds(&import.name)))
        })
        .unwrap_or(rules.len())
}

fn best_match(rules: &[Rule], name: &str) -> Option<usize> {
    let mut best: Option<(usize, usize, usize)> = None;
    for (index, rule) in rules.iter().enumerate() {
        let Rule::Matching(pattern) = rule else {
            continue;
        };
        for (start, end) in pattern.all(name) {
            let length = end - start;
            let is_better = best.is_none_or(|(longest, from, _)| {
                length > longest || length == longest && start < from
            });
            if length > 0 && is_better {
                best = Some((length, start, index));
            }
        }
    }
    best.map(|(_, _, index)| index)
}
