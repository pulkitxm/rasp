use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use regex::Regex;
use serde_yaml_ng::Value as Yaml;

use super::recipe::SETTINGS;
use crate::pipeline::init::default_branch;

const NESTS: [&str; 5] = ["apps", "packages", "workers", "sites", "services"];

struct Service {
    word: &'static str,
    pattern: &'static str,
    name: &'static str,
    recipe: Option<&'static str>,
    needs: &'static [&'static str],
}

const CLOUDFLARE: &[&str] = &["CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"];

const fn service(
    word: &'static str,
    pattern: &'static str,
    name: &'static str,
    recipe: Option<&'static str>,
    needs: &'static [&'static str],
) -> Service {
    Service {
        word,
        pattern,
        name,
        recipe,
        needs,
    }
}

const SERVICES: [Service; 8] = [
    service(
        "wrangler",
        r"\bwrangler(@\S+)?\s+pages\s+(deploy|publish)\b",
        "pages",
        Some("cloudflare-pages"),
        CLOUDFLARE,
    ),
    service(
        "wrangler",
        r"\bwrangler(@\S+)?\s+(deploy|publish)\b",
        "site",
        Some("cloudflare-workers"),
        CLOUDFLARE,
    ),
    service(
        "vercel",
        r"\bvercel(@\S+)?\s+(deploy|--prod|.*--prod)\b",
        "site",
        None,
        &["VERCEL_TOKEN"],
    ),
    service(
        "netlify",
        r"\bnetlify(-cli)?(@\S+)?\s+deploy\b",
        "site",
        None,
        &["NETLIFY_AUTH_TOKEN"],
    ),
    service(
        "fly",
        r"\b(flyctl|fly)\s+deploy\b",
        "app",
        None,
        &["FLY_API_TOKEN"],
    ),
    service(
        "docker",
        r"\bdocker\s+(push|buildx\s+build\b.*--push)\b",
        "image",
        None,
        &[],
    ),
    service(
        "publish",
        r"\b(npm|pnpm|yarn\s+npm|bun)\s+publish\b",
        "package",
        None,
        &[],
    ),
    service("rsync", r"\brsync\s+.*\S+:\S*", "site", None, &[]),
];

fn folders(root: &Path) -> Vec<PathBuf> {
    let below = |folder: &Path| -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                let is_hidden = path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'));
                path.is_dir() && !is_hidden && !path.ends_with("node_modules")
            })
            .collect();
        found.sort();
        found
    };
    let nested = NESTS.iter().flat_map(|name| below(&root.join(name)));
    std::iter::once(root.to_path_buf())
        .chain(below(root))
        .chain(nested)
        .collect()
}

fn table(name: &str, lines: &[(&str, String)]) -> String {
    let mut text = format!("[deploy.{name}]\n");
    for (key, value) in lines {
        _ = writeln!(text, "{key} = {value}");
    }
    text
}

fn quoted(text: &str) -> String {
    toml::Value::from(text).to_string()
}

fn name_of(folder: &Path, root: &Path) -> String {
    let name = folder.file_name().filter(|_| folder != root).map_or_else(
        || "site".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    if name.chars().all(is_plain) && name.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        name
    } else {
        "site".to_owned()
    }
}

fn of_a_wrangler_file(root: &Path) -> Option<String> {
    let (folder, text) = folders(root).into_iter().find_map(|folder| {
        let file = SETTINGS
            .iter()
            .map(|name| folder.join(name))
            .find(|file| file.is_file())?;
        Some((folder, crate::engine::read_text(file).ok()?))
    })?;
    let recipe = if text.contains("pages_build_output_dir") {
        "cloudflare-pages"
    } else {
        "cloudflare-workers"
    };
    let mut lines = vec![("before", quoted("ci")), ("recipe", quoted(recipe))];
    if let Ok(inside) = folder.strip_prefix(root)
        && !inside.as_os_str().is_empty()
    {
        let inside = inside.to_string_lossy().replace('\\', "/");
        lines.push(("cwd", quoted(&inside)));
    }
    let branch = default_branch(root);
    if branch != "main" {
        lines.push(("branch", quoted(&branch)));
    }
    Some(table(&name_of(&folder, root), &lines))
}

fn hosted_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(".github/workflows"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|kind| kind == "yml" || kind == "yaml")
        })
        .collect();
    files.sort();
    files.push(root.join(".gitlab-ci.yml"));
    files
}

#[derive(Debug, Clone, Default)]
struct Script {
    lines: Vec<String>,
    folder: Option<String>,
    secrets: BTreeSet<String>,
    job: usize,
}

fn text_of<'y>(map: &'y serde_yaml_ng::Mapping, path: &[&str]) -> Option<&'y str> {
    let (first, rest) = path.split_first()?;
    let mut value = map.get(*first)?;
    for key in rest {
        value = value.get(*key)?;
    }
    value.as_str()
}

fn joined(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n");
    let mut lines: Vec<String> = Vec::new();
    let mut goes_on = false;
    for line in text.lines().map(str::trim) {
        let (line, continues) = line
            .strip_suffix('\\')
            .map_or((line, false), |line| (line.trim_end(), true));
        match lines.last_mut().filter(|_| goes_on) {
            Some(last) => {
                last.push(' ');
                last.push_str(line);
            }
            None => lines.push(line.to_owned()),
        }
        goes_on = continues;
    }
    lines
}

fn set_from_secrets(value: &Yaml) -> impl Iterator<Item = String> {
    let env = value.get("env").and_then(Yaml::as_mapping);
    env.into_iter().flatten().filter_map(|(name, value)| {
        let value = value.as_str()?;
        let is_secret = value.contains("secrets.") && !value.contains("secrets.GITHUB_TOKEN");
        is_secret.then(|| name.as_str().map(str::to_owned))?
    })
}

fn scripts(value: &Yaml, place: &Script, found: &mut Vec<Script>) {
    let mut known = place.secrets.clone();
    known.extend(set_from_secrets(value));
    let mut keep = |text: &str, folder: Option<&str>| {
        found.push(Script {
            lines: joined(text),
            folder: folder.map(str::to_owned).or_else(|| place.folder.clone()),
            secrets: known.clone(),
            job: place.job,
        });
    };
    match value {
        Yaml::Mapping(map) => {
            let own = text_of(map, &["working-directory"])
                .or_else(|| text_of(map, &["defaults", "run", "working-directory"]));
            let uses = text_of(map, &["uses"]).unwrap_or_default();
            if uses.starts_with("cloudflare/wrangler-action@") {
                let command = text_of(map, &["with", "command"]).unwrap_or("deploy");
                let lines: Vec<String> = command
                    .lines()
                    .map(|line| format!("wrangler {line}"))
                    .collect();
                let folder = text_of(map, &["with", "workingDirectory"]);
                keep(&lines.join("\n"), folder);
            }
            for (key, value) in map {
                let is_script = key.as_str().is_some_and(|key| {
                    matches!(key, "run" | "script" | "before_script" | "after_script")
                });
                match value {
                    Yaml::String(text) if is_script => keep(text, own),
                    Yaml::Sequence(lines) if is_script => {
                        let lines: Vec<&str> = lines.iter().filter_map(Yaml::as_str).collect();
                        keep(&lines.join("\n"), own);
                    }
                    _ => {}
                }
            }
            for (number, (key, value)) in map.iter().enumerate() {
                if matches!(value, Yaml::Mapping(_) | Yaml::Sequence(_)) {
                    let is_a_job = key.as_str() != Some("steps") && place.job == 0;
                    let inside = Script {
                        lines: Vec::new(),
                        folder: own.map(str::to_owned).or_else(|| place.folder.clone()),
                        secrets: known.clone(),
                        job: if is_a_job && key.as_str() != Some("jobs") {
                            number + 1
                        } else {
                            place.job
                        },
                    };
                    scripts(value, &inside, found);
                }
            }
        }
        Yaml::Sequence(items) => {
            for item in items {
                scripts(item, place, found);
            }
        }
        _ => {}
    }
}

fn secrets_in(script: &str) -> BTreeSet<String> {
    let Ok(named) = Regex::new(r"\bsecrets\.([A-Za-z_][A-Za-z0-9_]*)") else {
        return BTreeSet::new();
    };
    named
        .captures_iter(script)
        .filter_map(|found| Some(found.get(1)?.as_str().to_owned()))
        .collect()
}

fn repository(root: &Path) -> Option<String> {
    let address = super::repo::told(root, &["remote", "get-url", "origin"]).ok()?;
    let (_, path) = address.trim().split_once("github.com")?;
    let path = path.trim_start_matches([':', '/']);
    let path = path.strip_suffix(".git").unwrap_or(path);
    (path.split('/').count() == 2).then(|| path.to_owned())
}

fn in_a_shell(line: &str, root: &Path) -> Option<String> {
    let mut shown = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once("${{") {
        let (inside, after) = after.split_once("}}")?;
        shown.push_str(before);
        let name = match inside.trim() {
            "github.sha" => "RASP_DEPLOY_COMMIT",
            "github.repository" => {
                shown.push_str(&repository(root)?);
                rest = after;
                continue;
            }
            "github.actor" | "github.repository_owner" | "secrets.GITHUB_TOKEN" => return None,
            other => other
                .strip_prefix("secrets.")
                .or_else(|| other.strip_prefix("env."))
                .filter(|name| crate::pipeline::graph::is_a_variable(name))?,
        };
        if shown.matches('\'').count() % 2 == 1 {
            return None;
        }
        let is_quoted = shown.matches('"').count() % 2 == 1;
        let quotes = if is_quoted {
            ("${", "}")
        } else {
            ("\"$", "\"")
        };
        shown.extend([quotes.0, name, quotes.1]);
        rest = after;
    }
    shown.push_str(rest);
    Some(shown)
}

fn arguments(line: &str, pattern: &Regex) -> Vec<String> {
    let after = pattern
        .find(line)
        .and_then(|found| line.get(found.end()..))
        .unwrap_or_default();
    let end = after.find(['&', ';', '|', '>']).unwrap_or(after.len());
    let words = after.get(..end).unwrap_or_default();
    let mut kept: Vec<String> = Vec::new();
    for word in shell_words::split(words).unwrap_or_default() {
        if !word.contains('$') {
            kept.push(word);
        } else if !word.contains('=')
            && kept
                .last()
                .is_some_and(|last| last.starts_with('-') && !last.contains('='))
        {
            drop(kept.pop());
        }
    }
    kept
}

fn command_of(service: &Service, line: &str, job: &[&Script]) -> String {
    match service.word {
        "docker" => {
            let lines: Vec<&str> = job
                .iter()
                .flat_map(|script| &script.lines)
                .map(String::as_str)
                .filter(|line| line.starts_with("docker "))
                .collect();
            if lines.len() == 1 {
                line.to_owned()
            } else {
                format!("set -e\n{}\n", lines.join("\n"))
            }
        }
        "publish" => line.replace(" --provenance", ""),
        _ => line.to_owned(),
    }
}

fn of_the_hosted_ci(root: &Path) -> Option<String> {
    hosted_files(root)
        .iter()
        .find_map(|file| of_a_hosted_file(root, file))
}

fn of_a_hosted_file(root: &Path, file: &Path) -> Option<String> {
    let text = crate::engine::read_text(file).ok()?;
    let present: Vec<(Regex, &Service)> = SERVICES
        .iter()
        .filter(|service| text.contains(service.word))
        .filter_map(|service| Some((Regex::new(service.pattern).ok()?, service)))
        .collect();
    if present.is_empty() {
        return None;
    }
    let parsed = serde_yaml_ng::from_str::<Yaml>(&text).ok()?;
    let mut all = Vec::new();
    scripts(&parsed, &Script::default(), &mut all);
    let lines = all
        .iter()
        .flat_map(|script| script.lines.iter().map(move |line| (script, line)));
    for (script, line) in lines {
        let Some((pattern, service)) = present.iter().find(|(pattern, _)| pattern.is_match(line))
        else {
            continue;
        };
        let job: Vec<&Script> = all.iter().filter(|one| one.job == script.job).collect();
        let command = command_of(service, line, &job);
        let mut set = vec![("before", quoted("ci"))];
        let mut needs: BTreeSet<String> = BTreeSet::new();
        if let Some(recipe) = service.recipe {
            set.push(("recipe", quoted(recipe)));
            let args = arguments(&line.replace("${{ ", "${{").replace(" }}", "}}"), pattern);
            if !args.is_empty() {
                let args: Vec<String> = args.iter().map(|arg| quoted(arg)).collect();
                set.push(("args", format!("[{}]", args.join(", "))));
            }
        } else {
            let Some(shown) = in_a_shell(&command, root) else {
                continue;
            };
            set.push(("run", quoted(&shown)));
            if service.word != "publish" {
                needs = secrets_in(&command);
                let same = job.iter().filter(|one| {
                    one.lines
                        .iter()
                        .any(|one| !one.is_empty() && command.contains(one.as_str()))
                });
                needs.extend(same.flat_map(|one| one.secrets.iter().cloned()));
            }
        }
        if let Some(folder) = script
            .folder
            .as_ref()
            .filter(|folder| !folder.contains('$'))
        {
            let folder = folder.trim_start_matches("./").trim_end_matches('/');
            if !matches!(folder, "" | ".") {
                set.push(("cwd", quoted(folder)));
            }
        }
        needs.extend(service.needs.iter().map(|name| (*name).to_owned()));
        if !needs.is_empty() {
            let wanted: Vec<String> = needs.iter().map(|name| quoted(name)).collect();
            set.push(("env_file", quoted(".env.deploy")));
            set.push(("needs_env", format!("[{}]", wanted.join(", "))));
        }
        let branch = default_branch(root);
        if branch != "main" {
            set.push(("branch", quoted(&branch)));
        }
        return Some(table(service.name, &set));
    }
    None
}

fn of_a_script(root: &Path) -> Option<String> {
    let text = crate::engine::read_text(root.join("package.json")).ok()?;
    let package: serde_json::Value = serde_json::from_str(&text).ok()?;
    _ = package.get("scripts")?.get("deploy")?.as_str()?;
    let runs = [
        ("pnpm-lock.yaml", "pnpm run deploy"),
        ("yarn.lock", "yarn run deploy"),
        ("bun.lock", "bun run deploy"),
        ("bun.lockb", "bun run deploy"),
    ]
    .into_iter()
    .find(|(lock, _)| root.join(lock).is_file())
    .map_or("npm run deploy", |(_, runs)| runs);
    let mut lines = vec![("before", quoted("ci")), ("run", quoted(runs))];
    let branch = default_branch(root);
    if branch != "main" {
        lines.push(("branch", quoted(&branch)));
    }
    Some(table("site", &lines))
}

pub(super) fn an_example(root: &Path) -> String {
    for_project(root).map_or_else(
        || "add one that says what to run: https://rasp.pulkit.page/docs/deployments/".to_owned(),
        |table| format!("this one fits what is here:\n\n{table}"),
    )
}

pub(crate) fn for_project(root: &Path) -> Option<String> {
    of_the_hosted_ci(root)
        .or_else(|| of_a_wrangler_file(root))
        .or_else(|| of_a_script(root))
}

pub(crate) fn advice(root: &Path) -> Option<String> {
    let table = for_project(root)?;
    let has_none =
        crate::config::load(root, None).is_ok_and(|loaded| loaded.config.deploy.is_empty());
    if !has_none {
        return None;
    }
    Some(format!(
        "\nthis project has a way out already; to use it with `rasp deploy`, add this to rasp.toml and look at it with `rasp deploy --dry-run`:\n\n{table}\n"
    ))
}
