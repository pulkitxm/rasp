use anyhow::Result;
use serde_json::Value as Json;

use super::{Files, Source, ini};

const READ_WHERE_THEY_ARE: &[&str] = &[
    ".clang-format",
    ".clang-tidy",
    ".clippy.toml",
    ".editorconfig",
    ".eslintignore",
    ".hadolint.yaml",
    ".hadolint.yml",
    ".lycheeignore",
    ".prettierignore",
    ".rubocop.yml",
    ".ruff.toml",
    ".rustfmt.toml",
    ".shellcheckrc",
    ".sqlfluff",
    ".sqlfluffignore",
    ".sqruff",
    ".sqruffignore",
    ".standard.yml",
    ".swift-format-ignore",
    ".swiftlint.yml",
    ".tflint.hcl",
    ".tflint.json",
    "analysis_options.yaml",
    "buf.yaml",
    "checkstyle.xml",
    "clippy.toml",
    "hadolint.yaml",
    "hadolint.yml",
    "lychee.toml",
    "mago.toml",
    "pmd.xml",
    "ruff.toml",
    "rustfmt.toml",
    "shellcheckrc",
];

const PACKAGE: &str = "package.json";
const IN_PACKAGE: &str = "package.json#";

struct Tool {
    name: &'static str,
    places: &'static [&'static str],
}

const fn tool(name: &'static str, places: &'static [&'static str]) -> Tool {
    Tool { name, places }
}

const READ_BY_MIGRATE: [Tool; 9] = [
    tool(
        "rasp deadcode",
        &[
            "knip.json",
            "knip.jsonc",
            ".knip.json",
            ".knip.jsonc",
            "knip.ts",
            "knip.js",
            "knip.config.ts",
            "knip.config.js",
            "package.json#knip",
            ".depcheckrc",
            ".depcheckrc.json",
            ".depcheckrc.yml",
            ".depcheckrc.yaml",
            "package.json#depcheck",
        ],
    ),
    tool(
        "typos",
        &[
            "typos.toml",
            "_typos.toml",
            ".typos.toml",
            "[workspace.metadata.typos] in Cargo.toml",
            "[package.metadata.typos] in Cargo.toml",
            "[tool.typos] in pyproject.toml",
        ],
    ),
    tool(
        "actionlint",
        &[".github/actionlint.yaml", ".github/actionlint.yml"],
    ),
    tool(
        "oxlint",
        &[
            "oxlint.config.ts",
            "oxlint.config.mts",
            ".oxlintrc.json",
            ".oxlintrc.jsonc",
        ],
    ),
    tool(
        "ESLint",
        &[
            "eslint.config.js",
            "eslint.config.mjs",
            "eslint.config.cjs",
            "eslint.config.ts",
            "eslint.config.mts",
            "eslint.config.cts",
            ".eslintrc.js",
            ".eslintrc.cjs",
            ".eslintrc.yaml",
            ".eslintrc.yml",
            ".eslintrc.json",
            ".eslintrc",
            "eslintConfig in package.json",
        ],
    ),
    tool("Biome", super::BIOME),
    tool(
        "Prettier",
        &[
            "`prettier` in package.json",
            ".prettierrc",
            ".prettierrc.json",
            ".prettierrc.yaml",
            ".prettierrc.yml",
            ".prettierrc.json5",
            ".prettierrc.js",
            ".prettierrc.ts",
            ".prettierrc.mjs",
            ".prettierrc.mts",
            ".prettierrc.cjs",
            ".prettierrc.cts",
            "prettier.config.js",
            "prettier.config.ts",
            "prettier.config.mjs",
            "prettier.config.mts",
            "prettier.config.cjs",
            "prettier.config.cts",
            ".prettierrc.toml",
        ],
    ),
    tool(
        "isort",
        &[
            ".isort.cfg",
            "[tool.isort] in pyproject.toml",
            "[isort] in setup.cfg",
            "[tool:isort] in setup.cfg",
            "[isort] in tox.ini",
            "[tool:isort] in tox.ini",
        ],
    ),
    tool(
        "Flake8",
        &[
            "[flake8] in setup.cfg",
            "[flake8] in tox.ini",
            ".flake8",
            "[tool.flake8] in pyproject.toml",
        ],
    ),
];

const OTHERS: &[Tool] = &[
    tool(
        "Bandit",
        &[
            ".bandit*",
            "bandit.yaml",
            "bandit.yml",
            "[tool.bandit] in pyproject.toml",
        ],
    ),
    tool(
        "codespell",
        &[
            ".codespellrc",
            "[codespell] in setup.cfg",
            "[tool.codespell] in pyproject.toml",
        ],
    ),
    tool(
        "cspell",
        &[
            "cspell.*",
            ".cspell.*",
            "cSpell.json",
            "`cspell` in package.json",
        ],
    ),
    tool("detekt", &["detekt.yml", "detekt-config.yml"]),
    tool("djLint", &[".djlintrc", "[tool.djlint] in pyproject.toml"]),
    tool("dprint", &["dprint.json", "dprint.jsonc", ".dprint.json"]),
    tool("golangci-lint", &[".golangci.*"]),
    tool(
        "jscpd",
        &[".jscpd.json", ".jscpdrc", "`jscpd` in package.json"],
    ),
    tool("Laravel Pint", &["pint.json"]),
    tool("markdownlint", &[".markdownlint*", ".mdlrc"]),
    tool("PHP CS Fixer", &[".php-cs-fixer*", ".php_cs*"]),
    tool("PHP_CodeSniffer", &["phpcs.xml*", ".phpcs.xml*"]),
    tool("PHPStan", &["phpstan.neon*", "phpstan.dist.neon"]),
    tool(
        "Pylint",
        &[".pylintrc*", "pylintrc*", "[tool.pylint] in pyproject.toml"],
    ),
    tool(
        "remark",
        &[
            ".remarkrc*",
            ".remarkignore",
            "`remarkConfig` in package.json",
        ],
    ),
    tool("scalafmt", &[".scalafmt.conf"]),
    tool(
        "Stylelint",
        &[
            ".stylelintrc*",
            "stylelint.config.*",
            ".stylelintignore",
            "`stylelint` in package.json",
        ],
    ),
    tool("StyLua", &["stylua.toml", ".stylua.toml"]),
    tool("SwiftFormat", &[".swiftformat"]),
    tool("Taplo", &["taplo.toml", ".taplo.toml"]),
    tool("textlint", &[".textlintrc*"]),
    tool("TSLint", &["tslint.json"]),
    tool("Vale", &[".vale.ini", "_vale.ini"]),
    tool("yamlfmt", &[".yamlfmt*", "yamlfmt.yml", "yamlfmt.yaml"]),
    tool("yamllint", &[".yamllint*"]),
    tool(
        "YAPF",
        &[
            ".style.yapf",
            "[yapf] in setup.cfg",
            "[tool.yapf] in pyproject.toml",
        ],
    ),
    tool("zizmor", &["zizmor.yml", "zizmor.yaml"]),
];

#[derive(Debug, Default)]
pub(super) struct Beside {
    read: Vec<String>,
    first: Vec<(&'static str, Vec<String>)>,
    others: Vec<(&'static str, Vec<String>)>,
}

struct Top<'f> {
    files: &'f Files,
    names: Vec<String>,
    package: Json,
}

impl Top<'_> {
    fn found(&self, place: &str) -> Vec<String> {
        if let Some(start) = place.strip_suffix('*') {
            let names = self.names.iter().filter(|name| name.starts_with(start));
            return names.cloned().collect();
        }
        if self.holds(place) {
            vec![place.to_owned()]
        } else {
            Vec::new()
        }
    }

    fn holds(&self, place: &str) -> bool {
        if let Some(key) = place.strip_prefix(IN_PACKAGE) {
            return self.package.get(key).is_some();
        }
        let Some((section, file)) = place.split_once(" in ") else {
            return self.names.iter().any(|name| name == place)
                || (place.contains('/') && self.files.has(place));
        };
        let Some(text) = self
            .names
            .iter()
            .any(|name| name == file)
            .then(|| self.files.read(&self.files.path(file)).ok().flatten())
            .flatten()
        else {
            return false;
        };
        if file == PACKAGE {
            return self.package.get(section.trim_matches('`')).is_some();
        }
        let section = section.trim_start_matches('[').trim_end_matches(']');
        if !["Cargo.toml", "pyproject.toml"].contains(&file) {
            return ini::section(&text, &[section]).is_ok_and(|found| found.is_some());
        }
        let mut table = text.parse::<toml::Table>().ok();
        let mut keys = section.split('.').peekable();
        while let Some(key) = keys.next() {
            let Some(value) = table.as_mut().and_then(|table| table.remove(key)) else {
                return false;
            };
            if keys.peek().is_none() {
                return true;
            }
            table = match value {
                toml::Value::Table(next) => Some(next),
                _ => None,
            };
        }
        false
    }

    fn all(&self, tools: &'static [Tool]) -> Vec<(&'static str, Vec<String>)> {
        tools
            .iter()
            .map(|tool| {
                let places = tool.places.iter().flat_map(|place| self.found(place));
                (tool.name, places.collect::<Vec<_>>())
            })
            .filter(|(_, places)| !places.is_empty())
            .collect()
    }
}

impl Beside {
    pub(super) fn new(files: &Files) -> Result<Self> {
        let mut names: Vec<String> = std::fs::read_dir(&files.top)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| !kind.is_dir()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        names.sort();
        let package = files
            .read(&files.path("package.json"))?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let top = Top {
            files,
            names,
            package,
        };
        let read = READ_WHERE_THEY_ARE.iter();
        Ok(Self {
            read: read.flat_map(|name| top.found(name)).collect(),
            first: top.all(&READ_BY_MIGRATE),
            others: top.all(OTHERS),
        })
    }

    pub(super) fn notes(self, sources: &[Source], said: &[String]) -> Vec<String> {
        let skips = sources.iter().flat_map(|source| &source.skipped);
        let texts: Vec<&str> = sources
            .iter()
            .map(|source| &source.name)
            .chain(skips.flat_map(|skip| [&skip.what, &skip.why]))
            .chain(said)
            .map(String::as_str)
            .collect();
        let is_new = |place: &String| !texts.iter().any(|text| names(text, place));
        let is_source = |place: &&String| sources.iter().any(|source| names(&source.name, place));
        let mut notes = Vec::new();
        for (tool, places) in self.first {
            let first = places.iter().find(is_source);
            notes.extend(places.iter().filter(|place| is_new(place)).map(|place| {
                first.map_or_else(
                    || format!("not read {place}: nothing of it is in rasp.toml, so keep it"),
                    |first| {
                        format!("not read {place}: {tool} reads {first} and stops there, so nothing of it is in rasp.toml")
                    },
                )
            }));
        }
        for (tool, places) in self.others {
            let places: Vec<String> = places.into_iter().filter(is_new).collect();
            if !places.is_empty() {
                notes.push(format!(
                    "not read {}: rasp does not import the settings of {tool}, so keep it for as long as you run {tool}",
                    places.join(", ")
                ));
            }
        }
        let read: Vec<String> = self.read.into_iter().filter(is_new).collect();
        if let [one] = read.as_slice() {
            notes.push(format!("rasp reads {one} where it is, so keep it"));
        } else if !read.is_empty() {
            notes.push(format!(
                "rasp reads {} where they are, so keep them",
                read.join(", ")
            ));
        }
        notes
    }
}

fn names(text: &str, place: &str) -> bool {
    let is_part =
        |letter: char| letter.is_alphanumeric() || matches!(letter, '.' | '_' | '-' | '/');
    text.match_indices(place).any(|(at, _)| {
        let before = text.get(..at).and_then(|it| it.chars().next_back());
        let mut after = text.get(at + place.len()..).unwrap_or_default().chars();
        let next = after
            .next()
            .filter(|letter| *letter != '.' || after.next().is_some_and(char::is_alphanumeric));
        !before.is_some_and(is_part) && !next.is_some_and(is_part)
    })
}

#[cfg(test)]
mod tests {
    use super::{READ_BY_MIGRATE, names};

    #[test]
    fn the_places_are_those_that_the_importers_read() {
        let places_of = |name: &str| {
            let tool = READ_BY_MIGRATE.iter().find(|tool| tool.name == name);
            tool.unwrap().places
        };
        #[cfg(feature = "js")]
        for name in crate::deadcode::js::config::CONFIG_FILES {
            assert!(places_of("rasp deadcode").contains(name), "{name}");
        }
        let is_manifest = |name: &&&str| name.starts_with("package.");
        for name in crate::fmt::PRETTIER_FILES
            .iter()
            .filter(|it| !is_manifest(it))
        {
            assert!(places_of("Prettier").contains(name), "{name}");
        }
        for name in places_of("ESLint") {
            let is_in_package = name.ends_with("package.json");
            assert!(
                is_in_package || crate::migrate::eslint::is_config(name),
                "{name}"
            );
        }
    }

    #[test]
    fn a_name_is_found_only_as_a_whole() {
        assert!(names(
            "removed .prettierrc and .prettierignore",
            ".prettierrc"
        ));
        assert!(names("kept it: see .prettierrc.", ".prettierrc"));
        assert!(!names("kept .prettierrc.json", ".prettierrc"));
        assert!(!names("not read web/.prettierrc", ".prettierrc"));
        assert!(names("package.json#knip -> x", "package.json#knip"));
    }
}
