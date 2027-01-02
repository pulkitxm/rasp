use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use super::config::{Deployment, Recipe};
use super::repo::Commit;
use crate::hooks::run::quote;

const WRANGLER: &str = "wrangler";
pub(crate) const SETTINGS: [&str; 3] = ["wrangler.toml", "wrangler.json", "wrangler.jsonc"];

struct Manager {
    lock: &'static str,
    runs: &'static str,
    adds: &'static str,
    installs: &'static str,
}

const NPM: Manager = Manager {
    lock: "package-lock.json",
    runs: "npm exec --no -- wrangler",
    adds: "npm install --save-dev wrangler",
    installs: "npm ci",
};

const PNPM: Manager = Manager {
    lock: "pnpm-lock.yaml",
    runs: "pnpm exec wrangler",
    adds: "pnpm add --save-dev wrangler",
    installs: "pnpm install --frozen-lockfile",
};

const YARN: Manager = Manager {
    lock: "yarn.lock",
    runs: "yarn run wrangler",
    adds: "yarn add --dev wrangler",
    installs: "yarn install",
};

const BUN: Manager = Manager {
    lock: "bun.lock",
    runs: "bun run wrangler",
    adds: "bun add --dev wrangler",
    installs: "bun install --frozen-lockfile",
};

const MANAGERS: [Manager; 6] = [
    BUN,
    Manager {
        lock: "bun.lockb",
        ..BUN
    },
    PNPM,
    YARN,
    NPM,
    Manager {
        lock: "npm-shrinkwrap.json",
        ..NPM
    },
];

pub(crate) struct Tool {
    manager: &'static Manager,
    folder: PathBuf,
    top: PathBuf,
}

fn up_to<'a>(folder: &'a Path, top: &'a Path) -> impl Iterator<Item = &'a Path> {
    folder
        .ancestors()
        .take_while(move |place| place.starts_with(top))
}

fn holds(file: &Path, name: &str) -> bool {
    std::fs::read(file).is_ok_and(|bytes| {
        bytes
            .windows(name.len())
            .any(|window| window == name.as_bytes())
    })
}

impl Tool {
    pub(crate) fn find(folder: &Path, top: &Path) -> Result<Self> {
        let top = top.canonicalize().unwrap_or_else(|_| top.to_path_buf());
        let found = up_to(folder, &top).find_map(|place| {
            let has_lock = |manager: &&Manager| place.join(manager.lock).is_file();
            Some((place, MANAGERS.iter().find(has_lock)?))
        });
        let (place, manager) = found.with_context(|| {
            format!(
                "found no lock file (package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock) from {} up, and the recipe runs the wrangler it names; add one with `{}`",
                folder.display(),
                NPM.adds
            )
        })?;
        if !holds(&place.join(manager.lock), WRANGLER) {
            bail!(
                "{} names no wrangler, and the recipe runs the one of the project; add it with `{}`",
                manager.lock,
                manager.adds
            );
        }
        Ok(Self {
            manager,
            folder: folder.to_path_buf(),
            top,
        })
    }

    pub(crate) fn check_it_is_there(&self) -> Result<()> {
        let is_there = up_to(&self.folder, &self.top).any(|place| {
            place.join("node_modules").join(WRANGLER).is_dir()
                || place.join("node_modules/.bin").join(WRANGLER).exists()
                || place.join(".pnp.cjs").is_file()
        });
        if !is_there {
            bail!(
                "{} names wrangler, but it is not installed; run `{}`, or add a task that does it to `before`",
                self.manager.lock,
                self.manager.installs
            );
        }
        Ok(())
    }

    pub(crate) fn back_to(&self, version: &str, args: &[String]) -> String {
        let mut words = vec![self.manager.runs.to_owned(), "rollback".to_owned()];
        words.push(quote(version));
        words.extend(places(args).map(|arg| quote(arg)));
        words.push("--yes --message".to_owned());
        words.push(quote("rasp deploy --rollback"));
        words.join(" ")
    }
}

const PLACES: [&str; 8] = [
    "--config",
    "-c",
    "--env",
    "-e",
    "--name",
    "--cwd",
    "--env-file",
    "--profile",
];

fn places(args: &[String]) -> impl Iterator<Item = &String> {
    let mut is_a_value = false;
    args.iter().filter(move |arg| {
        let is_named = PLACES.contains(&arg.as_str());
        let has_both = arg
            .split_once('=')
            .is_some_and(|(name, _)| PLACES.contains(&name));
        let is_kept = is_a_value || is_named || has_both;
        is_a_value = is_named && !is_a_value;
        is_kept
    })
}

fn sets(args: &[String], names: &[&str]) -> bool {
    args.iter().any(|arg| {
        let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
        names.contains(&name)
    })
}

pub(crate) fn command(
    deployment: &Deployment,
    recipe: Recipe,
    tool: &Tool,
    branch: Option<&str>,
    commit: &Commit,
) -> Result<String> {
    let args = &deployment.args;
    let has_settings = SETTINGS.iter().any(|name| tool.folder.join(name).is_file())
        || sets(args, &["--config", "-c"]);
    let mut words = vec![tool.manager.runs.to_owned()];
    match recipe {
        Recipe::CloudflareWorkers => {
            if !has_settings && args.is_empty() {
                bail!(
                    "found no wrangler.toml, wrangler.json or wrangler.jsonc in {}; set `cwd` to its folder, or name it with `args = [\"--config\", \"FILE\"]`",
                    tool.folder.display()
                );
            }
            words.push("deploy".to_owned());
        }
        Recipe::CloudflarePages => {
            if !has_settings && args.is_empty() {
                bail!(
                    "found no wrangler file in {}, so say what to upload and where: `args = [\"dist\", \"--project-name\", \"NAME\"]`",
                    tool.folder.display()
                );
            }
            words.push("pages deploy".to_owned());
        }
    }
    words.extend(args.iter().map(|arg| quote(arg)));
    if recipe == Recipe::CloudflarePages {
        if !sets(args, &["--branch"])
            && let Some(branch) = branch
        {
            words.push(format!("--branch {}", quote(branch)));
        }
        if !sets(args, &["--commit-hash"]) {
            words.push(format!("--commit-hash {}", commit.id));
        }
    }
    Ok(words.join(" "))
}

pub(crate) fn version_in(told: &Path) -> Option<String> {
    let text = std::fs::read_to_string(told).ok()?;
    text.lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|entry| entry.get("type").and_then(serde_json::Value::as_str) == Some("deploy"))
        .find_map(|entry| Some(entry.get("version_id")?.as_str()?.to_owned()))
        .filter(|version| {
            version
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}
