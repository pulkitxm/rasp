use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::{builds, config_matches, scripts};

const PROVIDERS: &[&str] = &["istanbul", "v8"];

const DEFAULT_CONFIGS: &[&str] = &["vitest.config.*", "vite.config.*"];

fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    compile(r#"\bprovider["']?\s*(?:as const\s*)?[:= ]\s*["'`]?(istanbul|v8|custom)\b"#)
});
static OPEN: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"\bprovider["']?\s*(?::\s*[^\s"'`]|[,}])|\.\.\.\s*process\b"#));

const ELSEWHERE: [&str; 8] = [
    "cd", "pushd", "--root", "--dir", "--prefix", "--cwd", "-r", "-C",
];

fn runs_elsewhere(script: &str) -> bool {
    script.split_whitespace().any(|word| {
        let name = word.split_once('=').map_or(word, |(name, _)| name);
        ELSEWHERE.contains(&name)
    })
}

const KNOWN: &[&str] = &[
    "@tailwindcss/vite",
    "fs",
    "os",
    "path",
    "process",
    "url",
    "vite",
    "vitest",
];

const KNOWN_STARTS: &[&str] = &[
    "@sveltejs/",
    "@vitejs/",
    "node:",
    "unplugin-",
    "vite-",
    "vite/",
    "vitest/",
];

fn is_known(package: &str) -> bool {
    KNOWN.contains(&package) || KNOWN_STARTS.iter().any(|start| package.starts_with(start))
}

pub(super) fn providers(dir: &Path, script: &str) -> Vec<String> {
    let named: Vec<PathBuf> = scripts::named_configs(script)
        .iter()
        .map(|config| dir.join(config))
        .collect();
    let configs = if named.is_empty() {
        DEFAULT_CONFIGS
            .iter()
            .map(|pattern| config_matches(dir, &[(*pattern).to_owned()]))
            .map(|found| {
                found
                    .into_iter()
                    .filter(|path| path.parent() == Some(dir))
                    .collect::<Vec<_>>()
            })
            .find(|found| !found.is_empty())
            .unwrap_or_default()
    } else {
        named
    };
    let mut unsure = script.contains('$') || runs_elsewhere(script);
    let mut texts = vec![script.to_owned()];
    for config in &configs {
        let found = builds::configs_from(config);
        unsure |= !found.is_complete || found.packages.iter().any(|package| !is_known(package));
        for file in &found.files {
            match rasp_write::read_disk_to_string(file) {
                Ok(text) => texts.push(text),
                Err(_) => unsure = true,
            }
        }
    }
    let chosen: Vec<&str> = texts
        .iter()
        .filter(|text| text.contains("provider"))
        .flat_map(|text| NAMED.captures_iter(text))
        .filter_map(|found| Some(found.get(1)?.as_str()))
        .collect();
    let may_be_open = |text: &&String| text.contains("provider") || text.contains("...");
    unsure |= texts
        .iter()
        .filter(may_be_open)
        .any(|text| OPEN.is_match(text));
    PROVIDERS
        .iter()
        .filter(|name| {
            chosen.contains(name)
                || (chosen.is_empty() && (unsure || **name == "v8"))
                || texts
                    .iter()
                    .any(|text| **name == "istanbul" && text.contains(**name))
        })
        .map(|name| format!("@vitest/coverage-{name}"))
        .collect()
}
