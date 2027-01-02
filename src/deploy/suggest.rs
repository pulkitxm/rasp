use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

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

const SERVICES: [Service; 7] = [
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

fn scripts(value: &Yaml, found: &mut Vec<String>) {
    match value {
        Yaml::Mapping(map) => {
            for (key, value) in map {
                let is_script = key.as_str().is_some_and(|key| {
                    matches!(key, "run" | "script" | "before_script" | "after_script")
                });
                match value {
                    Yaml::String(text) if is_script => found.push(text.clone()),
                    Yaml::Sequence(lines) if is_script => {
                        found.extend(lines.iter().filter_map(Yaml::as_str).map(str::to_owned));
                    }
                    other => scripts(other, found),
                }
            }
            let uses = map.get("uses").and_then(Yaml::as_str).unwrap_or_default();
            if uses.starts_with("cloudflare/wrangler-action@") {
                let command = map
                    .get("with")
                    .and_then(|with| with.get("command"))
                    .and_then(Yaml::as_str)
                    .unwrap_or("deploy");
                found.extend(command.lines().map(|line| format!("wrangler {line}")));
            }
        }
        Yaml::Sequence(items) => {
            for item in items {
                scripts(item, found);
            }
        }
        _ => {}
    }
}

fn secrets(text: &str) -> BTreeSet<String> {
    static NAMED: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"\bsecrets\.([A-Za-z_][A-Za-z0-9_]*)").ok());
    NAMED
        .iter()
        .flat_map(|named| named.captures_iter(text))
        .filter_map(|found| Some(found.get(1)?.as_str().to_owned()))
        .filter(|name| name != "GITHUB_TOKEN")
        .collect()
}

fn of_the_hosted_ci(root: &Path) -> Option<String> {
    for file in hosted_files(root) {
        let Ok(text) = crate::engine::read_text(&file) else {
            continue;
        };
        let present: Vec<(Regex, &Service)> = SERVICES
            .iter()
            .filter(|service| text.contains(service.word))
            .filter_map(|service| Some((Regex::new(service.pattern).ok()?, service)))
            .collect();
        if present.is_empty() {
            continue;
        }
        let Ok(parsed) = serde_yaml_ng::from_str::<Yaml>(&text) else {
            continue;
        };
        let mut lines = Vec::new();
        scripts(&parsed, &mut lines);
        let lines = lines.iter().flat_map(|script| script.lines());
        let found = lines.map(str::trim).find_map(|line| {
            let (_, service) = present.iter().find(|(pattern, _)| pattern.is_match(line))?;
            Some((line.to_owned(), service))
        });
        let Some((line, service)) = found else {
            continue;
        };
        let mut set = vec![("before", quoted("ci"))];
        set.push(service.recipe.map_or_else(
            || ("run", quoted(&line)),
            |recipe| ("recipe", quoted(recipe)),
        ));
        let mut needs = service
            .recipe
            .map_or_else(|| secrets(&text), |_| BTreeSet::new());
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

pub(crate) fn for_project(root: &Path) -> Option<String> {
    of_the_hosted_ci(root).or_else(|| of_a_wrangler_file(root))
}

pub(crate) fn advice(root: &Path) -> Option<String> {
    let table = for_project(root)?;
    let has_none =
        crate::config::load(root, None).is_ok_and(|loaded| loaded.config.deploy.is_empty());
    if !has_none {
        return None;
    }
    Some(format!(
        "\nthis project is deployed from somewhere; to do it with `rasp deploy`, add this to rasp.toml and look at it with `rasp deploy --dry-run`:\n\n{table}\n"
    ))
}
