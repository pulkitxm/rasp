use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use quick_xml::events::Event;
use quick_xml::reader::Reader;

use super::build_scripts::text_of;
use super::checkstyle_config::maven_value;

#[derive(Debug, Default)]
struct Execution {
    id: String,
    is_off: bool,
    is_alone: bool,
    values: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
struct Declaration {
    artifact: String,
    profile: Option<usize>,
    is_managed: bool,
    values: BTreeMap<String, String>,
    executions: Vec<Execution>,
}

#[derive(Debug, Default)]
pub(super) struct Pom {
    own: BTreeMap<String, String>,
    executions: BTreeMap<String, Execution>,
    in_active_profiles: BTreeSet<String>,
    properties: BTreeMap<String, String>,
}

impl Pom {
    pub(super) fn read(
        path: &Path,
        root: &Path,
        artifact: &str,
        known: &[(&str, &str)],
    ) -> Option<Self> {
        let text = rasp_write::own_text(path)?;
        let is_set = |(name, _): &(&str, &str)| text.contains(&format!("<{name}>"));
        if !text.contains(artifact) && !known.iter().any(is_set) {
            return None;
        }
        let (mut declarations, active, properties) = declarations(&text)?;
        declarations.retain(|found| found.artifact == artifact);
        let (in_profiles, mut own): (Vec<_>, Vec<_>) = declarations
            .into_iter()
            .partition(|found| found.profile.is_some());
        let in_active_profiles: BTreeSet<String> = in_profiles
            .into_iter()
            .filter(|found| {
                found
                    .profile
                    .is_some_and(|profile| active.contains(&profile))
            })
            .flat_map(|found| {
                let inner = found.executions.into_iter().flat_map(|run| run.values);
                found.values.into_iter().chain(inner).map(|(name, _)| name)
            })
            .collect();
        let has_properties = known.iter().any(|(name, _)| properties.contains_key(*name));
        if own.is_empty() && in_active_profiles.is_empty() && !has_properties {
            return None;
        }
        own.sort_by_key(|found| !found.is_managed);
        let mut pom = Self {
            in_active_profiles,
            ..Self::default()
        };
        for found in own {
            pom.own.extend(found.values);
            for run in found.executions {
                let known = pom.executions.entry(run.id.clone()).or_default();
                known.is_off = run.is_off;
                known.is_alone |= run.is_alone;
                known.values.extend(run.values);
            }
        }
        pom.properties = properties;
        let expand = |values: &mut BTreeMap<String, String>| {
            for value in values.values_mut() {
                let full = if value.contains("${") {
                    maven_value(root, &text, value)
                } else {
                    std::mem::take(value)
                };
                full.trim_matches(|c: char| c == ',' || c.is_whitespace())
                    .clone_into(value);
            }
        };
        expand(&mut pom.own);
        expand(&mut pom.properties);
        for run in pom.executions.values_mut() {
            expand(&mut run.values);
        }
        Some(pom)
    }

    pub(super) fn values(&self, name: &str) -> BTreeSet<Option<String>> {
        let own = self.own.get(name).cloned();
        let running = self.executions.values().filter(|run| !run.is_off);
        let found: BTreeSet<Option<String>> = running
            .map(|run| {
                let inherited = || own.clone().filter(|_| !run.is_alone);
                run.values.get(name).cloned().or_else(inherited)
            })
            .collect();
        if found.is_empty() {
            return BTreeSet::from([own]);
        }
        found
    }

    pub(super) fn property(&self, name: &str) -> Option<String> {
        self.properties.get(name).cloned()
    }

    pub(super) fn set_by_an_active_profile(
        &self,
        is_wanted: impl Fn(&str) -> bool,
    ) -> BTreeSet<String> {
        let names = self.in_active_profiles.iter();
        names.filter(|name| is_wanted(name)).cloned().collect()
    }

    pub(super) fn set(&self, is_wanted: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        let running = self.executions.values().filter(|run| !run.is_off);
        let in_profiles = self.in_active_profiles.iter();
        self.own
            .iter()
            .chain(running.flat_map(|run| &run.values))
            .map(|(name, value)| (name.clone(), value.clone()))
            .chain(in_profiles.map(|name| (name.clone(), String::new())))
            .filter(|(name, _)| is_wanted(name))
            .collect()
    }
}

const RULES: &str = "checkstyleRules";

const MOST_PARENTS: usize = 20;

pub(super) fn parents(pom: &Path) -> Vec<PathBuf> {
    std::iter::successors(parent(pom), |pom| parent(pom))
        .take(MOST_PARENTS)
        .collect()
}

fn parent(pom: &Path) -> Option<PathBuf> {
    let known = lineage(&text_of(pom).ok()?)?;
    let name = known.get("project/parent/artifactId")?;
    let path = known
        .get("project/parent/relativePath")
        .map_or("../pom.xml", String::as_str);
    let path = pom
        .parent()?
        .join(Some(path).filter(|path| !path.is_empty())?);
    let path = if path.is_dir() {
        path.join("pom.xml")
    } else {
        path
    };
    let found = lineage(&text_of(&path).ok()?)?;
    let group = found
        .get("project/groupId")
        .or_else(|| found.get("project/parent/groupId"));
    let is_meant = found.get("project/artifactId") == Some(name)
        && group == known.get("project/parent/groupId");
    is_meant
        .then(|| crate::canonical::simple(&path).ok())
        .flatten()
}

pub(super) struct Published {
    pub(super) name: String,
    pub(super) pom: PathBuf,
}

pub(super) fn published_parent(pom: &Path) -> Option<Published> {
    let text = text_of(pom).ok()?;
    if !text.contains("<parent>") || parent(pom).is_some() {
        return None;
    }
    let known = lineage(&text)?;
    let part = |name: &str| {
        let part = known.get(&format!("project/parent/{name}"))?;
        let is_plain = !part.is_empty() && !part.contains(['/', '\\', '$', ':', '[', '(']);
        (is_plain && !part.starts_with('.')).then_some(part.as_str())
    };
    let (group, artifact, version) = (part("groupId")?, part("artifactId")?, part("version")?);
    let mut folder = std::env::home_dir()?.join(".m2").join("repository");
    folder.extend(group.split('.'));
    Some(Published {
        name: format!("{group}:{artifact}:{version}"),
        pom: folder
            .join(artifact)
            .join(version)
            .join(format!("{artifact}-{version}.pom")),
    })
}

fn lineage(text: &str) -> Option<BTreeMap<String, String>> {
    let mut reader = Reader::from_str(text);
    let mut open: Vec<String> = Vec::new();
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    loop {
        match reader.read_event().ok()? {
            Event::Eof => return Some(found),
            Event::Start(start) => {
                open.push(start.local_name().as_ref().to_owned());
                if open.len() < 4 {
                    drop(found.insert(open.join("/"), String::new()));
                }
            }
            Event::Empty(start) if open.len() < 3 => {
                let name = start.local_name().as_ref().to_owned();
                drop(found.insert(format!("{}/{name}", open.join("/")), String::new()));
            }
            Event::End(_) => drop(open.pop()),
            Event::Text(value) if open.len() < 4 => {
                if let Some(known) = found.get_mut(&open.join("/")) {
                    known.push_str(value.trim());
                }
            }
            _ => {}
        }
    }
}

type Declarations = (Vec<Declaration>, HashSet<usize>, BTreeMap<String, String>);

fn declarations(text: &str) -> Option<Declarations> {
    let mut reader = Reader::from_str(text);
    let mut open: Vec<String> = Vec::new();
    let mut found: Vec<Declaration> = Vec::new();
    let mut active = HashSet::new();
    let mut properties = BTreeMap::new();
    let mut profiles = 0_usize;
    let mut plugin: Option<Declaration> = None;
    loop {
        match reader.read_event().ok()? {
            Event::Eof => return Some((found, active, properties)),
            Event::Start(start) => {
                let name = start.local_name().as_ref().to_owned();
                let is_in = |name: &str| open.iter().any(|open| open == name);
                let is_alone = name == "configuration"
                    && start.attributes().flatten().any(|attribute| {
                        attribute.key.as_ref() == "combine.self" && &*attribute.value == "override"
                    });
                if is_alone
                    && open.last().is_some_and(|parent| parent == "execution")
                    && let Some(run) = plugin.as_mut().and_then(|all| all.executions.last_mut())
                {
                    run.is_alone = true;
                }
                match name.as_str() {
                    "profile" => profiles += 1,
                    "plugin" if !is_in("reporting") => {
                        plugin = Some(Declaration {
                            profile: is_in("profile").then_some(profiles),
                            is_managed: is_in("pluginManagement"),
                            ..Declaration::default()
                        });
                    }
                    "execution" => {
                        if let Some(plugin) = &mut plugin {
                            plugin.executions.push(Execution::default());
                        }
                    }
                    _ => {}
                }
                if let Some(plugin) = &mut plugin
                    && open.last().is_some_and(|parent| parent == RULES)
                {
                    record(plugin, &open, &name);
                }
                open.push(name);
            }
            Event::End(_) => {
                let closed = open.pop();
                if closed.as_deref() == Some("plugin") {
                    found.extend(plugin.take());
                } else if let Some(plugin) = &mut plugin {
                    record(plugin, &open, ",");
                }
            }
            Event::Text(value) => {
                read(&open, &value, &mut plugin, &mut properties);
                let value = value.trim();
                let is_active = match open.as_slice() {
                    [.., name] if name == "activeByDefault" => value == "true",
                    [.., activation, property, name]
                        if activation == "activation" && property == "property" =>
                    {
                        name == "name" && value.starts_with('!')
                    }
                    _ => false,
                };
                if is_active {
                    _ = active.insert(profiles);
                }
            }
            Event::CData(value) => read(&open, &value, &mut plugin, &mut properties),
            Event::Comment(_) => read(&open, "\n", &mut plugin, &mut properties),
            Event::GeneralRef(name) => {
                let text = match &*name {
                    "amp" => "&".to_owned(),
                    "apos" => "'".to_owned(),
                    "gt" => ">".to_owned(),
                    "lt" => "<".to_owned(),
                    "quot" => "\"".to_owned(),
                    _ => match name.resolve_char_ref() {
                        Ok(Some(letter)) => letter.to_string(),
                        _ => format!("${{{name}}}", name = &*name),
                    },
                };
                read(&open, &text, &mut plugin, &mut properties);
            }
            _ => {}
        }
    }
}

fn read(
    open: &[String],
    value: &str,
    plugin: &mut Option<Declaration>,
    properties: &mut BTreeMap<String, String>,
) {
    if let [project, all, name] = open
        && project == "project"
        && all == "properties"
    {
        properties.entry(name.clone()).or_default().push_str(value);
    }
    let Some(plugin) = plugin else {
        return;
    };
    match open {
        [.., parent, name] if parent == "plugin" && name == "artifactId" => {
            plugin.artifact.push_str(value.trim());
        }
        [.., parent, name] if parent == "execution" => {
            if let Some(run) = plugin.executions.last_mut() {
                match name.as_str() {
                    "id" => run.id.push_str(value.trim()),
                    "phase" => run.is_off |= value.trim() == "none",
                    _ => {}
                }
            }
        }
        _ => record(plugin, open, value),
    }
}

fn record(plugin: &mut Declaration, open: &[String], value: &str) {
    let Some(at) = open.iter().rposition(|name| name == "configuration") else {
        return;
    };
    let Some(name) = open.get(at + 1) else {
        return;
    };
    let is_execution = at
        .checked_sub(1)
        .and_then(|parent| open.get(parent))
        .is_some_and(|parent| parent == "execution");
    let values = if is_execution {
        plugin.executions.last_mut().map(|run| &mut run.values)
    } else {
        Some(&mut plugin.values)
    };
    if let Some(values) = values {
        values.entry(name.clone()).or_default().push_str(value);
    }
}
