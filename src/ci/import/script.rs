use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::LazyLock;

use crate::hooks::run::quote;
use crate::pipeline::config::{Shell, Task};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum System {
    Linux,
    Macos,
    Windows,
}

impl System {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Linux => "Linux",
            Self::Macos => "macOS",
            Self::Windows => "Windows",
        }
    }

    const fn guard(self) -> &'static str {
        match self {
            Self::Linux => "[ \"$(uname -s)\" = Linux ]",
            Self::Macos => "[ \"$(uname -s)\" = Darwin ]",
            Self::Windows => "[ -n \"$WINDIR\" ]",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Lang {
    #[default]
    Shell,
    Bash,
    Python,
    Pwsh,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Step {
    pub(super) id: Option<String>,
    pub(super) name: Option<String>,
    pub(super) run: String,
    pub(super) dir: Option<String>,
    pub(super) env: BTreeMap<String, String>,
    pub(super) lang: Lang,
    pub(super) may_fail: bool,
    pub(super) is_loose: bool,
    pub(super) refuses_unset: bool,
    pub(super) only_on: Option<(System, bool)>,
}

impl Step {
    pub(super) fn plain(run: impl Into<String>) -> Self {
        Self {
            run: run.into(),
            ..Self::default()
        }
    }

    pub(super) fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|| {
            self.run
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or_default()
                .to_owned()
        })
    }

    fn is_bare(&self) -> bool {
        self.dir.is_none()
            && self.env.is_empty()
            && self.lang == Lang::Shell
            && !self.may_fail
            && !self.is_loose
            && !self.refuses_unset
            && self.only_on.is_none()
    }

    pub(super) fn uses(&self, name: &str) -> bool {
        mentions(&self.run, name) || self.env.values().any(|value| mentions(value, name))
    }
}

pub(super) fn mentions(text: &str, name: &str) -> bool {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    ["$", "${", "$env:", "%", "${#", "${!"].iter().any(|open| {
        let wanted = format!("{open}{name}");
        text.match_indices(&wanted).any(|(at, found)| {
            text.get(at + found.len()..)
                .is_some_and(|rest| !rest.starts_with(is_name))
        })
    })
}

const PROVIDED: &[(&str, &str)] = &[
    ("GITHUB_WORKSPACE", "\"$RASP_ROOT\""),
    ("CI_PROJECT_DIR", "\"$RASP_ROOT\""),
    ("RUNNER_TEMP", "\"${TMPDIR:-/tmp}\""),
    ("GITHUB_SHA", "\"$(git rev-parse HEAD)\""),
    ("CI_COMMIT_SHA", "\"$(git rev-parse HEAD)\""),
    ("CI_COMMIT_SHORT_SHA", "\"$(git rev-parse --short=8 HEAD)\""),
    (
        "RUNNER_OS",
        "\"$(uname -s | sed 's/Darwin/macOS/; s/^[CM].*_NT.*/Windows/')\"",
    ),
    (
        "RUNNER_ARCH",
        "\"$(uname -m | sed 's/x86_64/X64/; s/amd64/X64/; s/aarch64/ARM64/; s/arm64/ARM64/')\"",
    ),
    ("GITHUB_STEP_SUMMARY", "/dev/null"),
    ("GITHUB_OUTPUT", "/dev/null"),
];

const HOST_ONLY: &[&str] = &["GITHUB_", "RUNNER_", "ACTIONS_", "CI_"];

pub(super) fn host_variable(step: &Step) -> Option<String> {
    let assigned: BTreeSet<&str> = step
        .run
        .split([' ', '\t', '\n', ';'])
        .filter_map(|word| word.split_once('='))
        .map(|(name, _)| name)
        .collect();
    let texts = std::iter::once(&step.run).chain(step.env.values());
    for text in texts {
        for (at, _) in text.match_indices('$') {
            let name: String = text
                .get(at + 1..)
                .unwrap_or_default()
                .trim_start_matches('{')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            let is_known = matches!(name.as_str(), "GITHUB_ENV" | "GITHUB_PATH")
                || PROVIDED.iter().any(|(known, _)| *known == name);
            let is_host = HOST_ONLY.iter().any(|prefix| name.starts_with(prefix));
            if is_host
                && !is_known
                && !step.env.contains_key(&name)
                && !assigned.contains(name.as_str())
            {
                return Some(name);
            }
        }
    }
    None
}

fn heredoc_mark(body: &str) -> String {
    let mut mark = "RASP_STEP".to_owned();
    while body.lines().any(|line| line.trim() == mark) {
        mark.push('_');
    }
    mark
}

static MAKES_A_FOLDER: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"(?m)(^[ \t]*|&&[ \t]*|;[ \t]*)mkdir ([^-\s])").ok());

fn makes_folders_again(run: &str) -> String {
    MAKES_A_FOLDER
        .as_ref()
        .zip(MAKES_AN_ENVIRONMENT.as_ref())
        .filter(|_| !run.contains("<<"))
        .map_or_else(
            || run.to_owned(),
            |(folder, environment)| {
                let run = folder.replace_all(run, "${1}mkdir -p $2");
                if run.contains("--allow-existing") || run.contains("--clear") {
                    return run.into_owned();
                }
                environment
                    .replace_all(&run, "${1}uv venv --allow-existing")
                    .into_owned()
            },
        )
}

fn body(step: &Step) -> String {
    let mut run = step.run.trim_end().to_owned();
    if run.ends_with('\\') {
        run.push('\n');
    }
    if step.lang == Lang::Python {
        let mark = heredoc_mark(&run);
        return format!(
            "\"$(command -v python3 || command -v python)\" - <<'{mark}'\n{run}\n{mark}"
        );
    }
    makes_folders_again(&run)
}

const READS_ENV: &str = r#"while IFS= read -r line || [ -n "$line" ]; do
  case "${line%%=*}" in
    '') ;;
    *'<<'*)
      name=${line%%<<*} mark=${line#*<<} value=
      while IFS= read -r line && [ "$line" != "$mark" ]; do value="$value$line
"; done
      export "$name=${value%?}"
      ;;
    *) export "$line" ;;
  esac
done < "$GITHUB_ENV"
: > "$GITHUB_ENV"
"#;

const READS_PATH: &str = r#"while IFS= read -r line || [ -n "$line" ]; do
  [ -z "$line" ] || export PATH="$line:$PATH"
done < "$GITHUB_PATH"
: > "$GITHUB_PATH"
"#;

fn block(step: &Step) -> String {
    let mut text = String::new();
    if let Some((system, wanted)) = step.only_on {
        let not = if wanted { "" } else { "! " };
        _ = writeln!(text, "if {not}{}; then", system.guard());
    }
    if step.may_fail {
        text.push_str("set +e\n");
    }
    text.push_str("(\n");
    if step.may_fail {
        text.push_str("set -e\n");
    }
    if step.is_loose {
        text.push_str("set +e\n");
    }
    if step.lang == Lang::Bash {
        text.push_str("set -o pipefail\n");
    }
    if step.refuses_unset {
        text.push_str("set -u\n");
    }
    if step.lang != Lang::Python && super::shell::commands(&step.run).is_empty() {
        text.push_str(":\n");
    }
    for (name, value) in &step.env {
        _ = writeln!(text, "export {name}={}", value_word(value));
    }
    if let Some(dir) = &step.dir {
        _ = writeln!(text, "cd {}", quote(dir));
    }
    _ = writeln!(text, "{}\n)", body(step));
    if step.may_fail {
        text.push_str("set -e\n");
    }
    if step.run.contains("GITHUB_ENV") {
        text.push_str(READS_ENV);
    }
    if step.run.contains("GITHUB_PATH") {
        text.push_str(READS_PATH);
    }
    if step.only_on.is_some() {
        text.push_str("fi\n");
    }
    text
}

pub(super) const OPEN: char = '\u{E000}';
pub(super) const CLOSE: char = '\u{E001}';

pub(super) fn live(code: &str) -> String {
    format!("{OPEN}{code}{CLOSE}")
}

pub(super) fn in_script(text: &str) -> String {
    text.replace([OPEN, CLOSE], "")
}

pub(super) fn as_one_word(text: &str) -> String {
    if text.contains("<<") {
        return in_script(text);
    }
    let mut filled = String::new();
    let mut quote = None;
    let mut before = '\n';
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (_, OPEN) => {
                let code: String = chars.by_ref().take_while(|c| *c != CLOSE).collect();
                let mark = if quote.is_none() { "\"" } else { "" };
                _ = write!(filled, "{mark}{code}{mark}");
                before = CLOSE;
                continue;
            }
            (Some('#'), '\n') => quote = None,
            (Some(open), _) if c == open && open != '#' => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, '#') if before.is_whitespace() => quote = Some('#'),
            (None | Some('"'), '\\') => {
                filled.push(c);
                filled.extend(chars.next());
                before = c;
                continue;
            }
            _ => {}
        }
        filled.push(c);
        before = c;
    }
    filled
}

static MAKES_AN_ENVIRONMENT: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new(r"(?m)(^[ \t]*|&&[ \t]*|;[ \t]*)uv venv\b").ok());

fn value_word(value: &str) -> String {
    if !value.contains(OPEN) {
        return quote(value);
    }
    let mut word = String::from("\"");
    let mut is_live = false;
    for c in value.chars() {
        match c {
            OPEN => is_live = true,
            CLOSE => is_live = false,
            '"' | '\\' | '$' | '`' if !is_live => {
                word.push('\\');
                word.push(c);
            }
            _ => word.push(c),
        }
    }
    word.push('"');
    word
}

pub(super) fn compose(steps: &[Step]) -> Task {
    if let [only] = steps {
        let is_line = only.run.trim().lines().count() == 1 && !only.run.contains(';');
        if only.is_bare() && is_line && prelude(steps).is_empty() {
            return Task {
                run: Some(makes_folders_again(only.run.trim())),
                shell: Some(Shell::Bash),
                ..Task::default()
            };
        }
    }
    if !steps.is_empty() && steps.iter().all(|step| step.lang == Lang::Pwsh) {
        return pwsh(steps);
    }
    let mut text = String::from("set -e\n");
    text.push_str(&prelude(steps));
    for step in steps {
        _ = writeln!(text, "echo {}", quote(&format!("== {}", step.label())));
        text.push_str(&block(step));
    }
    Task {
        run: Some(text),
        shell: Some(Shell::Bash),
        ..Task::default()
    }
}

fn prelude(steps: &[Step]) -> String {
    let mut text = String::new();
    for (name, value) in PROVIDED {
        if steps.iter().any(|step| step.uses(name)) {
            _ = writeln!(text, "export {name}={value}");
        }
    }
    let files: Vec<&str> = ["GITHUB_ENV", "GITHUB_PATH"]
        .into_iter()
        .filter(|name| steps.iter().any(|step| step.uses(name)))
        .collect();
    for name in &files {
        _ = writeln!(text, "{name}=$(mktemp)\nexport {name}");
    }
    if !files.is_empty() {
        let shown: Vec<String> = files.iter().map(|name| format!("\"${name}\"")).collect();
        _ = writeln!(text, "trap 'rm -f {}' EXIT", shown.join(" "));
    }
    text
}

fn pwsh(steps: &[Step]) -> Task {
    const CHILD: &str = "& $rasp -NoProfile -NonInteractive -OutputFormat Text -Command {";
    let mut text =
        String::from("$ErrorActionPreference = 'Stop'\n$rasp = (Get-Process -Id $PID).Path\n");
    for step in steps {
        let literal = |value: &str| format!("'{}'", value.replace('\'', "''"));
        _ = writeln!(
            text,
            "Write-Output {}",
            literal(&format!("== {}", step.label()))
        );
        _ = writeln!(text, "{CHILD}\n$ErrorActionPreference = 'Stop'");
        for (name, value) in &step.env {
            _ = writeln!(text, "$env:{name} = {}", literal(value));
        }
        if let Some(dir) = &step.dir {
            _ = writeln!(text, "Set-Location -LiteralPath {}", literal(dir));
        }
        let run = step.run.trim_end();
        _ = writeln!(
            text,
            "{run}\nif ($LASTEXITCODE) {{ exit $LASTEXITCODE }}\n}}"
        );
        if !step.may_fail {
            text.push_str("if ($LASTEXITCODE) { exit $LASTEXITCODE }\n");
        }
    }
    text.push_str("exit 0\n");
    Task {
        run: Some(text),
        shell: Some(Shell::Pwsh),
        ..Task::default()
    }
}
