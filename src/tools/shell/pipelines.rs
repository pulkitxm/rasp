use std::ops::Range;
use std::path::Path;

use rasp_shell::Finding;

use super::yaml::{Text, Value, read, unquoted};

const SETUP: &str = "set -eo pipefail\n";
const FROM_OUTSIDE: [u16; 5] = [1090, 1091, 1128, 2153, 2154];
const AS_TEXT: u16 = 2016;
const IN_ANOTHER_JOB: [u16; 1] = [2034];
const OF_FIXED_VALUES: [u16; 6] = [2043, 2050, 2078, 2157, 2170, 2194];
const NOT_JOBS: [&str; 10] = [
    "after_script",
    "before_script",
    "cache",
    "default",
    "image",
    "include",
    "services",
    "spec",
    "stages",
    "variables",
];
const DEEPEST: usize = 20;
const MOST_TEXT: usize = 32 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Service {
    GitLab,
    CircleCi,
}

pub(super) struct Step {
    pub(super) text: String,
    pub(super) shell: &'static str,
    source: Text,
    start: usize,
    filled: Vec<Range<usize>>,
    service: Service,
}

pub(super) fn service(path: &Path) -> Option<Service> {
    let name = path.file_name()?.to_str()?;
    let folder = path.parent()?;
    let is_yaml = path
        .extension()
        .is_some_and(|ext| ext == "yml" || ext == "yaml");
    let names: Vec<_> = folder.iter().collect();
    let included = names
        .iter()
        .any(|name| *name == ".gitlab-ci" || *name == ".gitlab-ci.d")
        || names.windows(2).any(|pair| *pair == [".gitlab", "ci"]);
    if !is_yaml {
        None
    } else if included || name.ends_with("gitlab-ci.yml") {
        Some(Service::GitLab)
    } else {
        folder.ends_with(".circleci").then_some(Service::CircleCi)
    }
}

pub(super) fn steps(service: Service, source: &str) -> Result<Vec<Step>, String> {
    let documents = read(source)?;
    let mut found = Vec::new();
    let mut left = MOST_TEXT;
    for document in &documents {
        let mut pipeline = Pipeline {
            document,
            found: &mut found,
            left: &mut left,
        };
        match service {
            Service::GitLab => pipeline.gitlab(),
            Service::CircleCi => pipeline.circleci(document, 0),
        }
        .ok_or("its jobs repeat too much text to check them all")?;
    }
    Ok(found)
}

impl Step {
    fn new(source: Text, shell: &'static str, setup: &str, service: Service) -> Self {
        let source = match service {
            Service::GitLab => source,
            Service::CircleCi => unquoted(&source, |rest| {
                rest.starts_with("\\<<").then(|| (1, String::new()))
            }),
        };
        let (text, filled) = filled(&source.value, service);
        Self {
            text: format!("{setup}{text}"),
            shell,
            source,
            start: setup.len(),
            filled,
            service,
        }
    }

    pub(super) fn place(&self, finding: &Finding) -> Option<(usize, usize)> {
        let start = finding.start.checked_sub(self.start)?;
        let end = finding.end.checked_sub(self.start)?;
        let from = self.source.place(start)?;
        if end <= start {
            return Some((from, from));
        }
        let last = self
            .source
            .value
            .get(..end)?
            .chars()
            .next_back()?
            .len_utf8();
        Some((from, self.source.place(end - last)? + last))
    }

    pub(super) fn is_known(&self, finding: &Finding) -> bool {
        let filled = |range: &Range<usize>| {
            range.start + self.start <= finding.end && finding.start <= range.end + self.start
        };
        let code = &finding.code;
        !(FROM_OUTSIDE.contains(code)
            || *code == AS_TEXT && self.is_for_later_steps(finding)
            || self.service == Service::GitLab && IN_ANOTHER_JOB.contains(code)
            || !self.filled.is_empty() && OF_FIXED_VALUES.contains(code)
            || self.filled.iter().any(filled))
    }
}

impl Step {
    fn is_for_later_steps(&self, finding: &Finding) -> bool {
        let rest = self.text.get(finding.start..).unwrap_or_default();
        let line = rest.lines().next().unwrap_or_default();
        self.service == Service::CircleCi && line.contains("BASH_ENV")
    }
}

fn filled(text: &str, service: Service) -> (String, Vec<Range<usize>>) {
    let (open, close) = match service {
        Service::GitLab => ("$[[", "]]"),
        Service::CircleCi => ("<<", ">>"),
    };
    let mut out = String::with_capacity(text.len());
    let mut ranges = Vec::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(open) {
        out.push_str(before);
        let inner = after.split_once(close).map(|(inner, _)| inner);
        let inner = inner.filter(|inner| service == Service::GitLab || is_parameter(inner));
        if let Some(inner) = inner {
            let len = open.len() + inner.len() + close.len();
            ranges.push(out.len()..out.len() + len);
            out.extend(std::iter::repeat_n('_', len));
            rest = after.get(inner.len() + close.len()..).unwrap_or_default();
        } else {
            out.push_str(open);
            rest = after;
        }
    }
    out.push_str(rest);
    (out, ranges)
}

fn is_parameter(text: &str) -> bool {
    let name = text.trim().trim_start_matches(['#', '/', '^']).trim_start();
    !text.contains('\n')
        && ["parameters.", "pipeline.", "matrix.", "include("]
            .iter()
            .any(|start| name.starts_with(start))
}

struct Pipeline<'a> {
    document: &'a Value,
    found: &'a mut Vec<Step>,
    left: &'a mut usize,
}

impl<'a> Pipeline<'a> {
    fn spend(&mut self, amount: usize) -> Option<()> {
        *self.left = self.left.checked_sub(amount)?;
        Some(())
    }

    fn gather(&mut self, value: &Value, out: &mut Text, depth: usize) -> Option<()> {
        self.spend(1)?;
        if depth > DEEPEST {
            return Some(());
        }
        match value {
            Value::Text(text) => {
                self.spend(text.value.len())?;
                out.append(text);
                if !text.value.ends_with('\n') {
                    let end = text.value.len().saturating_sub(1);
                    out.push("\n", text.place(end).unwrap_or_default());
                }
            }
            Value::List(items) => {
                for item in items {
                    self.gather(item, out, depth + 1)?;
                }
            }
            Value::Reference(names) => {
                let start = self.document;
                let target = names
                    .iter()
                    .try_fold(start, |at, name| Some(&**at.get(name)?));
                if let Some(target) = target {
                    self.gather(target, out, depth + 1)?;
                }
            }
            Value::Map(_) | Value::Other => {}
        }
        Some(())
    }

    fn inherited(&mut self, job: &'a Value, key: &str) -> Option<Inherited<'a>> {
        let mut open = vec![(job, 0)];
        let mut whole = true;
        while let Some((job, depth)) = open.pop() {
            self.spend(1)?;
            if let Some(value) = job.get(key) {
                return Some(Inherited::Is(value));
            }
            let Some(parents) = job.get("extends") else {
                continue;
            };
            let single = matches!(**parents, Value::Text(_)).then_some(parents);
            for name in single.into_iter().chain(parents.items()) {
                let parent = name.text().and_then(|name| self.document.get(&name.value));
                match parent {
                    Some(parent) if depth < DEEPEST => open.push((parent, depth + 1)),
                    _ => whole = false,
                }
            }
        }
        Some(if whole {
            Inherited::Absent
        } else {
            Inherited::Unknown
        })
    }

    fn gitlab(&mut self) -> Option<()> {
        let document = self.document;
        let shared = |key| {
            let default = document.get("default").and_then(|default| default.get(key));
            default.or_else(|| document.get(key)).map(|value| &**value)
        };
        for (name, job) in document.entries() {
            if NOT_JOBS.contains(&name.as_str()) || self.on_windows(name, job, shared)? {
                continue;
            }
            if let Some(script) = job.get("script") {
                let before = match self.inherited(job, "before_script")? {
                    Inherited::Is(before) => Some(before),
                    Inherited::Absent if takes_defaults(job) => shared("before_script"),
                    _ => None,
                };
                self.gitlab_step(before.into_iter().chain([&**script]))?;
            }
            if let Some(after) = job.get("after_script") {
                self.gitlab_step([&**after])?;
            }
        }
        self.gitlab_step(shared("after_script"))
    }

    fn gitlab_step(&mut self, parts: impl IntoIterator<Item = &'a Value>) -> Option<()> {
        let mut text = Text::default();
        for part in parts {
            self.gather(part, &mut text, 0)?;
        }
        if !is_powershell(&text.value) && !text.value.trim().is_empty() {
            let step = Step::new(text, "bash", SETUP, Service::GitLab);
            self.found.push(step);
        }
        Some(())
    }

    fn on_windows(
        &mut self,
        name: &str,
        job: &'a Value,
        shared: impl Fn(&'static str) -> Option<&'a Value>,
    ) -> Option<bool> {
        let mut has_image = false;
        for key in ["tags", "image"] {
            let value = match self.inherited(job, key)? {
                Inherited::Is(value) => Some(value),
                Inherited::Absent => shared(key),
                Inherited::Unknown => None,
            };
            let Some(value) = value else { continue };
            has_image |= key == "image";
            let name = value.get("name").map(|name| &**name);
            let items = value.items().iter().map(|item| &**item);
            if [value].into_iter().chain(name).chain(items).any(is_windows) {
                return Some(true);
            }
        }
        if !has_image {
            let parents = job.get("extends").map(|parents| &**parents);
            let names = parents.map_or(&[][..], Value::items).iter();
            let mut parents = parents.into_iter().chain(names.map(|name| &**name));
            return Some(names_windows(name) || parents.any(is_windows));
        }
        Some(false)
    }

    fn circleci(&mut self, orb: &'a Value, depth: usize) -> Option<()> {
        for group in ["jobs", "commands"] {
            for (_, job) in orb.get(group).map_or(&[][..], |group| group.entries()) {
                let executor = job.get("executor");
                let executor = executor.map(|name| name.get("name").unwrap_or(name));
                let settings = executor
                    .and_then(|name| orb.get("executors")?.get(&name.text()?.value))
                    .map_or(&**job, |settings| &**settings);
                let machine = settings
                    .get("machine")
                    .and_then(|machine| machine.get("image"));
                if executor
                    .into_iter()
                    .chain(machine)
                    .any(|name| is_windows(name))
                {
                    continue;
                }
                let shell = job.get("shell").or_else(|| settings.get("shell"));
                if let Some(steps) = job.get("steps") {
                    self.runs(steps, shell.map(|shell| &**shell), 0)?;
                }
            }
        }
        for (_, inner) in orb.get("orbs").map_or(&[][..], |orbs| orbs.entries()) {
            if depth < DEEPEST {
                self.circleci(inner, depth + 1)?;
            }
        }
        Some(())
    }

    fn runs(&mut self, steps: &'a Value, outer: Option<&'a Value>, depth: usize) -> Option<()> {
        self.spend(1)?;
        if depth > DEEPEST {
            return Some(());
        }
        for (name, step) in steps.items().iter().flat_map(|step| step.entries()) {
            if name != "run" {
                if let Some(steps) = step.get("steps") {
                    self.runs(steps, outer, depth + 1)?;
                }
                continue;
            }
            let Some(text) = step.text().or_else(|| step.get("command")?.text()) else {
                continue;
            };
            self.spend(text.value.len() + 1)?;
            let shell = step.get("shell").map(|shell| &**shell).or(outer);
            let shell = match shell {
                None => Some(("bash", SETUP)),
                Some(shell) => shell.text().and_then(|shell| known(&shell.value)),
            };
            let Some((shell, setup)) = shell else {
                continue;
            };
            if !text.value.trim().is_empty() && !is_powershell(&text.value) {
                let step = Step::new(text.clone(), shell, setup, Service::CircleCi);
                self.found.push(step);
            }
        }
        Some(())
    }
}

enum Inherited<'a> {
    Is(&'a Value),
    Absent,
    Unknown,
}

fn takes_defaults(job: &Value) -> bool {
    let limit = job.get("inherit").and_then(|limit| limit.get("default"));
    limit.is_none_or(|limit| {
        let names = limit.items().iter().map(|name| &**name);
        let mut names = names.chain([&**limit]).filter_map(Value::text);
        names.any(|name| matches!(name.value.as_str(), "true" | "before_script"))
    })
}

fn is_windows(name: &Value) -> bool {
    name.text().is_some_and(|name| names_windows(&name.value))
}

fn names_windows(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let short = name.split(|c: char| !c.is_ascii_alphanumeric()).next();
    name.contains("windows")
        || name.contains("powershell")
        || matches!(short, Some("win" | "win32" | "win64"))
}

fn is_powershell(text: &str) -> bool {
    text.lines().map(str::trim_start).any(|line| {
        let first = line.split_ascii_whitespace().next().unwrap_or_default();
        let is_verb = first.split_once('-').is_some_and(|(verb, noun)| {
            verb.starts_with(|c: char| c.is_ascii_uppercase())
                && noun.starts_with(|c: char| c.is_ascii_uppercase())
                && verb.chars().chain(noun.chars()).all(char::is_alphabetic)
        });
        let sets = first.starts_with('$') && line.contains(" = ");
        let drive = first.as_bytes().get(1..3) == Some(b":\\") || first.starts_with(".\\");
        is_verb || sets || drive || line.starts_with("& ") || line.to_lowercase().contains("$env:")
    })
}

fn known(command: &str) -> Option<(&'static str, &'static str)> {
    let mut words = command.split_ascii_whitespace();
    let program = words
        .next()?
        .trim_start_matches('#')
        .trim_start_matches('!');
    let shell = match program.rsplit('/').next()? {
        "sh" => "sh",
        "bash" => "bash",
        "dash" => "dash",
        "ksh" => "ksh",
        _ => return None,
    };
    let stops = words.any(|word| {
        word.strip_prefix('-')
            .is_some_and(|flags| !flags.starts_with('-') && flags.contains('e'))
    });
    Some((shell, if stops { "set -e\n" } else { "" }))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Service, service, steps};

    fn texts(service: Service, source: &str) -> Vec<String> {
        let steps = steps(service, source).unwrap();
        steps.into_iter().map(|step| step.text).collect()
    }

    #[test]
    fn files_are_known_by_their_names() {
        for (path, known) in [
            (".gitlab-ci.yml", true),
            ("ci/build.gitlab-ci.yml", true),
            (".circleci/config.yml", true),
            ("config.yml", false),
            (".gitlab/ci/test/all.yaml", true),
            (".gitlab-ci/all.yml", true),
            (".gitlab-ci.d/all.yml", true),
            ("debian/gitlab-ci.yml", true),
            (".gitlab-ci/all.sh", false),
            ("ci/other.yml", false),
        ] {
            assert_eq!(service(Path::new(path)).is_some(), known, "{path}");
        }
    }

    #[test]
    fn a_gitlab_job_runs_its_scripts_together() {
        let source = "\
default:
  before_script:
    - a
build:
  script:
    - b
    - [c, d]
    - |
      e
      f
  after_script:
    - g
test:
  before_script: []
  script: h
.hidden:
  script:
    - !reference [build, after_script]
    - !reference [elsewhere, script]
    - i
.base:
  before_script: j
child:
  extends: [.base]
  script: k
alone:
  inherit: {default: [retry]}
  script: m
job-windows:
  script: dir
for-windows:
  image: linux
  before_script: []
  script: n
unknown:
  extends: .elsewhere
  script: l
.windows:
  tags: [win32-ps]
inherits:
  extends: .windows
  script: dir
windows:
  tags: [windows]
  script:
    - i
powershell:
  script:
    - Get-Item x
trigger:
  trigger: other
";
        assert_eq!(
            texts(Service::GitLab, source),
            [
                "set -eo pipefail\na\nb\nc\nd\ne\nf\n",
                "set -eo pipefail\ng\n",
                "set -eo pipefail\nh\n",
                "set -eo pipefail\na\ng\ni\n",
                "set -eo pipefail\nj\nk\n",
                "set -eo pipefail\nm\n",
                "set -eo pipefail\nn\n",
                "set -eo pipefail\nl\n",
            ]
        );
    }

    #[test]
    fn every_circleci_command_is_a_script() {
        let source = "\
commands:
  setup:
    steps:
      - run: a
executors:
  posix:
    shell: /bin/sh
  other:
    machine:
      image: windows-server
jobs:
  first:
    executor: posix
    steps:
      - run: e
  second:
    executor: {name: other}
    steps:
      - run: f
  build:
    steps:
      - checkout
      - run:
          name: b
          command: c << parameters.version >> \\<<EOF
      - when:
          condition: x
          steps:
            - run:
                shell: /bin/sh -e
                command: d
      - run:
          shell: python3
          command: print(1)
";
        assert_eq!(
            texts(Service::CircleCi, source),
            [
                "e",
                &format!("set -eo pipefail\nc {} <<EOF", "_".repeat(24)),
                "set -e\nd",
                "set -eo pipefail\na",
            ]
        );
    }

    #[test]
    fn repeated_text_is_reported_and_not_dropped() {
        use std::fmt::Write as _;
        let mut source = String::from("a0: &a0 [xxxxxxxxxx, xxxxxxxxxx]\n");
        for level in 1..15 {
            let below = format!("*a{}", level - 1);
            let list = vec![below; 10].join(", ");
            writeln!(source, "a{level}: &a{level} [{list}]").unwrap();
        }
        source.push_str("job:\n  script: *a14\n");
        assert!(steps(Service::GitLab, &source).is_err());
    }
}
