mod reading;

use std::path::Path;

use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use crate::lint::checkstyle::tree::Kind;

const OUTSIDE: &str = "The import control file has no entry for this package";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Otherwise {
    Allow,
    Forbid,
    AskParent,
}

enum Target {
    Package { name: String, is_exact: bool },
    Class(String),
    Pattern(Pattern),
}

struct Rule {
    target: Target,
    is_allowed: bool,
    is_local: bool,
}

struct Area {
    exact: Pattern,
    inside: Pattern,
    is_file: bool,
    otherwise: Otherwise,
    rules: Vec<Rule>,
    areas: Vec<Self>,
}

struct Place<'p> {
    package: &'p str,
    file: &'p str,
}

pub(super) fn build(options: &mut Options<'_>) -> Check {
    let paths = options.optional_pattern("path");
    let text = options.file("file");
    let root = text.as_deref().and_then(reading::read);
    let Some(root) = root else {
        options.refuse("file");
        return Box::new(|_, _| {});
    };
    Box::new(move |source, found| {
        let Some(at) = source.child(source.tree.root(), Kind::PackageDef) else {
            return;
        };
        if let Some(paths) = &paths {
            let path = std::path::absolute(source.file.path).unwrap_or_default();
            if !paths.finds(&path.to_string_lossy()) {
                return;
            }
        }
        let package = source.join(&source.full_name(at));
        let file = Path::new(source.file.path).file_stem().unwrap_or_default();
        let place = Place {
            package: &package,
            file: &file.to_string_lossy(),
        };
        let chain = root.chain(&place);
        if chain.is_empty() {
            found.node(source, at, OUTSIDE);
            return;
        }
        for import in super::imports(source) {
            if !is_allowed(&chain, &place, &import.name) {
                let message = format!("The import of `{}` is not allowed here", import.name);
                found.node(source, import.at, message);
            }
        }
    })
}

fn is_allowed(chain: &[&Area], place: &Place<'_>, import: &str) -> bool {
    for area in chain.iter().rev() {
        let is_here = area.is_file || area.exact.is_match(place.package);
        let rules = area.rules.iter().filter(|rule| is_here || !rule.is_local);
        if let Some(rule) = rules.into_iter().find(|rule| rule.target.has(import)) {
            return rule.is_allowed;
        }
        if area.otherwise != Otherwise::AskParent {
            return area.otherwise == Otherwise::Allow;
        }
    }
    false
}

impl Target {
    fn has(&self, import: &str) -> bool {
        match self {
            Self::Class(name) => name == import,
            Self::Pattern(pattern) => pattern.is_match(import),
            Self::Package { name, is_exact } => import
                .strip_prefix(name.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|rest| !is_exact || !rest.contains('.')),
        }
    }
}

impl Area {
    fn covers(&self, place: &Place<'_>) -> bool {
        if self.is_file {
            self.exact.is_match(place.file)
        } else {
            self.exact.is_match(place.package) || self.inside.is_match(place.package)
        }
    }

    fn chain(&self, place: &Place<'_>) -> Vec<&Self> {
        let mut chain = Vec::new();
        let mut next = Some(self).filter(|area| area.covers(place));
        while let Some(area) = next {
            chain.push(area);
            next = area.areas.iter().find(|area| area.covers(place));
        }
        chain
    }
}
