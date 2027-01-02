use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use clap::ValueEnum;

use super::parts::{self, Edited, Part, SHARED};
use super::section::{self, Removed};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub(crate) enum Target {
    Claude,
    Codex,
    Cursor,
    Gemini,
    Windsurf,
    Cline,
    Zed,
    Copilot,
    Opencode,
    Qwen,
    All,
}

impl Target {
    const EVERY: [Self; 10] = [
        Self::Claude,
        Self::Codex,
        Self::Cursor,
        Self::Gemini,
        Self::Windsurf,
        Self::Cline,
        Self::Zed,
        Self::Copilot,
        Self::Opencode,
        Self::Qwen,
    ];

    const fn markers(self) -> &'static [&'static str] {
        match self {
            Self::Claude | Self::All => &[".claude"],
            Self::Codex => &[".codex"],
            Self::Cursor => &[".cursor"],
            Self::Gemini => &[".gemini"],
            Self::Windsurf => &[".windsurf"],
            Self::Cline => &[".clinerules"],
            Self::Zed => &[".zed"],
            Self::Copilot => &[".github/copilot-instructions.md"],
            Self::Opencode => &[".opencode", "opencode.json", "opencode.jsonc"],
            Self::Qwen => &[".qwen"],
        }
    }

    fn is_used_in(self, root: &Path) -> bool {
        self.markers()
            .iter()
            .any(|marker| root.join(marker).exists())
    }
}

pub(crate) fn resolve(root: &Path, requested: &[Target]) -> Vec<Target> {
    let mut targets: Vec<Target> = if requested.contains(&Target::All) {
        Target::EVERY.to_vec()
    } else if requested.is_empty() {
        Target::EVERY
            .into_iter()
            .filter(|t| *t == Target::Claude || t.is_used_in(root))
            .collect()
    } else {
        requested.to_vec()
    };
    targets.sort();
    targets.dedup();
    targets
}

struct Edit {
    file: String,
    before: Option<String>,
    text: Option<String>,
    executable: bool,
}

#[derive(Default)]
struct Plan {
    is_incomplete: bool,
    edits: Vec<Edit>,
    changes: Vec<String>,
    kept: Vec<String>,
}

impl Plan {
    fn add(&mut self, root: &Path, part: Part) -> Result<()> {
        match part {
            Part::Json(mut settings) => {
                if !root.join(settings.file).exists()
                    && let Some(file) = settings
                        .alternatives
                        .iter()
                        .find(|file| root.join(file).exists())
                {
                    settings.file = file;
                }
                let text = read_text(root, settings.file)?;
                let edited = settings.add(&text, &mut self.changes)?;
                self.edit(root, settings.file, &text, edited)
            }
            Part::CodexServer(file) => {
                let text = read_text(root, file)?;
                let edited = parts::add_codex_server(file, &text, &mut self.changes)?;
                self.edit(root, file, &text, edited)
            }
            Part::Owned {
                file,
                content,
                executable,
            } => {
                if root.join(&file).exists() {
                    let text = read_text(root, &file).unwrap_or_default();
                    if is_as_written(root, &file, &text, &content) {
                        return Ok(());
                    }
                    if parts::is_of_an_older_release(&text) {
                        self.changes.push(format!("{file}: updated"));
                        let content = keep_formatted(root, &file, "", content);
                        return self.push(root, file, Some(text), Some(content), executable);
                    }
                    self.kept.push(format!(
                        "{file}: kept, because it is not the file this version of rasp writes; to get that one, delete it and run this again"
                    ));
                    return Ok(());
                }
                self.changes.push(format!("{file}: created"));
                let content = keep_formatted(root, &file, "", content);
                self.push(root, file, None, Some(content), executable)
            }
            Part::Section(file) => {
                match editable(root, &file) {
                    Ok(text) => {
                        if let Some(added) = section::add(&text) {
                            self.changes
                                .push(format!("{file}: added a section about `rasp ci`"));
                            let added = keep_formatted(root, &file, &text, added);
                            let before = root.join(&file).exists().then_some(text);
                            self.push(root, file, before, Some(added), false)?;
                        }
                    }
                    Err(why) => {
                        self.is_incomplete = true;
                        self.kept
                            .push(format!("{file}: not changed, because it {why}"));
                    }
                }
                Ok(())
            }
        }
    }

    fn remove(&mut self, root: &Path, part: Part) -> Result<()> {
        match part {
            Part::Json(mut settings) => {
                for file in
                    std::iter::once(settings.file).chain(settings.alternatives.iter().copied())
                {
                    settings.file = file;
                    let text = read_text(root, file)?;
                    if text.trim().is_empty() {
                        continue;
                    }
                    let edited = settings.remove(&text, &mut self.changes)?;
                    self.edit(root, file, &text, edited)?;
                }
                Ok(())
            }
            Part::CodexServer(file) => {
                let text = read_text(root, file)?;
                let edited = parts::remove_codex_server(file, &text, &mut self.changes)?;
                self.edit(root, file, &text, edited)
            }
            Part::Owned { file, content, .. } => {
                if !root.join(&file).exists() {
                    return Ok(());
                }
                let text = read_text(root, &file)?;
                let is_ours = is_as_written(root, &file, &text, &content)
                    || parts::is_of_an_older_release(&text);
                if !is_ours {
                    self.kept.push(format!(
                        "{file}: kept, because it is not the file this version of rasp writes; delete it if you no longer want it"
                    ));
                    return Ok(());
                }
                if is_in_the_skills_lock(root, &file) {
                    self.kept.push(format!(
                        "{file}: kept, because `npx skills` installed it; `npx skills remove` takes it out"
                    ));
                    return Ok(());
                }
                self.changes.push(format!("{file}: removed"));
                self.push(root, file, Some(text), None, false)
            }
            Part::Section(file) => self.remove_section(root, file),
        }
    }

    fn remove_section(&mut self, root: &Path, file: String) -> Result<()> {
        let text = match editable(root, &file) {
            Ok(text) => text,
            Err(why) => {
                if holds_section(root, &file) {
                    self.kept
                        .push(format!("{file}: not changed, because it {why}"));
                }
                return Ok(());
            }
        };
        match section::remove(&text) {
            Removed::Nothing => Ok(()),
            Removed::Changed => {
                self.kept.push(format!(
                    "{file}: kept its section about `rasp ci`, because it is not the one this version of rasp writes; delete it if you no longer want it"
                ));
                Ok(())
            }
            Removed::Text(rest) => {
                self.changes
                    .push(format!("{file}: removed the section about `rasp ci`"));
                let is_empty = rest.trim_start_matches('\u{feff}').trim().is_empty();
                self.push(root, file, Some(text), (!is_empty).then_some(rest), false)
            }
        }
    }

    fn edit(&mut self, root: &Path, file: &str, before: &str, edited: Edited) -> Result<()> {
        let text = match edited {
            Edited::Unchanged => return Ok(()),
            Edited::Empty(text) if root.join(file).is_symlink() => Some(text.to_owned()),
            Edited::Empty(_) => None,
            Edited::Text(text) => Some(keep_formatted(root, file, before, text)),
        };
        let before = root.join(file).exists().then(|| before.to_owned());
        self.push(root, file.to_owned(), before, text, false)
    }

    fn push(
        &mut self,
        root: &Path,
        file: String,
        before: Option<String>,
        text: Option<String>,
        executable: bool,
    ) -> Result<()> {
        stays_inside(root, &file)?;
        self.edits.push(Edit {
            file,
            before,
            text,
            executable,
        });
        Ok(())
    }

    fn apply(&self, root: &Path) -> Result<()> {
        for edit in &self.edits {
            let path = root.join(&edit.file);
            let Some(text) = &edit.text else {
                edit.before
                    .as_ref()
                    .map_or(Ok(()), |before| crate::write::remove(&path, before))
                    .with_context(|| format!("cannot remove {}", path.display()))?;
                remove_empty_parents(root, &path);
                continue;
            };
            write_file(&path, edit.before.as_deref(), text)?;
            if edit.executable {
                make_executable(&path)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn run(root: &Path, requested: &[Target], undo: bool) -> Result<ExitCode> {
    let mut plan = Plan::default();
    let targets = if undo && requested.is_empty() {
        Target::EVERY.to_vec()
    } else {
        resolve(root, requested)
    };
    let mut parts: Vec<Part> = Vec::new();
    for part in targets
        .iter()
        .flat_map(|target| parts_of(root, *target, undo))
    {
        if !parts.iter().any(|known| known.file() == part.file()) {
            parts.push(part);
        }
    }
    if !undo {
        let mut places = BTreeSet::new();
        parts.retain(|part| {
            !matches!(part, Part::Owned { .. }) || places.insert(place_of(root, part.file()))
        });
    }
    if undo {
        for file in links_to_others(root, &parts) {
            parts.retain(|part| part.file() != file);
        }
        for file in used_by_others(root, &targets, &parts) {
            parts.retain(|part| part.file() != file);
            plan.kept
                .push(format!("{file}: kept, because another agent uses it"));
        }
    }
    for part in parts {
        if undo {
            plan.remove(root, part)?;
        } else {
            plan.add(root, part)?;
        }
    }
    plan.apply(root)?;
    let mut out = std::io::stdout().lock();
    crate::footer::say(format!(
        "{} {}",
        if undo { "Removed" } else { "Wrote" },
        crate::style::plural(plan.changes.len(), "agent setting")
    ));
    for line in plan.changes.iter().chain(&plan.kept) {
        writeln!(out, "{line}")?;
    }
    if plan.changes.is_empty() && plan.kept.is_empty() {
        writeln!(
            out,
            "{}",
            if undo {
                "no rasp agent integration found, nothing changed"
            } else {
                "rasp agent integration already configured, nothing changed"
            }
        )?;
    }
    Ok(ExitCode::from(u8::from(plan.is_incomplete)))
}

fn is_as_written(root: &Path, file: &str, text: &str, content: &str) -> bool {
    parts::without_layout(text) == parts::without_layout(content)
        || keep_formatted(root, file, "", content.to_owned()) == text
}

fn is_in_the_skills_lock(root: &Path, file: &str) -> bool {
    let name = file
        .split_once("/skills/")
        .and_then(|(_, rest)| rest.split('/').next());
    let lock = std::fs::read(root.join("skills-lock.json")).ok();
    let lock = lock.and_then(|lock| serde_json::from_slice::<serde_json::Value>(&lock).ok());
    name.zip(lock)
        .is_some_and(|(name, lock)| lock.pointer(&format!("/skills/{name}")).is_some())
}

fn place_of(root: &Path, file: &str) -> PathBuf {
    let path = root.join(file);
    path.ancestors()
        .skip(1)
        .find_map(|folder| {
            let real = folder.canonicalize().ok()?;
            Some(real.join(path.strip_prefix(folder).ok()?))
        })
        .unwrap_or(path)
}

fn links_to_others(root: &Path, parts: &[Part]) -> Vec<String> {
    let Ok(root) = root.canonicalize() else {
        return Vec::new();
    };
    parts
        .iter()
        .filter(|part| matches!(part, Part::Owned { .. }))
        .filter(|part| {
            let path = root.join(part.file());
            path.canonicalize().is_ok_and(|real| {
                real != path && parts.iter().any(|other| root.join(other.file()) == real)
            })
        })
        .map(|part| part.file().to_owned())
        .collect()
}

fn parts_of(root: &Path, target: Target, undo: bool) -> Vec<Part> {
    let mut found = Vec::new();
    for part in parts::of(target) {
        let Part::Section(file) = part else {
            found.push(part);
            continue;
        };
        let mut places = section_places(root, &file);
        places.truncate(if undo { places.len() } else { 1 });
        found.extend(places.into_iter().map(Part::Section));
    }
    found
}

fn section_places(root: &Path, file: &str) -> Vec<String> {
    let mut places = Vec::new();
    let beside = ".claude/CLAUDE.md";
    let file = if file == "CLAUDE.md" && !root.join(file).exists() && root.join(beside).is_file() {
        beside
    } else {
        file
    };
    let includes_shared = file != SHARED
        && root.join(SHARED).is_file()
        && rasp_write::read_disk_to_string(root.join(file)).is_ok_and(|text| {
            text.split_whitespace()
                .any(|word| matches!(word, "@AGENTS.md" | "@./AGENTS.md" | "@../AGENTS.md"))
        });
    if includes_shared {
        places.push(real_name(root, SHARED));
    }
    places.push(real_name(root, file));
    places.dedup();
    places
}

fn real_name(root: &Path, file: &str) -> String {
    let real = || {
        let path = root.join(file).canonicalize().ok()?;
        let inside = path.strip_prefix(root.canonicalize().ok()?).ok()?;
        Some(inside.to_str()?.replace('\\', "/"))
    };
    real().unwrap_or_else(|| file.to_owned())
}

fn holds_section(root: &Path, file: &str) -> bool {
    rasp_write::read_disk_to_string(root.join(file)).is_ok_and(|text| section::is_in(&text))
}

fn editable(root: &Path, file: &str) -> Result<String, String> {
    if stays_inside(root, file).is_err() {
        return Err("leads outside the project".to_owned());
    }
    let path = root.join(file);
    match rasp_write::read_disk_to_string(&path) {
        Ok(_)
            if path
                .metadata()
                .is_ok_and(|meta| meta.permissions().readonly()) =>
        {
            Err("is read-only".to_owned())
        }
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("cannot be read: {error}")),
    }
}

fn used_by_others(root: &Path, targets: &[Target], parts: &[Part]) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for other in Target::EVERY {
        if targets.contains(&other) {
            continue;
        }
        let (shared, own): (Vec<_>, Vec<_>) = parts_of(root, other, true)
            .into_iter()
            .partition(|part| parts.iter().any(|known| known.file() == part.file()));
        let mut plan = Plan::default();
        let is_set_up = own
            .into_iter()
            .any(|part| plan.remove(root, part).is_err() || !plan.changes.is_empty());
        if is_set_up {
            used.extend(
                shared
                    .iter()
                    .filter(|part| match part {
                        Part::Section(file) => holds_section(root, file),
                        part => root.join(part.file()).exists(),
                    })
                    .map(|part| part.file().to_owned()),
            );
        }
    }
    used
}

fn stays_inside(root: &Path, file: &str) -> Result<()> {
    let inside = root
        .canonicalize()
        .with_context(|| format!("cannot resolve {}", root.display()))?;
    let path = root.join(file);
    let existing = path
        .ancestors()
        .find(|ancestor| ancestor.symlink_metadata().is_ok())
        .unwrap_or(root);
    let resolved = existing.canonicalize().with_context(|| {
        format!(
            "{} is a broken link; fix or remove it and rerun",
            existing.display()
        )
    })?;
    if !resolved.starts_with(&inside) {
        bail!(
            "{file} leads outside the project, to {}; nothing was changed",
            resolved.display()
        );
    }
    Ok(())
}

fn remove_empty_parents(root: &Path, path: &Path) {
    for parent in path.ancestors().skip(1) {
        if parent == root || std::fs::remove_dir(parent).is_err() {
            return;
        }
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .with_context(|| format!("cannot make {} executable", path.display()))
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "it can fail on Unix")]
const fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

fn read_text(root: &Path, file: &str) -> Result<String> {
    let path = root.join(file);
    match crate::engine::read_text(&path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn write_file(path: &Path, before: Option<&str>, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    crate::write::amend(path, before, text)
        .with_context(|| format!("cannot write {}", path.display()))
}

pub(crate) fn keep_formatted(root: &Path, file: &str, before: &str, text: String) -> String {
    let was_formatted = before.trim().is_empty()
        || format_settings(root, file, before).is_some_and(|formatted| formatted == before);
    if !was_formatted {
        return text;
    }
    let text = if text.ends_with('\n') {
        text
    } else {
        text + "\n"
    };
    format_settings(root, file, &text).unwrap_or(text)
}

fn format_settings(root: &Path, file: &str, text: &str) -> Option<String> {
    crate::project_code::refuse();
    let tree = std::sync::Arc::new(crate::config::Tree::new(root, None).ok()?);
    let resolver = crate::fmt::Resolver::new(root, tree, crate::fmt::Discovery::Auto, &[]).ok()?;
    crate::fmt::format_file(root, &resolver, &root.join(file), file, text, None)
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::{Target, resolve};

    #[test]
    fn bare_flag_detects_agents_and_all_expands() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".cursor")).unwrap();
        assert_eq!(
            resolve(dir.path(), &[]),
            vec![Target::Claude, Target::Cursor],
            "detected"
        );
        assert_eq!(resolve(dir.path(), &[Target::All]).len(), 10, "all");
        assert_eq!(
            resolve(dir.path(), &[Target::Zed]),
            vec![Target::Zed],
            "explicit"
        );
    }
}
