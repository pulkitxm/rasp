use std::fmt::Write as _;
pub(crate) mod detect;
pub(crate) mod far;
mod new;

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::Result;
use clap::{Args, Subcommand};
use serde::Serialize;

use self::detect::{Found, Kind, Member};
use crate::cli::real_toplevel;
use crate::hooks::git;
use crate::selection::{Untracked, touched, untracked, within_reach};
use crate::style::Style;

pub(crate) use self::new::Template;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Package {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) kinds: Vec<Kind>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) aliases: Vec<String>,
    pub(crate) dependencies: Vec<String>,
    pub(crate) dependents: Vec<String>,
    #[serde(skip)]
    only_dev: BTreeSet<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Upstream {
    pub(crate) dir: PathBuf,
    pub(crate) others: Vec<String>,
}

type Merged = (String, BTreeSet<Kind>, BTreeSet<String>, Vec<Member>);

#[derive(Debug, Serialize)]
pub(crate) struct Workspace {
    #[serde(serialize_with = "crate::slash::serialize")]
    pub(crate) root: PathBuf,
    pub(crate) managers: Vec<Kind>,
    pub(crate) tools: Vec<&'static str>,
    pub(crate) packages: Vec<Package>,
    #[serde(skip)]
    pub(crate) patterns: BTreeMap<Kind, Vec<String>>,
}

impl Workspace {
    pub(crate) fn load(start: &Path) -> Result<Self> {
        Self::rooted_at(detect::find_root(start)?)
    }

    pub(crate) fn rooted_at(root: PathBuf) -> Result<Self> {
        let found = detect::scan(&root)?;
        Ok(Self::build(root, found))
    }

    fn build(root: PathBuf, found: Found) -> Self {
        let mut by_path: BTreeMap<String, Merged> = BTreeMap::new();
        for member in found.members {
            let entry = by_path.entry(member.path.clone()).or_insert_with(|| {
                (
                    member.name.clone(),
                    BTreeSet::new(),
                    BTreeSet::new(),
                    Vec::new(),
                )
            });
            _ = entry.1.insert(member.kind);
            if member.name != entry.0 {
                _ = entry.2.insert(member.name.clone());
            }
            entry.3.push(member);
        }
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (path, (name, _, aliases, _)) in &mut by_path {
            if !taken.insert(name.clone()) {
                _ = aliases.insert(std::mem::replace(name, path.clone()));
                while !taken.insert(name.clone()) {
                    name.insert_str(0, "./");
                }
            }
        }
        let mut owners: BTreeMap<&str, Vec<&Merged>> = BTreeMap::new();
        for package in by_path.values() {
            for alias in std::iter::once(&package.0).chain(&package.2) {
                owners.entry(alias).or_default().push(package);
            }
        }
        let mut outside: BTreeMap<&str, Vec<&Member>> = BTreeMap::new();
        for member in &found.outside {
            outside.entry(&member.path).or_default().push(member);
        }
        let owned_by = |dep: &str, kinds: &BTreeSet<Kind>| {
            if let Some(folder) = dep.strip_prefix(detect::FOLDER) {
                let mut around = Path::new(folder).ancestors().filter_map(Path::to_str);
                return around
                    .find(|path| !path.is_empty() && by_path.contains_key(*path))
                    .or(Some(folder))
                    .and_then(|path| by_path.get(path))
                    .map(|owner| owner.0.clone());
            }
            let all = owners.get(dep)?;
            all.iter()
                .find(|owner| !owner.1.is_disjoint(kinds))
                .or_else(|| all.first())
                .map(|owner| owner.0.clone())
        };
        let needs = |(_, kinds, _, members): &Merged, with_dev: bool| {
            let mut found = BTreeSet::new();
            let mut followed = BTreeSet::new();
            let named = |member| Member::needs(member, with_dev);
            let mut left: Vec<&str> = members.iter().flat_map(named).collect();
            while let Some(dep) = left.pop() {
                let folder = dep.strip_prefix(detect::FOLDER);
                let members = folder.and_then(|folder| outside.get_key_value(folder));
                if let Some((folder, members)) = members
                    && followed.insert(*folder)
                {
                    left.extend(members.iter().copied().flat_map(named));
                }
                found.extend(owned_by(dep, kinds));
            }
            found
        };
        let mut packages: Vec<Package> = by_path
            .iter()
            .map(|(path, merged)| {
                let (name, kinds, aliases, _) = merged;
                let mut dependencies = needs(merged, true);
                _ = dependencies.remove(name);
                let always = needs(merged, false);
                Package {
                    name: name.clone(),
                    path: if path.is_empty() {
                        ".".to_owned()
                    } else {
                        path.clone()
                    },
                    kinds: kinds.iter().copied().collect(),
                    aliases: aliases.iter().cloned().collect(),
                    only_dev: dependencies.difference(&always).cloned().collect(),
                    dependencies: dependencies.into_iter().collect(),
                    dependents: Vec::new(),
                }
            })
            .collect();
        let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for package in &packages {
            for dep in &package.dependencies {
                _ = dependents
                    .entry(dep.clone())
                    .or_default()
                    .insert(package.name.clone());
            }
        }
        for package in &mut packages {
            package.dependents = dependents
                .remove(&package.name)
                .map_or_default(|set| set.into_iter().collect());
        }
        Self {
            root,
            managers: found.kinds.into_iter().collect(),
            tools: found.tools.into_iter().collect(),
            packages,
            patterns: found.patterns,
        }
    }

    pub(crate) fn owner_of(&self, relative: &str) -> Option<usize> {
        self.packages
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                (p.path == "." && !relative.starts_with("../"))
                    || relative == p.path
                    || relative.starts_with(&format!("{}/", p.path))
            })
            .max_by_key(|(_, p)| if p.path == "." { 0 } else { p.path.len() + 1 })
            .map(|(index, _)| index)
    }

    fn index_by_name(&self) -> BTreeMap<&str, usize> {
        self.packages
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.as_str(), i))
            .collect()
    }

    pub(crate) fn with_dependents(&self, start: &BTreeSet<usize>) -> BTreeSet<usize> {
        self.reached(&self.index_by_name(), start, |package| &package.dependents)
    }

    pub(crate) fn without_circles(&self) -> BTreeMap<String, Vec<String>> {
        let names = self.index_by_name();
        let index_of = |name: &String| names.get(name.as_str()).copied();
        let users = |package: &Package| package.dependents.iter().filter_map(index_of).collect();
        let users: Vec<Vec<usize>> = self.packages.iter().map(users).collect();
        let needed = |(index, package): (usize, &Package)| {
            let mut needed = package.dependencies.clone();
            if !package.only_dev.is_empty() {
                let mut needs_this = vec![false; users.len()];
                let mut left = vec![index];
                while let Some(at) = left.pop() {
                    if let Some(known @ false) = needs_this.get_mut(at) {
                        *known = true;
                        left.extend(users.get(at).into_iter().flatten());
                    }
                }
                let leads_back =
                    |name: &String| index_of(name).and_then(|at| needs_this.get(at).copied());
                needed.retain(|name| {
                    !package.only_dev.contains(name) || leads_back(name) != Some(true)
                });
            }
            (package.name.clone(), needed)
        };
        self.packages.iter().enumerate().map(needed).collect()
    }

    pub(crate) fn upstream(&self) -> BTreeMap<String, Arc<[Arc<Upstream>]>> {
        let names = self.index_by_name();
        let folders: Vec<Arc<Upstream>> = self
            .packages
            .iter()
            .map(|package| Arc::new(self.folder_of(package)))
            .collect();
        let below = |(index, package): (usize, &Package)| {
            let start = BTreeSet::from([index]);
            let reached = self.reached(&names, &start, |package| &package.dependencies);
            let others = reached.into_iter().filter(|other| *other != index);
            let found = others.filter_map(|other| folders.get(other).cloned());
            (package.name.clone(), found.collect())
        };
        self.packages.iter().enumerate().map(below).collect()
    }

    fn folder_of(&self, package: &Package) -> Upstream {
        let start = if package.path == "." {
            String::new()
        } else {
            format!("{}/", package.path)
        };
        let nested = self
            .packages
            .iter()
            .filter(|other| other.path != "." && other.path != package.path)
            .filter_map(|other| other.path.strip_prefix(&start))
            .filter(|inner| !inner.starts_with("../"));
        Upstream {
            dir: self.abs(package),
            others: nested
                .map(|inner| format!("!{}/**", globset::escape(inner)))
                .collect(),
        }
    }

    fn reached(
        &self,
        names: &BTreeMap<&str, usize>,
        start: &BTreeSet<usize>,
        follow: impl Fn(&Package) -> &[String],
    ) -> BTreeSet<usize> {
        let mut seen = start.clone();
        let mut queue: VecDeque<usize> = start.iter().copied().collect();
        while let Some(index) = queue.pop_front() {
            let Some(package) = self.packages.get(index) else {
                continue;
            };
            for name in follow(package) {
                if let Some(next) = names.get(name.as_str())
                    && seen.insert(*next)
                {
                    queue.push_back(*next);
                }
            }
        }
        seen
    }

    pub(crate) fn abs(&self, package: &Package) -> PathBuf {
        if package.path == "." {
            self.root.clone()
        } else {
            self.root.join(&package.path)
        }
    }
}

const GLOBAL_FILES: &[&str] = &[
    "package.json",
    "pnpm-workspace.yaml",
    "pnpm-lock.yaml",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    ".yarnrc.yml",
    "bun.lock",
    "bun.lockb",
    "Cargo.toml",
    "Cargo.lock",
    "go.work",
    "go.work.sum",
    "pyproject.toml",
    "uv.lock",
    "turbo.json",
    "turbo.jsonc",
    "nx.json",
    "rasp.toml",
    ".rasp.toml",
    "tsconfig.json",
    "tsconfig.base.json",
    ".cargo/config.toml",
    ".clang-format",
    ".clang-tidy",
    ".clippy.toml",
    ".editorconfig",
    ".hadolint.yaml",
    ".hadolint.yml",
    ".npmrc",
    ".oxfmtrc.json",
    ".oxfmtrc.jsonc",
    ".oxlintrc.json",
    ".oxlintrc.jsonc",
    ".pnpmfile.cjs",
    ".rubocop.yml",
    ".ruff.toml",
    ".rustfmt.toml",
    ".shellcheckrc",
    ".swiftlint.yml",
    ".typos.toml",
    "_typos.toml",
    "biome.json",
    "biome.jsonc",
    "bunfig.toml",
    "clippy.toml",
    "oxlint.config.ts",
    "ruff.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "typos.toml",
];

const GLOBAL_STARTS: [&str; 4] = [
    ".eslintrc",
    ".prettierrc",
    "eslint.config.",
    "prettier.config.",
];

fn is_global(relative: &str) -> bool {
    GLOBAL_FILES.contains(&relative)
        || !relative.contains('/')
            && GLOBAL_STARTS
                .iter()
                .any(|start| relative.starts_with(start))
}

pub(crate) fn global_files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut names: BTreeSet<String> = rasp_write::folder_if_allowed(root)
        .into_iter()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_global(name))
        .collect();
    let nested = GLOBAL_FILES.iter().filter(|name| name.contains('/'));
    names.extend(nested.map(|name| (*name).to_owned()));
    names
        .into_iter()
        .map(|name| (name.clone(), root.join(name)))
        .filter(|(_, path)| path.is_file())
        .collect()
}

#[derive(Debug)]
pub(crate) struct Affected {
    pub(crate) all: bool,
    pub(crate) direct: BTreeSet<usize>,
    pub(crate) packages: BTreeSet<usize>,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) unreadable: Vec<PathBuf>,
    pub(crate) changed: usize,
}

pub(crate) fn seen_from(root: &Path, file: &Path) -> String {
    let mut up = String::new();
    for folder in root.ancestors() {
        if let Ok(relative) = file.strip_prefix(folder) {
            return up + &relative.to_string_lossy().replace('\\', "/");
        }
        up.push_str("../");
    }
    file.to_string_lossy().into_owned()
}

const MANIFESTS: [&str; 5] = [
    "package.json",
    "Cargo.toml",
    "go.mod",
    "pyproject.toml",
    "project.json",
];

fn users_of_a_gone_package(
    workspace: &Workspace,
    top: &Path,
    base: &str,
    manifest: &Path,
) -> BTreeSet<usize> {
    let before = manifest
        .strip_prefix(top)
        .ok()
        .and_then(|name| {
            let name = name.to_string_lossy().replace('\\', "/");
            git::look(top, &["show", &format!("{base}:{name}")]).ok()
        })
        .and_then(|found| detect::name_in(manifest, &String::from_utf8_lossy(&found.stdout)))
        .filter(|name| !name.is_empty());
    let Some(gone) = before else {
        return BTreeSet::new();
    };
    let is_there = |package: &Package| package.name == gone || package.aliases.contains(&gone);
    if workspace.packages.iter().any(is_there) {
        return BTreeSet::new();
    }
    let names_it = |package: &&(usize, &Package)| {
        MANIFESTS.iter().any(|name| {
            let text = rasp_write::own_text(&workspace.abs(package.1).join(name));
            text.is_some_and(|text| detect::names(name, &text, &gone))
        })
    };
    let packages: Vec<(usize, &Package)> = workspace.packages.iter().enumerate().collect();
    packages
        .iter()
        .filter(names_it)
        .map(|(index, _)| *index)
        .collect()
}

pub(crate) fn affected(workspace: &Workspace, base: &str) -> Result<Affected> {
    let top = real_toplevel(&workspace.root)?;
    let root = workspace
        .root
        .canonicalize()
        .unwrap_or_else(|_| workspace.root.clone());
    let Untracked {
        files: new,
        unreadable,
    } = untracked(&top)?;
    let changed: BTreeSet<PathBuf> = touched(&top, base)?.into_iter().chain(new).collect();
    let mut direct = BTreeSet::new();
    let mut users = BTreeSet::new();
    let mut files = Vec::new();
    let mut all = false;
    let far = (!changed.is_empty()).then(|| far::Users::of(workspace));
    for file in &changed {
        let relative = seen_from(&root, file);
        let owner = workspace.owner_of(&relative);
        let mut used_by = far.as_ref().map_or_default(|far| far.of_file(file, owner));
        let is_manifest = file
            .file_name()
            .is_some_and(|name| MANIFESTS.iter().any(|manifest| name == *manifest));
        if is_manifest && !rasp_write::is_there(file) {
            used_by.extend(users_of_a_gone_package(workspace, &top, base, file));
        }
        if relative.starts_with("../") && used_by.is_empty() && owner.is_none() {
            continue;
        }
        users.extend(used_by);
        if is_global(&relative) {
            all = true;
        }
        direct.extend(owner);
        files.push(file.clone());
    }
    let packages = if all {
        (0..workspace.packages.len()).collect()
    } else {
        users.extend(&direct);
        workspace.with_dependents(&users)
    };
    Ok(Affected {
        all,
        direct,
        packages,
        files,
        unreadable,
        changed: changed.len(),
    })
}

pub(crate) fn affected_files(start: &Path, base: &str) -> Result<Option<HashSet<PathBuf>>> {
    let workspace = Workspace::load(start)?;
    let affected = affected(&workspace, base)?;
    if affected.all {
        return Ok(None);
    }
    let mut files = affected.files;
    files.retain(|file| !file.is_symlink());
    files.extend(affected.unreadable);
    for index in &affected.packages {
        let Some(package) = workspace.packages.get(*index) else {
            continue;
        };
        let others: BTreeSet<PathBuf> = workspace
            .packages
            .iter()
            .filter(|other| package.path == "." && other.path != ".")
            .map(|other| workspace.abs(other))
            .collect();
        let mut walk = rasp_grep::ignore::WalkBuilder::new(workspace.abs(package));
        _ = walk
            .hidden(false)
            .git_global(false)
            .filter_entry(move |entry| {
                entry.file_name() != ".git" && !others.contains(entry.path())
            });
        let (found, errors) = walk.found();
        files.extend(
            found
                .into_iter()
                .filter(|entry| {
                    entry
                        .file_type()
                        .is_some_and(|kind| !kind.is_dir() && !kind.is_symlink())
                })
                .map(rasp_grep::ignore::DirEntry::into_path),
        );
        for error in errors {
            let error = crate::skipped::of_our_walk(error);
            files.extend(failed_at(&error).map(Path::to_path_buf));
        }
    }
    Ok(Some(within_reach(files)))
}

pub(crate) fn failed_at(error: &ignore::Error) -> Option<&Path> {
    match error {
        ignore::Error::WithPath { path, .. } => Some(path),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            failed_at(err)
        }
        _ => None,
    }
}

#[derive(Debug, Args)]
pub(crate) struct WorkspacesArgs {
    #[arg(long, help = "Print the package graph as JSON")]
    json: bool,
    #[arg(
        long,
        num_args = 0..=1,
        default_missing_value = "HEAD",
        value_name = "REF",
        help = "Only list packages changed since REF (default HEAD) and the packages that depend on them"
    )]
    affected: Option<String>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum NewCommand {
    #[command(about = "Create a package and register it in the workspace config")]
    Package {
        #[arg(help = "Package name, like web or @acme/web")]
        name: String,
        #[arg(
            long,
            value_enum,
            help = "Package template, inferred from the workspace when left out"
        )]
        template: Option<Template>,
        #[arg(
            long,
            help = "Directory for the package, relative to the workspace root"
        )]
        dir: Option<PathBuf>,
    },
}

pub(crate) fn new_command(command: NewCommand) -> Result<ExitCode> {
    match command {
        NewCommand::Package {
            name,
            template,
            dir,
        } => new::package(&name, template, dir.as_deref()),
    }
}

pub(crate) fn run(args: &WorkspacesArgs) -> Result<ExitCode> {
    let cwd = crate::canonical::current_folder()?;
    let workspace = Workspace::load(&cwd)?;
    let affected = args
        .affected
        .as_deref()
        .map(|base| affected(&workspace, base))
        .transpose()?;
    let mut out = std::io::stdout().lock();
    if args.json {
        let mut value = serde_json::to_value(&workspace)?;
        if let Some(affected) = &affected {
            let names = |set: &BTreeSet<usize>| -> Vec<String> {
                set.iter()
                    .filter_map(|i| workspace.packages.get(*i))
                    .map(|p| p.name.clone())
                    .collect()
            };
            if let Some(object) = value.as_object_mut() {
                drop(object.insert(
                    "affected".to_owned(),
                    serde_json::json!({
                        "base": args.affected,
                        "all": affected.all,
                        "changed_files": affected.changed,
                        "changed": names(&affected.direct),
                        "packages": names(&affected.packages),
                    }),
                ));
            }
        }
        writeln!(out, "{}", serde_json::to_string_pretty(&value)?)?;
        return Ok(ExitCode::SUCCESS);
    }
    let style = Style::stdout();
    let managers: Vec<&str> = workspace.managers.iter().map(|k| k.label()).collect();
    let mut header = format!(
        "{} workspace at {}",
        managers.join(" + "),
        crate::slash::path(&workspace.root)
    );
    if !workspace.tools.is_empty() {
        _ = write!(header, " ({})", workspace.tools.join(", "));
    }
    writeln!(out, "{}", style.bold(&header))?;
    let shown: Vec<usize> = match &affected {
        Some(a) => a.packages.iter().copied().collect(),
        None => (0..workspace.packages.len()).collect(),
    };
    let width = shown
        .iter()
        .filter_map(|i| workspace.packages.get(*i))
        .map(|p| p.name.len())
        .max()
        .unwrap_or(0);
    let path_width = shown
        .iter()
        .filter_map(|i| workspace.packages.get(*i))
        .map(|p| p.path.len())
        .max()
        .unwrap_or(0);
    for index in &shown {
        let Some(package) = workspace.packages.get(*index) else {
            continue;
        };
        let kinds: Vec<&str> = package.kinds.iter().map(|k| k.label()).collect();
        let mut line = format!(
            "  {:width$}  {}  {}",
            package.name,
            style.dim(&format!("{:path_width$}", package.path)),
            style.cyan(&kinds.join(","))
        );
        if !package.dependencies.is_empty() {
            _ = write!(line, "  -> {}", package.dependencies.join(", "));
        }
        if let Some(a) = &affected
            && a.direct.contains(index)
        {
            _ = write!(line, "  {}", style.yellow("changed"));
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    let count = crate::style::plural(shown.len(), "package");
    match &affected {
        Some(a) if a.all => writeln!(
            out,
            "{count} affected: a workspace-wide file changed since {}",
            args.affected.as_deref().unwrap_or("HEAD")
        )?,
        Some(a) => writeln!(
            out,
            "{count} affected by {} since {}",
            crate::style::plural(a.changed, "changed file"),
            args.affected.as_deref().unwrap_or("HEAD")
        )?,
        None => {}
    }
    crate::footer::say(match &affected {
        Some(_) => format!(
            "Checked {}",
            crate::style::plural(workspace.packages.len(), "package")
        ),
        None => format!("Found {count}"),
    });
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::Workspace;
    use super::detect::{Found, Kind, Member};

    fn member(path: &str, name: &str, deps: &[&str]) -> Member {
        Member {
            path: path.to_owned(),
            name: name.to_owned(),
            kind: Kind::Pnpm,
            deps: deps.iter().map(|d| (*d).to_owned()).collect(),
            dev_deps: Vec::new(),
        }
    }

    #[test]
    fn builds_graph_and_closure() {
        let found = Found {
            members: vec![
                member("packages/ui", "ui", &["react"]),
                member("packages/utils", "utils", &[]),
                member("apps/web", "web", &["ui", "utils"]),
                member("packages/ui-kit", "ui-kit", &["ui"]),
            ],
            ..Found::default()
        };
        let ws = Workspace::build(PathBuf::from("/r"), found);
        let web = ws.packages.iter().find(|p| p.name == "web").unwrap();
        assert_eq!(web.dependencies, ["ui", "utils"], "deps");
        let ui = ws.owner_of("packages/ui/src/a.ts").unwrap();
        assert_eq!(ws.packages[ui].name, "ui", "longest owner");
        assert_eq!(
            ws.owner_of("packages/ui-kit/x")
                .map(|i| ws.packages[i].name.clone()),
            Some("ui-kit".to_owned()),
            "prefix is not a parent"
        );
        let closure: BTreeSet<String> = ws
            .with_dependents(&BTreeSet::from([ui]))
            .into_iter()
            .map(|i| ws.packages[i].name.clone())
            .collect();
        assert_eq!(
            closure,
            BTreeSet::from(["ui".to_owned(), "web".to_owned(), "ui-kit".to_owned()]),
            "closure"
        );
    }
}
