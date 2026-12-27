use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::project::{
    Project, Target, Walked, is_below_modules, is_example, is_module_file, read, sources, target,
    walk,
};
use super::{UNUSED_MODULE, UNUSED_OUTPUT};
use crate::hcl::ast::{Body, Expr, Item, Step};
use crate::limit;
use crate::text::Span;
use crate::tflint::expression::{Reference, Visitor};
use crate::tflint::module::{self, Module, Store, quoted};
use crate::tflint::pool::Pool;
use crate::tflint::{Finding, Severity};

#[derive(Debug, Default, Clone)]
struct Use {
    is_real: bool,
    is_whole: bool,
    names: HashSet<String>,
}

#[derive(Debug, Default)]
pub struct Outline {
    dir: PathBuf,
    real: PathBuf,
    is_root: bool,
    is_dynamic: bool,
    outputs: Vec<(String, Finding)>,
    place: Option<Finding>,
    uses: Vec<(Target, Use)>,
    words: HashSet<String>,
}

const HELPERS: &[&str] = &[
    "bash", "cfg", "cs", "go", "hcl", "j2", "java", "js", "json", "kt", "mk", "ps1", "py", "rb",
    "rs", "sh", "tf", "tmpl", "tofu", "toml", "tpl", "ts", "yaml", "yml",
];

#[must_use]
pub fn is_helper(name: &str) -> bool {
    if matches!(name, "rasp.toml" | ".rasp.toml" | ".tflint.hcl") {
        return false;
    }
    let end = name.rsplit_once('.').map(|(_, end)| end);
    name.contains("Makefile")
        || name == "Dockerfile"
        || name.contains(".tf.")
        || end.is_some_and(|end| HELPERS.contains(&end) && end != "tf")
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '-'))
        .take_while(|_| !limit::step())
        .filter(|word| !word.is_empty())
}

fn values<'e, 'a>(body: &'e Body<'a>, found: &mut Vec<&'e Expr<'a>>) {
    for item in &body.items {
        match item {
            Item::Attribute(attribute) if attribute.name.text != "depends_on" => {
                found.push(&attribute.value);
            }
            Item::Block(block) if !matches!(block.name.text, "moved" | "removed") => {
                values(&block.body, found);
            }
            _ => {}
        }
    }
}

fn note(uses: &mut HashMap<String, Use>, found: &Reference<'_, '_>) {
    if found.root != "module" {
        return;
    }
    let mut steps = found.steps.iter().map(|link| &link.step);
    let Some(Step::Attribute(name)) = steps.next() else {
        for known in uses.values_mut() {
            known.is_whole = true;
        }
        return;
    };
    let Some(known) = uses.get_mut(name.text) else {
        return;
    };
    let mut has_name = false;
    for step in steps {
        match step {
            Step::Attribute(name) => {
                has_name = true;
                _ = known.names.insert(name.text.to_owned());
            }
            Step::Index(index) => known.names.extend(quoted(index)),
            _ => {}
        }
    }
    known.is_whole |= !has_name;
}

fn uses(module: &Module<'_, '_>, dir: &Path) -> (Vec<(Target, Use)>, bool) {
    let mut found: HashMap<String, Use> = HashMap::new();
    let mut targets = Vec::new();
    let mut is_dynamic = false;
    for unit in module.all("module") {
        let name = unit.label(0).to_owned();
        let Some((_, source)) = unit.get("source") else {
            continue;
        };
        match quoted(&source.value) {
            Some(source) => targets.push((name.clone(), target(dir, &source))),
            None => is_dynamic = true,
        }
        let known = Use {
            is_real: !is_example(dir),
            ..Use::default()
        };
        _ = found.insert(name, known);
    }
    if found.is_empty() {
        return (Vec::new(), is_dynamic);
    }
    for file in module.files {
        limit::at(&file.source.path);
        let mut all = Vec::new();
        if file.source.is_json() {
            all = file.values();
        } else {
            values(&file.tree.body, &mut all);
        }
        for value in all {
            Visitor::new(&mut |next| note(&mut found, &next)).visit(value);
        }
    }
    let uses = targets
        .into_iter()
        .filter_map(|(name, target)| Some((target?, found.get(&name)?.clone())))
        .collect();
    (uses, is_dynamic)
}

impl Project {
    #[must_use]
    pub fn outline(&self, dir: &Path) -> Outline {
        let dir = module::normal(dir);
        let real = self.real(&dir);
        let (sources, files, modules) = (Pool::default(), Pool::default(), Pool::default());
        let store = Store {
            sources: &sources,
            files: &files,
            modules: &modules,
        };
        let loaded = store.load(self.root(), &dir);
        let loaded = loaded.and_then(|module| Ok((module, module::annotations(module.files)?)));
        let Ok((module, annotations)) = loaded else {
            return self.broken(dir, real);
        };
        let (uses, is_dynamic) = uses(module, &dir);
        let is_root = module.units().iter().any(|unit| {
            let inner = unit.blocks.iter().map(|(_, block)| block.name.text);
            unit.block.name.text == "terraform"
                && inner
                    .into_iter()
                    .any(|name| matches!(name, "backend" | "cloud"))
        });
        let finding = |file: usize, rule, span, message| {
            let found = module.files.get(file)?;
            let finding = found.source.finding(rule, Severity::Warning, span, message);
            let ignored = annotations.get(file)?.ignores(&finding);
            (!ignored).then_some(finding)
        };
        let outputs = module
            .all("output")
            .filter_map(|unit| {
                let name = unit.label(0);
                let span = module.span(unit.file, unit.block);
                let message = format!("no caller of this module reads the output `{name}`");
                let finding = finding(unit.file, UNUSED_OUTPUT, span, message)?;
                Some((name.to_owned(), finding))
            })
            .collect();
        let first = module
            .files
            .iter()
            .position(|file| file.source.name == "main.tf")
            .unwrap_or(0);
        let message = "nothing in this project calls this module".to_owned();
        let place = finding(first, UNUSED_MODULE, Span::new(0, 0), message);
        Outline {
            dir,
            real,
            is_root,
            is_dynamic,
            outputs,
            place,
            uses,
            words: HashSet::new(),
        }
    }

    fn broken(&self, dir: PathBuf, real: PathBuf) -> Outline {
        let mut outline = Outline {
            real,
            is_root: true,
            ..Outline::default()
        };
        let entries = std::fs::read_dir(self.root().join(&dir));
        for entry in entries.into_iter().flatten().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if is_module_file(&name) {
                let text = read(&entry.path());
                outline.words.extend(words(&text).map(str::to_owned));
                outline.uses.extend(whole_uses(&dir, &text));
            }
        }
        outline.dir = dir;
        outline
    }

    #[must_use]
    pub fn unused(&self, outlines: &[Outline]) -> Vec<Finding> {
        if outlines.iter().any(|outline| outline.is_dynamic) {
            return Vec::new();
        }
        let mut wanted: HashSet<&str> = HashSet::new();
        for outline in outlines {
            wanted.extend(outline.outputs.iter().map(|(name, _)| name.as_str()));
            wanted.extend(outline.dir.file_name().and_then(|name| name.to_str()));
        }
        let mut named: HashSet<String> = HashSet::new();
        let mut called: HashMap<PathBuf, Use> = HashMap::new();
        let mut tails: HashMap<PathBuf, Use> = HashMap::new();
        let mut add = |(target, found): (Target, Use)| {
            let known = match target {
                Target::Here(dir) => called.entry(self.real(&dir)).or_default(),
                Target::There(tail) => tails.entry(tail).or_default(),
            };
            known.is_real |= found.is_real;
            known.is_whole |= found.is_whole;
            known.names.extend(found.names);
        };
        for outline in outlines {
            let words = outline.words.iter();
            named.extend(words.filter(|word| wanted.contains(word.as_str())).cloned());
            outline.uses.iter().cloned().for_each(&mut add);
        }
        let walked = walk(self.root(), |dir, name, _| {
            if is_helper(name) {
                let text = read(&self.root().join(dir).join(name));
                let words = words(&text).filter(|word| wanted.contains(word));
                named.extend(words.map(str::to_owned));
                whole_uses(dir, &text).for_each(&mut add);
            }
        });
        if walked == Walked::Stopped {
            return Vec::new();
        }
        let mut findings = Vec::new();
        for outline in outlines.iter().filter(|outline| !outline.is_root) {
            if limit::step() {
                return Vec::new();
            }
            let mut all = Use::default();
            let mut is_called = false;
            let ends = outline.dir.ancestors().filter_map(|above| {
                let end = outline.dir.strip_prefix(above).ok()?;
                tails.get(end)
            });
            for found in called.get(&outline.real).into_iter().chain(ends) {
                is_called = true;
                all.is_real |= found.is_real;
                all.is_whole |= found.is_whole;
                all.names.extend(found.names.iter().cloned());
            }
            let name = outline.dir.file_name().map(|name| name.to_string_lossy());
            if !is_called && name.is_some_and(|name| !named.contains(&*name)) {
                let is_module = is_below_modules(&outline.dir);
                findings.extend(outline.place.iter().filter(|_| is_module).cloned());
            }
            if all.is_real && !all.is_whole && !outline.dir.as_os_str().is_empty() {
                let unread = |name: &str| !all.names.contains(name) && !named.contains(name);
                let outputs = outline.outputs.iter().filter(|(name, _)| unread(name));
                findings.extend(outputs.map(|(_, finding)| finding.clone()));
            }
        }
        findings
    }
}

fn whole_uses(dir: &Path, text: &str) -> impl Iterator<Item = (Target, Use)> {
    let is_real = !is_example(dir);
    let bases = [Some(dir), dir.parent().filter(|_| dir.ends_with("tests"))];
    bases.into_iter().flatten().flat_map(move |base| {
        sources(text).filter_map(move |source| {
            let found = Use {
                is_real,
                is_whole: true,
                names: HashSet::new(),
            };
            Some((target(base, &source)?, found))
        })
    })
}
