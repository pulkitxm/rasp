use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use globset::{Glob, GlobMatcher};

use super::config::{self, Pipeline, Step, Task, Workspaces};
use super::touched;
use crate::config::Config;
use crate::workspaces::{self, Upstream, Workspace};

#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) id: String,
    pub(crate) task: String,
    pub(crate) package: Option<String>,
    pub(crate) dir: PathBuf,
    pub(crate) spec: Task,
    pub(crate) deps: Vec<usize>,
    pub(crate) upstream: Arc<[Arc<Upstream>]>,
    pub(crate) workspace: Option<PathBuf>,
}

fn chooses_files(arg: &str) -> bool {
    let name = arg.split_once('=').map_or(arg, |(name, _)| name);
    ["--changed", "--staged", "--affected"].contains(&name)
}

impl Node {
    pub(crate) fn follows_affected(&self) -> bool {
        self.package.is_none()
            && self.spec.run.is_none()
            && self.spec.step.is_some_and(Step::honors_affected)
            && !self.spec.args.iter().any(|arg| chooses_files(arg))
    }
}

#[derive(Debug, Clone, Default)]
struct Place {
    workspace: Option<PathBuf>,
    upstream: Arc<[Arc<Upstream>]>,
}

type Places = BTreeMap<PathBuf, Place>;

fn places(root: &Path) -> Option<Places> {
    let workspace = Workspace::rooted_at(root.to_path_buf()).ok()?;
    let mut upstream = workspace.upstream();
    let packages = workspace.packages.iter();
    let places = packages
        .filter(|package| package.path != ".")
        .filter_map(|package| {
            let place = Place {
                workspace: Some(workspace.root.clone()),
                upstream: upstream.remove(&package.name)?,
            };
            Some((workspace.abs(package), place))
        });
    Some(places.collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Task,
    Pipeline,
}

impl Kind {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Pipeline => "pipeline",
        }
    }
}

#[derive(Debug)]
pub(crate) struct Graph {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) description: Option<String>,
    pub(crate) parallel: usize,
    pub(crate) fail_fast: bool,
    pub(crate) nodes: Vec<Node>,
    pub(crate) levels: Vec<Vec<usize>>,
    pub(crate) affected: Option<AffectedScope>,
}

#[derive(Debug, Clone)]
pub(crate) struct AffectedScope {
    pub(crate) base: String,
    pub(crate) flag: &'static str,
    pub(crate) all: bool,
    pub(crate) packages: BTreeSet<String>,
}

#[derive(Debug)]
pub(crate) struct Options<'a> {
    pub(crate) root: &'a Path,
    pub(crate) config: &'a Config,
    pub(crate) target: &'a str,
    pub(crate) only: &'a [String],
    pub(crate) affected: Option<&'a str>,
    pub(crate) parallel: Option<usize>,
    pub(crate) fail_fast: Option<bool>,
}

pub(crate) fn task_spec(config: &Config, name: &str) -> Option<Task> {
    config
        .tasks
        .get(name)
        .cloned()
        .or_else(|| Step::from_name(name).map(Task::builtin))
}

pub(crate) fn pipeline_spec(config: &Config, name: &str) -> Option<Pipeline> {
    config.pipelines.get(name).cloned().or_else(|| {
        (name == config::DEFAULT_PIPELINE && task_spec(config, name).is_none())
            .then(config::default_ci)
    })
}

pub(crate) fn known_targets(config: &Config) -> (Vec<String>, Vec<String>) {
    let mut pipelines: BTreeSet<String> = config.pipelines.keys().cloned().collect();
    if task_spec(config, config::DEFAULT_PIPELINE).is_none() {
        _ = pipelines.insert(config::DEFAULT_PIPELINE.to_owned());
    }
    let mut tasks: BTreeSet<String> = config.tasks.keys().cloned().collect();
    tasks.extend(Step::ALL.iter().map(|step| step.name().to_owned()));
    (pipelines.into_iter().collect(), tasks.into_iter().collect())
}

pub(crate) fn is_a_variable(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(|c: char| c.is_whitespace() || matches!(c, '=' | '#' | '*' | '$'))
}

pub(crate) fn validate(config: &Config) -> Result<()> {
    for (name, task) in &config.tasks {
        if task.run.is_some() && task.step.is_some() {
            bail!("task `{name}` sets both `run` and `step`; pick one");
        }
        if task.run.is_none() && (task.shell.is_some() || task.setup) {
            bail!("task `{name}` sets `shell` or `setup` without a `run`");
        }
        if !(task.creates.is_empty() || task.setup && task.inputs.is_some()) {
            bail!("task `{name}` sets `creates`, which needs `setup = true` and `inputs`");
        }
        if let Some(Workspaces::Only(only)) = &task.workspaces {
            for pattern in only {
                if pattern.starts_with('!') {
                    bail!(
                        "`{pattern}` in `workspaces` of task `{name}` leaves out nothing; list the packages to run in instead"
                    );
                }
                drop(Glob::new(pattern).with_context(|| {
                    format!("bad glob `{pattern}` in `workspaces` of task `{name}`")
                })?);
            }
        }
        if task.setup && !task.outputs.is_empty() {
            bail!(
                "task `{name}` sets both `setup` and `outputs`; a setup task is never restored from the cache"
            );
        }
        if let Some(address) = &task.serves {
            if task.run.is_none()
                || task.setup
                || task.cache == Some(true)
                || !task.outputs.is_empty()
                || task.inputs.is_some()
            {
                bail!(
                    "task `{name}` sets `serves`, which needs a `run` that keeps running, and takes no `setup`, `inputs`, `outputs` or `cache = true`"
                );
            }
            crate::deploy::check::address(address)
                .with_context(|| format!("`serves` of task `{name}`"))?;
        }
        if let Some(bad) = task.needs_env.iter().find(|name| !is_a_variable(name)) {
            bail!("`{bad}` in `needs_env` of task `{name}` is not the name of a variable");
        }
        if task.step.is_none() && !task.args.is_empty() {
            bail!("task `{name}` sets `args` without a `step`");
        }
        if let Some(cwd) = &task.cwd
            && task.per_package()
        {
            bail!(
                "task `{name}` sets both `cwd` ({cwd}) and `workspaces`; workspace tasks run in each package"
            );
        }
    }
    for name in config.pipelines.keys() {
        if config.tasks.contains_key(name) {
            bail!("`{name}` is both a task and a pipeline; rename one");
        }
    }
    Ok(())
}

struct Builder<'a> {
    root: &'a Path,
    config: &'a Config,
    workspace: Option<Workspace>,
    selected: Option<BTreeSet<String>>,
    nodes: Vec<Node>,
    index: BTreeMap<String, usize>,
    visiting: Vec<String>,
    picked: Vec<Picked>,
    upstream: Option<BTreeMap<String, Arc<[Arc<Upstream>]>>>,
    without_circles: Option<BTreeMap<String, Vec<String>>>,
    placed: BTreeMap<PathBuf, Places>,
    settled: BTreeMap<PathBuf, Place>,
}

type Picked = (Option<Workspaces>, Rc<[(String, PathBuf)]>);

impl std::fmt::Debug for Builder<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Builder")
            .field("nodes", &self.nodes.len())
            .finish()
    }
}

impl Builder<'_> {
    fn workspace(&mut self) -> Result<&Workspace> {
        if self.workspace.is_none() {
            let loaded = Workspace::load(self.root)
                .context("a task sets `workspaces`, but rasp found no monorepo workspace here")?;
            self.workspace = Some(loaded);
        }
        self.workspace.as_ref().context("workspace failed to load")
    }

    fn spec(&self, name: &str) -> Result<Task> {
        task_spec(self.config, name).with_context(|| {
            let (_, tasks) = known_targets(self.config);
            format!("unknown task `{name}`; known tasks: {}", tasks.join(", "))
        })
    }

    fn packages_for(&mut self, spec: &Task) -> Result<Rc<[(String, PathBuf)]>> {
        let only = match &spec.workspaces {
            Some(Workspaces::Only(only)) => only.as_slice(),
            _ => &[],
        };
        let is_every = !matches!(spec.workspaces, Some(Workspaces::Only(_)));
        if let Some((_, known)) = self
            .picked
            .iter()
            .find(|(listed, _)| *listed == spec.workspaces)
        {
            return Ok(Rc::clone(known));
        }
        let patterns: Vec<(&String, Option<GlobMatcher>)> = only
            .iter()
            .map(|pattern| {
                (
                    pattern,
                    Glob::new(pattern).ok().map(|glob| glob.compile_matcher()),
                )
            })
            .collect();
        let workspace = self.workspace()?;
        let picked: Rc<[(String, PathBuf)]> = workspace
            .packages
            .iter()
            .filter(|package| {
                if is_every {
                    return package.path != "." || package.kinds.iter().any(|kind| !kind.is_js());
                }
                let mut names = std::iter::once(&package.name).chain(&package.aliases);
                names.any(|name| {
                    patterns.iter().any(|(pattern, glob)| {
                        *pattern == name
                            || **pattern == package.path
                            || glob.as_ref().is_some_and(|glob| {
                                glob.is_match(name) || glob.is_match(&package.path)
                            })
                    })
                })
            })
            .map(|package| (package.name.clone(), workspace.abs(package)))
            .collect();
        self.picked
            .push((spec.workspaces.clone(), Rc::clone(&picked)));
        Ok(picked)
    }

    fn select(
        &mut self,
        requested: &[String],
        packages: &mut BTreeSet<String>,
        changed: &[PathBuf],
    ) -> Result<()> {
        let mut asked = BTreeSet::new();
        for name in requested {
            asked.extend(self.expand(name, true)?);
        }
        let nodes = std::mem::take(&mut self.nodes);
        self.index.clear();
        let mut touched: Vec<bool> = Vec::with_capacity(nodes.len());
        for node in &nodes {
            let is_in_a_touched_package = node
                .package
                .as_ref()
                .is_some_and(|package| packages.contains(package));
            let needs_a_touched_task = || {
                let mut deps = node.deps.iter();
                deps.any(|dep| touched.get(*dep).copied().unwrap_or(false))
            };
            let is_touched = is_in_a_touched_package
                || needs_a_touched_task()
                || touched::names_one_of(node, changed)?;
            touched.push(is_touched);
        }
        let mut selected = BTreeSet::new();
        for (index, (node, is_touched)) in nodes.into_iter().zip(touched).enumerate() {
            if is_touched && asked.contains(&index) {
                packages.extend(node.package);
                _ = selected.insert(node.id);
            }
        }
        self.selected = Some(selected);
        Ok(())
    }

    fn package_dir(&mut self, package: &str) -> Result<PathBuf> {
        let workspace = self.workspace()?;
        workspace
            .packages
            .iter()
            .find(|p| p.name == package || p.aliases.iter().any(|a| a == package))
            .map(|p| workspace.abs(p))
            .with_context(|| format!("no workspace package named `{package}`"))
    }

    fn package_name(&mut self, package: &str) -> Result<String> {
        let workspace = self.workspace()?;
        workspace
            .packages
            .iter()
            .find(|p| p.name == package || p.aliases.iter().any(|a| a == package))
            .map(|p| p.name.clone())
            .with_context(|| format!("no workspace package named `{package}`"))
    }

    fn package_dependencies(&mut self, package: &str, comes_back: bool) -> Result<Vec<String>> {
        if comes_back {
            if self.without_circles.is_none() {
                self.without_circles = Some(self.workspace()?.without_circles());
            }
            let known = self.without_circles.as_ref();
            let needed = known.and_then(|all| all.get(package));
            return Ok(needed.map_or_default(Vec::clone));
        }
        let workspace = self.workspace()?;
        Ok(workspace
            .packages
            .iter()
            .find(|p| p.name == package)
            .map_or_default(|p| p.dependencies.clone()))
    }

    fn leads_to(&self, from: &str, to: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut left = vec![from.to_owned()];
        while let Some(name) = left.pop() {
            if name == to {
                return true;
            }
            let task = task_spec(self.config, &name);
            if seen.insert(name) {
                left.extend(task.into_iter().flat_map(|task| task.deps).map(|dep| {
                    let name = dep.split('#').next().unwrap_or_default();
                    name.trim_start_matches('^').to_owned()
                }));
            }
        }
        false
    }

    fn upstream(&mut self, package: &str) -> Result<Arc<[Arc<Upstream>]>> {
        if self.upstream.is_none() {
            self.upstream = Some(self.workspace()?.upstream());
        }
        let known = self.upstream.as_ref().and_then(|all| all.get(package));
        Ok(known.map_or_default(Arc::clone))
    }

    fn place(&mut self, dir: &Path) -> Place {
        if let Some(known) = self.settled.get(dir) {
            return known.clone();
        }
        let found = self.place_of(dir);
        drop(self.settled.insert(dir.to_path_buf(), found.clone()));
        found
    }

    fn place_of(&mut self, dir: &Path) -> Place {
        let mut is_past = false;
        let above = dir.ancestors().take_while(|folder| {
            let is_wanted = !is_past;
            is_past |= folder.join(".git").exists();
            is_wanted
        });
        let Some(root) = above
            .skip(1)
            .find(|above| workspaces::detect::declares(above))
        else {
            return Place::default();
        };
        let places = match self.placed.entry(root.to_path_buf()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => {
                let found = places(new.key()).unwrap_or_default();
                new.insert(found)
            }
        };
        places.get(dir).cloned().unwrap_or_default()
    }

    fn expand(&mut self, name: &str, top_level: bool) -> Result<Vec<usize>> {
        if let Some((task, package)) = name.split_once('#') {
            let spec = self.spec(task)?;
            if !spec.per_package() {
                bail!("`{name}` names a package, but task `{task}` does not set `workspaces`");
            }
            let package = self.package_name(package)?;
            let dir = self.package_dir(&package)?;
            return Ok(vec![self.instance(task, Some((package, dir)))?]);
        }
        let spec = self.spec(name)?;
        if spec.per_package() {
            let packages = self.packages_for(&spec)?;
            if let Some(Workspaces::Only(only)) = &spec.workspaces
                && packages.is_empty()
            {
                bail!(
                    "no workspace package is named or placed like {} in `workspaces` of task `{name}`; `rasp workspaces` lists them",
                    only.iter()
                        .map(|pattern| format!("`{pattern}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            let selected = self.selected.clone().filter(|_| top_level);
            packages
                .iter()
                .filter(|(package, _)| {
                    let id = format!("{name}#{package}");
                    selected.as_ref().is_none_or(|all| all.contains(&id))
                })
                .map(|package| self.instance(name, Some(package.clone())))
                .collect()
        } else {
            Ok(vec![self.instance(name, None)?])
        }
    }

    fn instance(&mut self, task: &str, package: Option<(String, PathBuf)>) -> Result<usize> {
        let id = match &package {
            Some((name, _)) => format!("{task}#{name}"),
            None => task.to_owned(),
        };
        if let Some(index) = self.index.get(&id) {
            return Ok(*index);
        }
        if self.visiting.contains(&id) {
            let mut cycle = self.visiting.clone();
            cycle.push(id);
            bail!("task dependency cycle: {}", cycle.join(" -> "));
        }
        self.visiting.push(id.clone());
        let spec = self.spec(task)?;
        let dir = match (&package, &spec.cwd) {
            (Some((_, dir)), _) => dir.clone(),
            (None, Some(cwd)) => self.root.join(cwd),
            (None, None) => self.root.to_path_buf(),
        };
        let mut deps = BTreeSet::new();
        for dep in &spec.deps {
            for index in self.dependency(task, &id, package.as_ref().map(|p| p.0.as_str()), dep)? {
                _ = deps.insert(index);
            }
        }
        drop(self.visiting.pop());
        let place = match &package {
            Some((name, _)) => Place {
                upstream: self.upstream(name)?,
                workspace: Some(self.workspace()?.root.clone()),
            },
            None => self.place(&dir),
        };
        let index = self.nodes.len();
        self.nodes.push(Node {
            id: id.clone(),
            task: task.to_owned(),
            package: package.map(|p| p.0),
            dir,
            spec,
            deps: deps.into_iter().collect(),
            upstream: place.upstream,
            workspace: place.workspace,
        });
        _ = self.index.insert(id, index);
        Ok(index)
    }

    fn dependency(
        &mut self,
        task: &str,
        id: &str,
        package: Option<&str>,
        dep: &str,
    ) -> Result<Vec<usize>> {
        if let Some(upstream) = dep.strip_prefix('^') {
            let Some(package) = package else {
                bail!(
                    "task `{task}` depends on `{dep}`, but `^` only works in tasks that set `workspaces`"
                );
            };
            let spec = self.spec(upstream)?;
            if !spec.per_package() {
                bail!("`{dep}` in `{id}` needs task `{upstream}` to set `workspaces`");
            }
            let mut found = Vec::new();
            let allowed = self.packages_for(&spec)?;
            let mut seen = BTreeSet::from([package.to_owned()]);
            let comes_back = self.leads_to(upstream, task);
            let mut queue = self.package_dependencies(package, comes_back)?;
            while let Some(dependency) = queue.pop() {
                if !seen.insert(dependency.clone()) {
                    continue;
                }
                if let Some(allowed) = allowed.iter().find(|(name, _)| *name == dependency) {
                    found.push(self.instance(upstream, Some(allowed.clone()))?);
                } else {
                    queue.extend(self.package_dependencies(&dependency, comes_back)?);
                }
            }
            return Ok(found);
        }
        if dep.contains('#') {
            return self.expand(dep, false);
        }
        let spec = self.spec(dep)?;
        match (spec.per_package(), package) {
            (true, Some(package)) => {
                let allowed = self.packages_for(&spec)?;
                match allowed.iter().find(|(name, _)| name == package) {
                    Some(found) => Ok(vec![self.instance(dep, Some(found.clone()))?]),
                    None => Ok(Vec::new()),
                }
            }
            _ => self.expand(dep, false),
        }
    }
}

fn levels(nodes: &[Node]) -> Result<Vec<Vec<usize>>> {
    let mut depth = vec![None::<usize>; nodes.len()];
    let mut remaining: BTreeSet<usize> = (0..nodes.len()).collect();
    while !remaining.is_empty() {
        let mut progressed = false;
        for index in remaining.clone() {
            let Some(node) = nodes.get(index) else {
                continue;
            };
            let resolved: Option<Vec<usize>> = node
                .deps
                .iter()
                .map(|dep| depth.get(*dep).copied().flatten())
                .collect();
            if let Some(dep_depths) = resolved {
                let level = dep_depths.iter().map(|d| d + 1).max().unwrap_or(0);
                if let Some(slot) = depth.get_mut(index) {
                    *slot = Some(level);
                }
                _ = remaining.remove(&index);
                progressed = true;
            }
        }
        if !progressed {
            let stuck: Vec<&str> = remaining
                .iter()
                .filter_map(|i| nodes.get(*i))
                .map(|n| n.id.as_str())
                .collect();
            bail!("task dependency cycle among {}", stuck.join(", "));
        }
    }
    let max = depth.iter().flatten().copied().max().map_or(0, |m| m + 1);
    let mut levels = vec![Vec::new(); max];
    for (index, level) in depth.iter().enumerate() {
        if let Some(level) = level
            && let Some(bucket) = levels.get_mut(*level)
        {
            bucket.push(index);
        }
    }
    for bucket in &mut levels {
        bucket.sort_by(|a, b| {
            let name = |i: &usize| nodes.get(*i).map_or_default(|n| n.id.clone());
            name(a).cmp(&name(b))
        });
    }
    Ok(levels)
}

fn default_parallel() -> usize {
    std::thread::available_parallelism().map_or(2, std::num::NonZero::get)
}

pub(crate) fn build(options: &Options<'_>) -> Result<Graph> {
    validate(options.config)?;
    let (kind, requested, description, parallel, fail_fast) = if let Some(pipeline) =
        pipeline_spec(options.config, options.target)
    {
        (
            Kind::Pipeline,
            pipeline.tasks.clone(),
            pipeline.description.clone(),
            pipeline.parallel,
            pipeline.fail_fast.unwrap_or(true),
        )
    } else if options.target.contains('#') || task_spec(options.config, options.target).is_some() {
        let description = task_spec(
            options.config,
            options.target.split('#').next().unwrap_or_default(),
        )
        .and_then(|t| t.description);
        (
            Kind::Task,
            vec![options.target.to_owned()],
            description,
            None,
            true,
        )
    } else {
        let (pipelines, tasks) = known_targets(options.config);
        bail!(
            "no task or pipeline named `{}`; pipelines: {}; tasks: {}",
            options.target,
            pipelines.join(", "),
            tasks.join(", ")
        );
    };
    let requested = if options.only.is_empty() {
        requested
    } else {
        options.only.to_vec()
    };
    let mut builder = Builder {
        root: options.root,
        config: options.config,
        workspace: None,
        selected: None,
        nodes: Vec::new(),
        index: BTreeMap::new(),
        visiting: Vec::new(),
        picked: Vec::new(),
        upstream: None,
        without_circles: None,
        placed: BTreeMap::new(),
        settled: BTreeMap::new(),
    };
    let mut affected = None;
    if let Some(base) = options.affected {
        let needs_workspace = requested.iter().any(|name| {
            task_spec(options.config, name.split('#').next().unwrap_or_default())
                .is_some_and(|t| t.per_package())
        }) || options.config.tasks.values().any(Task::per_package);
        if needs_workspace {
            let workspace = builder.workspace()?;
            let found = workspaces::affected(workspace, base)?;
            let mut packages: BTreeSet<String> = found
                .packages
                .iter()
                .filter_map(|i| workspace.packages.get(*i))
                .map(|p| p.name.clone())
                .collect();
            if !found.all {
                builder.select(&requested, &mut packages, &found.changed)?;
            }
            affected = Some(AffectedScope {
                base: base.to_owned(),
                flag: "--affected",
                all: found.all,
                packages,
            });
        } else {
            affected = Some(AffectedScope {
                base: base.to_owned(),
                flag: if Workspace::load(options.root).is_ok() {
                    "--affected"
                } else {
                    "--changed"
                },
                all: false,
                packages: BTreeSet::new(),
            });
        }
    }
    for name in &requested {
        drop(builder.expand(name, true)?);
    }
    let nodes = builder.nodes;
    let levels = levels(&nodes)?;
    let (name, kind, description) = if options.only.is_empty() {
        (options.target.to_owned(), kind, description)
    } else {
        (options.only.join(", "), Kind::Task, None)
    };
    Ok(Graph {
        name,
        kind,
        description,
        parallel: options
            .parallel
            .or(parallel)
            .unwrap_or_else(default_parallel)
            .max(1),
        fail_fast: options.fail_fast.unwrap_or(fail_fast),
        nodes,
        levels,
        affected,
    })
}
