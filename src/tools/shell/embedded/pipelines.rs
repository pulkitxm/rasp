use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::rc::Rc;

use super::text::Text;
use super::yaml::{Refused, TOO_REPEATED, Value, read, unquoted};
use super::{IN_ANOTHER_JOB, Kind, Shell, Step, holds_a_batch_command, is_for_windows, masked};

const BASH: Shell = Shell::new("bash").that_stops();
const FOR_LATER_STEPS: u32 = 2016;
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
const POWERSHELL_VERBS: [&str; 34] = [
    "Add",
    "Clear",
    "Compress",
    "Convert",
    "ConvertFrom",
    "ConvertTo",
    "Copy",
    "Disable",
    "Enable",
    "Expand",
    "Export",
    "ForEach",
    "Get",
    "Import",
    "Install",
    "Invoke",
    "Join",
    "Move",
    "New",
    "Out",
    "Read",
    "Remove",
    "Rename",
    "Resolve",
    "Select",
    "Set",
    "Sort",
    "Start",
    "Stop",
    "Test",
    "Update",
    "Wait",
    "Where",
    "Write",
];
const DEEPEST: usize = 20;
const MOST_WALKED: usize = 16 << 20;
const MOST_TEXT: usize = 8 << 20;

pub(super) fn steps(kind: Kind, source: &str, shell: Shell) -> Result<Vec<Step>, String> {
    let documents = match read(source) {
        Err(Refused::Invalid(_)) if matches!(kind, Kind::Package | Kind::Action) => Vec::new(),
        documents => documents?,
    };
    let mut found = HashMap::new();
    let mut left = MOST_WALKED;
    let mut text_left = MOST_TEXT;
    for document in &documents {
        let entries = document.entries().iter();
        let mut pipeline = Pipeline {
            document,
            names: entries.map(|(name, value)| (&**name, value)).collect(),
            found: &mut found,
            left: &mut left,
            text_left: &mut text_left,
        };
        match kind {
            Kind::CircleCi => pipeline.circleci(document, 0),
            Kind::Action => pipeline.action(),
            Kind::Package => pipeline.package(shell),
            Kind::GitLab => pipeline.gitlab(),
            Kind::Make | Kind::Markdown => Some(()),
        }
        .ok_or(TOO_REPEATED)?;
    }
    let mut found: Vec<_> = found.into_iter().collect();
    found.sort_unstable_by_key(|(_, order)| *order);
    Ok(found.into_iter().map(|(step, _)| step).collect())
}

struct Pipeline<'a> {
    document: &'a Value,
    names: HashMap<&'a str, &'a Rc<Value>>,
    found: &'a mut HashMap<Step, usize>,
    left: &'a mut usize,
    text_left: &'a mut usize,
}

impl<'a> Pipeline<'a> {
    fn spend(&mut self, amount: usize) -> Option<()> {
        *self.left = self.left.checked_sub(amount)?;
        Some(())
    }

    fn add(&mut self, step: Step) -> Option<()> {
        let order = self.found.len();
        if let Entry::Vacant(entry) = self.found.entry(step) {
            *self.text_left = self.text_left.checked_sub(entry.key().text.len())?;
            let _order = entry.insert(order);
        }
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
                self.spend(names.weight())?;
                let names = names.items().iter().filter_map(|name| name.text());
                let mut names = names.map(|name| name.value.as_str());
                let first = names.next();
                let mut target = first.and_then(|first| self.names.get(first).copied());
                for name in names {
                    let Some(outer) = target else { break };
                    self.spend(outer.weight())?;
                    target = outer.get(name);
                }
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
            self.spend(job.weight())?;
            if let Some(value) = job.get(key) {
                return Some(Inherited::Is(value));
            }
            let Some(parents) = job.get("extends") else {
                continue;
            };
            self.spend(parents.weight())?;
            let single = matches!(**parents, Value::Text(_)).then_some(parents);
            for name in single.into_iter().chain(parents.items()) {
                let parent = name.text().and_then(|name| self.names.get(&*name.value));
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
        let default = document.get("default");
        let shared = ["before_script", "after_script", "tags", "image"].map(|key| {
            let value = default.and_then(|default| default.get(key));
            (key, value.or_else(|| document.get(key)))
        });
        let shared = |key| {
            let (_, value) = shared.iter().find(|(name, _)| *name == key)?;
            value.map(|value| &**value)
        };
        let mut is_shared_used = false;
        for (name, job) in document.entries() {
            self.spend(job.weight())?;
            if NOT_JOBS.contains(&name.as_str()) || self.on_windows(name, job, shared)? {
                continue;
            }
            if job
                .get("script")
                .or_else(|| job.get("before_script"))
                .is_some()
            {
                let before = match self.inherited(job, "before_script")? {
                    Inherited::Is(before) => Some(before),
                    Inherited::Absent if self.takes_defaults(job)? => {
                        is_shared_used = true;
                        shared("before_script")
                    }
                    _ => None,
                };
                let script = match self.inherited(job, "script")? {
                    Inherited::Is(script) => Some(script),
                    _ => None,
                };
                self.gitlab_step(before.into_iter().chain(script))?;
            }
            if let Some(after) = job.get("after_script") {
                self.gitlab_step([&**after])?;
            }
        }
        let default = default.map_or(document, |default| &**default);
        if self.on_windows("", default, shared)? {
            return Some(());
        }
        if !is_shared_used {
            self.gitlab_step(shared("before_script"))?;
        }
        self.gitlab_step(shared("after_script"))
    }

    fn gitlab_step(&mut self, parts: impl IntoIterator<Item = &'a Value>) -> Option<()> {
        let mut text = Text::default();
        for part in parts {
            self.gather(part, &mut text, 0)?;
        }
        if !runs_elsewhere(&text.value) && !text.value.trim().is_empty() {
            let step = gitlab_script(text);
            self.add(step)?;
        }
        Some(())
    }

    fn takes_defaults(&mut self, job: &Value) -> Option<bool> {
        let Some(limit) = job.get("inherit").and_then(|limit| limit.get("default")) else {
            return Some(true);
        };
        self.spend(limit.weight())?;
        let names = limit.items().iter().map(|name| &**name);
        let mut names = names.chain([&**limit]).filter_map(Value::text);
        Some(names.any(|name| matches!(name.value.as_str(), "true" | "before_script")))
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
            self.spend(value.weight())?;
            has_image |= key == "image";
            let name = value.get("name").map(|name| &**name);
            let items = value.items().iter().map(|item| &**item);
            let is_windows = |value: &Value| {
                let compiles_elsewhere =
                    |name: &Text| name.value.to_ascii_lowercase().contains("cross");
                is_windows(value) && !value.text().is_some_and(compiles_elsewhere)
            };
            if items.chain(name).chain([value]).any(is_windows) {
                return Some(true);
            }
        }
        if !has_image {
            let parents = job.get("extends").map(|parents| &**parents);
            self.spend(parents.map_or(0, Value::weight))?;
            let names = parents.map_or(&[][..], Value::items).iter();
            let mut parents = parents.into_iter().chain(names.map(|name| &**name));
            return Some(names_windows(name) || parents.any(is_windows));
        }
        Some(false)
    }

    fn action(&mut self) -> Option<()> {
        let steps = self.document.get("runs").and_then(|runs| runs.get("steps"));
        for step in steps.map_or(&[][..], |steps| steps.items()) {
            self.spend(step.weight())?;
            let shell = step.get("shell").and_then(|shell| shell.text());
            self.spend(shell.map_or(0, |shell| shell.value.len()))?;
            let shell = shell.and_then(|shell| match shell.value.trim() {
                "bash" => Some(BASH),
                "sh" => Some(Shell::new("sh").that_stops()),
                command => Shell::known(command),
            });
            let script = step.get("run").and_then(|run| run.text());
            if let Some((script, shell)) = script.zip(shell) {
                self.spend(script.value.len() + 1)?;
                let (script, filled) = masked(script.clone(), ("${{", "}}"), |_| true);
                self.add(Step::new(script, filled, Some(shell), Vec::new()))?;
            }
        }
        Some(())
    }

    fn package(&mut self, shell: Shell) -> Option<()> {
        let scripts = self.document.get("scripts");
        for (name, script) in scripts.map_or(&[][..], |scripts| scripts.entries()) {
            let is_left_out = |script: &Text| {
                is_note(name, &script.value) || names_windows(name) || is_for_windows(&script.value)
            };
            if let Some(script) = script.text().filter(|script| !is_left_out(script)) {
                self.spend(script.value.len() + 1)?;
                let step = Step::new(script.clone(), Vec::new(), Some(shell), Vec::new());
                self.add(step)?;
            }
        }
        Some(())
    }

    fn circleci(&mut self, orb: &'a Value, depth: usize) -> Option<()> {
        self.spend(orb.weight())?;
        let executors = orb.get("executors").map(|executors| executors.entries());
        let executors = executors.unwrap_or_default().iter();
        self.spend(executors.len())?;
        let executors: HashMap<&str, _> = executors.map(|(name, value)| (&**name, value)).collect();
        for group in ["jobs", "commands"] {
            for (_, job) in orb.get(group).map_or(&[][..], |group| group.entries()) {
                self.spend(job.weight())?;
                let executor = job.get("executor");
                let executor = executor.map(|name| name.get("name").unwrap_or(name));
                let settings = executor
                    .and_then(|name| executors.get(&*name.text()?.value))
                    .map_or(&**job, |settings| &**settings);
                let machine = settings
                    .get("machine")
                    .and_then(|machine| machine.get("image"));
                let names = executor.into_iter().chain(machine);
                let names = names.map(|name| name.weight()).sum::<usize>();
                self.spend(settings.weight() + names)?;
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
        self.spend(steps.weight() + outer.map_or(0, Value::weight))?;
        if depth > DEEPEST {
            return Some(());
        }
        for (name, step) in steps.items().iter().flat_map(|step| step.entries()) {
            self.spend(step.weight())?;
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
            self.spend(shell.map_or(0, Value::weight))?;
            let shell = shell.map_or(Some(BASH), |shell| Shell::known(&shell.text()?.value));
            let Some(shell) = shell else {
                continue;
            };
            if !text.value.trim().is_empty() && !runs_elsewhere(&text.value) {
                self.add(circleci_script(text, shell))?;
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

fn is_windows(name: &Value) -> bool {
    name.text().is_some_and(|name| names_windows(&name.value))
}

fn names_windows(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let mut parts = name.split(|c: char| !c.is_ascii_alphanumeric());
    let is_version = |part: &str| {
        part.strip_prefix("win")
            .is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
    };
    name.contains("windows")
        || name.contains("powershell")
        || parts.next() == Some("win")
        || name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(is_version)
}

fn is_note(name: &str, script: &str) -> bool {
    name.starts_with("//")
        || name.starts_with(['#', '-', '=', '*'])
        || !script.contains(char::is_alphanumeric)
}

fn gitlab_script(source: Text) -> Step {
    let (source, filled) = masked(source, ("$[[", "]]"), |_| true);
    Step::new(source, filled, Some(BASH), IN_ANOTHER_JOB.to_vec())
}

fn circleci_script(source: &Text, shell: Shell) -> Step {
    let escaped = |rest: &str| rest.starts_with("\\<<").then(|| (1, String::new()));
    let source = unquoted(source, escaped);
    let (source, filled) = masked(source, ("<<", ">>"), is_parameter);
    let later = source.value.contains("BASH_ENV");
    let never = later.then_some(FOR_LATER_STEPS).into_iter();
    let never = never.chain(IN_ANOTHER_JOB).collect();
    Step::new(source, filled, Some(shell), never)
}

fn is_parameter(text: &str) -> bool {
    let name = text.trim().trim_start_matches(['#', '/', '^']).trim_start();
    !text.contains('\n')
        && ["parameters.", "pipeline.", "matrix.", "include("]
            .iter()
            .any(|start| name.starts_with(start))
}

fn reads_environment(line: &str) -> bool {
    let mut marks = line
        .match_indices("$env:")
        .chain(line.match_indices("$Env:"));
    marks.any(|(at, mark)| {
        let before = line.get(..at).and_then(|text| text.chars().next_back());
        let after = line.get(at + mark.len()..).unwrap_or_default();
        after.starts_with(|c: char| c.is_ascii_alphabetic())
            && before.is_none_or(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '(' | '='))
    })
}

fn starts_with_a_verb(command: &str) -> bool {
    let first = command.split_ascii_whitespace().next().unwrap_or_default();
    first.split_once('-').is_some_and(|(verb, noun)| {
        POWERSHELL_VERBS.contains(&verb)
            && noun.starts_with(|c: char| c.is_ascii_uppercase())
            && noun.chars().all(char::is_alphanumeric)
    })
}

fn runs_elsewhere(text: &str) -> bool {
    is_powershell(text) || holds_a_batch_command(text)
}

fn is_powershell(text: &str) -> bool {
    text.lines().map(str::trim_start).any(|line| {
        let first = line.split_ascii_whitespace().next().unwrap_or_default();
        let mut commands = line.split(['(', '{', '|']);
        let is_verb = commands.any(starts_with_a_verb);
        let mut words = line.split_ascii_whitespace();
        let sets = first.starts_with('$') && matches!(words.nth(1), Some("=" | "+="));
        let drive = first.as_bytes().get(1..3) == Some(b":\\") || first.starts_with(".\\");
        let calls = line.strip_prefix("& ");
        let calls = calls.is_some_and(|name| name.starts_with(['"', '\'', '$', '.']));
        is_verb || sets || drive || calls || reads_environment(line)
    })
}

#[cfg(test)]
mod tests {
    use super::{Kind, Shell, Step, TOO_REPEATED, Text, is_parameter, is_powershell, masked};

    fn steps(kind: Kind, source: &str) -> Result<Vec<Step>, String> {
        super::steps(kind, source, Shell::new("sh"))
    }

    fn texts(kind: Kind, source: &str) -> Vec<String> {
        let steps = steps(kind, source).unwrap();
        steps.into_iter().map(|step| step.text).collect()
    }

    fn refusal(kind: Kind, source: &str) -> String {
        steps(kind, source).err().unwrap()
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
  image: dockcross/windows-static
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
server:
  image: {name: mcr.microsoft.com/windows/servercore}
  script: dir
variable:
  image: $WINDOWS_IMAGE
  script: dir
powershell:
  script:
    - Get-Item x
trigger:
  trigger: other
";
        assert_eq!(
            texts(Kind::GitLab, source),
            [
                "#!/bin/bash -e\na\nb\nc\nd\ne\nf\n",
                "#!/bin/bash -e\ng\n",
                "#!/bin/bash -e\nh\n",
                "#!/bin/bash -e\na\ng\ni\n",
                "#!/bin/bash -e\nj\n",
                "#!/bin/bash -e\nj\nk\n",
                "#!/bin/bash -e\nm\n",
                "#!/bin/bash -e\nn\n",
                "#!/bin/bash -e\nl\n",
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
            texts(Kind::CircleCi, source),
            [
                "#!/bin/sh\ne",
                &format!("#!/bin/bash -e\nc {} <<EOF", "_".repeat(24)),
                "#!/bin/sh -e\nd",
                "#!/bin/bash -e\na",
            ]
        );
    }

    #[test]
    fn the_steps_of_a_composite_action_are_scripts() {
        let source = "\
runs:
  using: composite
  steps:
    - uses: a/b@v1
    - run: a ${{ inputs.b }}
      shell: bash
    - run: c
      shell: sh
    - run: d
      shell: pwsh
    - run: e
      shell: bash {0}
";
        assert_eq!(
            texts(Kind::Action, source),
            [
                format!("#!/bin/bash -e\na {}", "_".repeat(15)),
                "#!/bin/sh -e\nc".to_owned(),
                "#!/bin/bash\ne".to_owned(),
            ]
        );
    }

    #[test]
    fn the_scripts_of_a_package_are_scripts() {
        let source = "{\n\t\"name\": \"a\",\n\t\"scripts\": {\n\t\t\"b\": \"c \\\"$D\\\" && e\"\n\t},\n\t\"g\": {\"scripts\": {\"h\": \"i\"}}\n}\n";
        assert_eq!(texts(Kind::Package, source), ["#!/bin/sh\nc \"$D\" && e"]);
        let source = "{\"scripts\": {\"//\": \"a;\", \"--b--\": \"b\", \"c\": \"==\", \"win:d\": \"d\", \"e\": \"e\"}}";
        assert_eq!(texts(Kind::Package, source), ["#!/bin/sh\ne"]);
        for source in ["[]", ""] {
            assert_eq!(texts(Kind::Package, source).len(), 0);
        }
        for kind in [Kind::Package, Kind::Action] {
            assert_eq!(texts(kind, "{\"scripts\": {").len(), 0);
            assert_eq!(
                refusal(kind, &"[".repeat(200_000)),
                "is nested more than 100 levels deep"
            );
        }
        assert!(refusal(Kind::GitLab, "{\"a\": {").starts_with("is not valid YAML: "));
    }

    #[test]
    fn a_gitlab_setup_is_checked_when_the_script_is_elsewhere() {
        for (source, want) in [
            (
                ".base:\n  script: a\nb:\n  extends: .base\n  before_script: c\n",
                &["a\n", "c\na\n"][..],
            ),
            ("b:\n  extends: .x\n  before_script: c\n", &["c\n"]),
            (
                "default:\n  before_script: c\nb:\n  extends: .x\n",
                &["c\n"],
            ),
            (
                "before_script: c\nafter_script: d\ndefault:\n  tags: [windows]\n",
                &[],
            ),
            (
                "default:\n  before_script: c\nb:\n  script: a\n",
                &["c\na\n"],
            ),
        ] {
            let want: Vec<_> = want
                .iter()
                .map(|text| format!("#!/bin/bash -e\n{text}"))
                .collect();
            assert_eq!(texts(Kind::GitLab, source), want, "{source}");
        }
    }

    #[test]
    fn powershell_is_told_from_sh() {
        for text in [
            "$x = 1",
            "$x += 1",
            "Get-Item x",
            "& 'C:\\a b.exe'",
            "C:\\a.exe",
            "echo $env:A",
            "cd \"$env:temp\"",
            "if (Test-Path $x) { b }",
            "$(Get-Item $x).Delete()",
            "a | Out-Null",
        ] {
            assert!(is_powershell(text), "{text}");
        }
        for text in [
            "$SUDO sed -i 's/a = b/c/' f",
            "cat <<E\nPre-Release x\nE",
            "a \\\n& wait",
            "X-Y a",
            "docker push app-$ENV:$TAG",
            "docker push app-$ENV:LATEST",
            "docker push app:$env:latest",
            "echo \"Test-Suite (New-York)\"",
        ] {
            assert!(!is_powershell(text), "{text}");
        }
    }

    #[test]
    fn only_whole_references_are_masked() {
        let masked = |text: &str| {
            let mut source = Text::default();
            source.push(text, 0);
            let (text, ranges) = masked(source, ("<<", ">>"), is_parameter);
            (text.value, ranges)
        };
        let name = "<< matrix.a >>";
        let hidden = "_".repeat(name.len());
        let (text, ranges) = masked(&format!("a << b; {name}{name} >> c << d"));
        assert_eq!(text, format!("a << b; {hidden}{hidden} >> c << d"));
        assert_eq!(ranges, [8..22, 22..36]);
        let many = format!("{} >>", "a << b;\n".repeat(1 << 20));
        assert_eq!(masked(&many).0, many);
    }

    #[test]
    fn a_shared_script_is_checked_once() {
        let jobs = |line: &str| -> String {
            let job = |at| format!("j{at}:\n  script: {line}\n");
            (0..1_000).map(job).collect()
        };
        let script = "    echo $x\n".repeat(1_000);
        let source = format!(".s: &s |\n{script}{}", jobs("*s"));
        assert_eq!(steps(Kind::GitLab, &source).unwrap().len(), 1);
        let source = jobs("echo $x");
        assert_eq!(steps(Kind::GitLab, &source).unwrap().len(), 1_000);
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
        assert_eq!(refusal(Kind::GitLab, &source), TOO_REPEATED);

        let mut orbs = String::from("o0: &o0 {jobs: {}}\n");
        for level in 1..20 {
            let below = format!("*o{}", level - 1);
            let keys: Vec<String> = (0..9).map(|key| format!("k{key}: {below}")).collect();
            writeln!(
                orbs,
                "o{level}: &o{level} {{orbs: {{{}}}}}",
                keys.join(", ")
            )
            .unwrap();
        }
        orbs.push_str("orbs: {a: *o19}\n");
        assert_eq!(refusal(Kind::CircleCi, &orbs), TOO_REPEATED);

        let list = "- q\n".repeat(10_000);
        let jobs = |line: &str| -> String {
            let job = |at| format!("  j{at}: {line}\n");
            (0..10_000).map(job).collect()
        };
        for (kind, source) in [
            (
                Kind::GitLab,
                format!(
                    "l: &l\n{list}{}",
                    jobs("{script: a, tags: *l}").replace("  j", "j")
                ),
            ),
            (
                Kind::GitLab,
                format!(
                    "l: &l\n{list}{}",
                    jobs("{script: a, extends: *l}").replace("  j", "j")
                ),
            ),
            (
                Kind::GitLab,
                format!(
                    "l: &l\n{list}{}",
                    jobs("{script: a, inherit: {default: *l}}").replace("  j", "j")
                ),
            ),
            (
                Kind::CircleCi,
                format!("l: &l\n{list}jobs:\n{}", jobs("{steps: *l}")),
            ),
            (
                Kind::CircleCi,
                format!(
                    "o: &o\n  jobs:\n{}orbs:\n{}",
                    jobs("{}").replace("  j", "    j"),
                    jobs("*o")
                ),
            ),
        ] {
            assert_eq!(refusal(kind, &source), TOO_REPEATED, "{kind:?}");
        }

        let key = |at| format!("  k{at}: b\n");
        let keys: String = (0..1000).map(key).collect();
        let mut jobs = format!("j0:\n{keys}");
        for level in 1..14 {
            let below = level - 1;
            writeln!(
                jobs,
                "j{level}:\n{keys}  script: a\n  extends: [j{below}, j{below}]"
            )
            .unwrap();
        }
        assert_eq!(refusal(Kind::GitLab, &jobs), TOO_REPEATED);
    }
}
