use std::path::Path;
use std::rc::Rc;
use std::sync::LazyLock;

use regex::Regex;

use super::branding::{is_color, is_icon};
use super::{Context, Rule};
use crate::actions::ast::{Exec, ExecAction, Pos, Step};
use crate::actions::go::{from, quote, sorted_quotes, sub};
use crate::actions::metadata::{Input, Interface, LocalAction, Popular, Runs, popular_action};
use crate::actions::project::clean;
use crate::actions::report::Reports;

const METADATA_URL: &str =
    "https://docs.github.com/en/actions/creating-actions/metadata-syntax-for-github-actions";
const DOCKER_SCHEME: &str = "docker://";

static NEWLINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[\t\n\x0c\r ]*\r?\n[\t\n\x0c\r ]*").ok());

pub(super) struct Action;

fn check_inputs(
    interface: &Interface,
    exec: &ExecAction,
    pos: Pos,
    described: &str,
    out: &mut Reports,
) {
    for (id, given) in &exec.inputs {
        let Some(input) = interface.inputs.get(id) else {
            let names = interface.inputs.values().map(|input| &input.name);
            out.add(
                given.name.pos,
                format!(
                    "input {} is not defined in action {described}. available inputs are {}",
                    quote(&given.name.value),
                    sorted_quotes(names)
                ),
            );
            continue;
        };
        if !input.deprecated || input.required {
            continue;
        }
        let reason = input.deprecation.trim_end_matches(['.', ' ']);
        let reason = NEWLINE
            .as_ref()
            .map_or_else(|| reason.into(), |newline| newline.replace_all(reason, " "));
        let separator = if reason.is_empty() { "" } else { ": " };
        out.add(
            given.name.pos,
            format!(
                "avoid using deprecated input {} in action {described}{separator}{reason}",
                quote(&given.name.value)
            ),
        );
    }
    let required = || interface.inputs.iter().filter(|(_, input)| input.required);
    for (_, input) in required().filter(|(id, _)| !exec.inputs.contains_key(*id)) {
        out.add(
            pos,
            format!(
                "missing input {} which is required by action {described}. all required inputs are {}",
                quote(&input.name),
                sorted_quotes(required().map(|(_, input)| &input.name))
            ),
        );
    }
}

fn check_repository(spec: &str, exec: &ExecAction, pos: Pos, out: &mut Reports) {
    let mut invalid = |reason: &str| {
        out.add(
            pos,
            format!(
                "specifying action {} in invalid format because {reason}. available formats are \"{{owner}}/{{repo}}@{{ref}}\" or \"{{owner}}/{{repo}}/{{path}}@{{ref}}\"",
                quote(spec)
            ),
        );
    };
    let Some((path, reference)) = spec.split_once('@') else {
        return invalid("ref is missing");
    };
    let Some((owner, rest)) = path.split_once('/') else {
        return invalid("owner is missing");
    };
    let repository = rest.split('/').next().unwrap_or_default();
    if owner.is_empty() || repository.is_empty() || reference.is_empty() {
        invalid("owner and repo and ref should not be empty");
    }
    match popular_action(spec) {
        Some(Popular::Outdated) => out.add(
            pos,
            format!(
                "the runner of {} action is too old to run on GitHub Actions. update the action's version to fix this issue",
                quote(spec)
            ),
        ),
        Some(Popular::Current(interface)) if !interface.skip_inputs => {
            check_inputs(&interface, exec, pos, &quote(spec), out);
        }
        _ => {}
    }
}

fn url_fault(uri: &str) -> Option<String> {
    if uri.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Some("net/url: invalid control character in URL".to_owned());
    }
    let uri = uri.split('#').next().unwrap_or_default();
    let rest = from(uri, DOCKER_SCHEME.len());
    let rest = rest.split('?').next().unwrap_or_default();
    let (authority, path) = rest.split_at_checked(rest.find('/').unwrap_or(rest.len()))?;
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let escape_at = |text: &str, at: usize, is_host: bool| {
        let end = (at + 3).min(text.len());
        let escape = sub(text, at, end);
        let digits = from(escape, 1);
        let ascii = digits.starts_with(|c: char| c.is_ascii_digit() && c < '8');
        let valid = escape.len() == 3
            && digits.bytes().all(|b| b.is_ascii_hexdigit())
            && !(is_host && ascii && escape != "%25");
        (!valid).then(|| format!("invalid URL escape {}", quote(escape)))
    };
    let escape_fault = |text: &str, is_host: bool| {
        text.match_indices('%')
            .find_map(|(at, _)| escape_at(text, at, is_host))
    };
    let allowed = |c: char| {
        !c.is_ascii() || c.is_ascii_alphanumeric() || "-_.~!$&'()*+,;=:[]<>\"%".contains(c)
    };
    if host.starts_with('[') && !host.contains(']') {
        return Some("missing ']' in host".to_owned());
    }
    escape_fault(host, true)
        .or_else(|| {
            host.chars()
                .find(|c| !allowed(*c))
                .map(|c| format!("invalid character {} in host name", quote(&c.to_string())))
        })
        .or_else(|| escape_fault(path, false))
}

fn check_docker(spec: &str, pos: Pos, out: &mut Reports) {
    let (uri, tag) = from(spec, DOCKER_SCHEME.len())
        .find(':')
        .map(|at| at + DOCKER_SCHEME.len())
        .map_or((spec, None), |at| {
            (sub(spec, 0, at), Some(from(spec, at + 1)))
        });
    if let Some(fault) = url_fault(uri) {
        out.add(
            pos,
            format!(
                "URI for Docker container {0} is invalid: parse {0}: {fault} (tag={1})",
                quote(uri),
                tag.unwrap_or_default()
            ),
        );
    }
    if tag == Some("") {
        out.add(
            pos,
            format!("tag of Docker action should not be empty: {}", quote(uri)),
        );
    }
}

struct RunsCheck<'a> {
    runs: &'a Runs,
    action: String,
    dir: &'a Path,
    shown_dir: String,
    pos: Pos,
    inputs: &'a mut Vec<Input>,
    out: &'a mut Reports,
}

impl RunsCheck<'_> {
    fn add(&mut self, message: String) {
        self.out.add(self.pos, message);
    }

    fn missing(&mut self, key: &str, kind: &str) {
        self.add(format!(
            "\"{key}\" is required in \"runs\" section because {} is a {kind} action. the action is defined at {}",
            self.action, self.shown_dir
        ));
    }

    fn refuse(&mut self, kind: &str, keys: &[&str]) {
        for key in keys {
            let present = match *key {
                "steps" => self.runs.steps.is_some_and(|steps| steps > 0),
                "args" => self.runs.args,
                "env" => self.runs.env,
                key => !self.runs.text(key).is_empty(),
            };
            if present {
                self.add(format!(
                    "\"{key}\" is not allowed in \"runs\" section because {} is a {kind} action. the action is defined at {}",
                    self.action, self.shown_dir
                ));
            }
        }
    }

    fn check_file(&mut self, key: &str) {
        let file = self.runs.text(key);
        if file.is_empty() {
            return;
        }
        let path = clean(&self.dir.join(file.trim_start_matches('/')));
        let missing = std::fs::metadata(&path)
            .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound);
        self.inputs.push(Input::Existence(path));
        if missing {
            self.add(format!(
                "file {} does not exist in {}. it is specified at \"{key}\" key in \"runs\" section in {} action",
                quote(file),
                self.shown_dir,
                self.action
            ));
        }
    }

    fn docker(&mut self) {
        let image = self.runs.text("image");
        let hosted = ["docker://", "gcr.io/", "pkg.dev/", "ghcr.io/", "docker.io/"]
            .iter()
            .any(|registry| image.starts_with(registry));
        if image.is_empty() {
            self.missing("image", "Docker");
        } else if !hosted {
            self.check_file("image");
            if image.trim_end_matches('/').rsplit('/').next() != Some("Dockerfile") {
                self.add(format!(
                    "the local file {} referenced from \"image\" key must be named \"Dockerfile\" in {} action. the action is defined at {}",
                    quote(image),
                    self.action,
                    self.shown_dir
                ));
            }
        }
        for key in ["pre-entrypoint", "entrypoint", "post-entrypoint"] {
            self.check_file(key);
        }
        self.refuse(
            "Docker",
            &["main", "pre", "pre-if", "post", "post-if", "steps"],
        );
    }

    fn composite(&mut self) {
        if self.runs.steps.is_none() {
            self.missing("steps", "Composite");
        }
        self.refuse(
            "Composite",
            &[
                "main",
                "pre",
                "pre-if",
                "post",
                "post-if",
                "image",
                "pre-entrypoint",
                "entrypoint",
                "post-entrypoint",
                "args",
                "env",
            ],
        );
    }

    fn javascript(&mut self) {
        if self.runs.text("main").is_empty() {
            self.missing("main", "JavaScript");
        } else {
            self.check_file("main");
        }
        for (key, condition) in [("pre", "pre-if"), ("post", "post-if")] {
            self.check_file(key);
            if self.runs.text(key).is_empty() && !self.runs.text(condition).is_empty() {
                self.add(format!(
                    "\"{key}\" is required when \"{condition}\" is specified in \"runs\" section in {} action. the action is defined at {}",
                    self.action, self.shown_dir
                ));
            }
        }
        self.refuse(
            "JavaScript",
            &[
                "steps",
                "image",
                "pre-entrypoint",
                "entrypoint",
                "post-entrypoint",
                "args",
                "env",
            ],
        );
    }

    fn run(&mut self) {
        match self.runs.using.as_str() {
            "" => self.add(format!(
                "\"runs.using\" is missing in local action {} defined at {}",
                self.action, self.shown_dir
            )),
            "docker" => self.docker(),
            "composite" => self.composite(),
            "node20" | "node24" => self.javascript(),
            using => {
                self.add(format!(
                    "invalid runner name {} at runs.using in {} action defined at {}. valid runners are \"composite\", \"docker\", \"node20\", and \"node24\". see {METADATA_URL}#runs",
                    quote(using),
                    self.action,
                    self.shown_dir
                ));
                if using.starts_with("node") {
                    self.javascript();
                }
            }
        }
    }
}

fn check_metadata(action: &LocalAction, pos: Pos, inputs: &mut Vec<Input>, out: &mut Reports) {
    let name = quote(&action.name);
    let file = quote(&action.file.display().to_string());
    if action.name.is_empty() {
        out.add(pos, format!("name is required in action metadata {file}"));
    }
    if action.description.is_empty() {
        out.add(
            pos,
            format!("description is required in metadata of {name} action at {file}"),
        );
    }
    if !action.icon.is_empty() && !is_icon(&action.icon) {
        out.add(
            pos,
            format!(
                "incorrect icon name {} at branding.icon in metadata of {name} action at {file}. see the official document to know the exhaustive list of supported icons: {METADATA_URL}#brandingicon",
                quote(&action.icon)
            ),
        );
    }
    if !action.color.is_empty() && !is_color(&action.color) {
        out.add(
            pos,
            format!(
                "incorrect color {} at branding.icon in metadata of {name} action at {file}. see the official document to know the exhaustive list of supported colors: {METADATA_URL}#brandingcolor",
                quote(&action.color)
            ),
        );
    }
    for input in action.interface.inputs.values() {
        if input.deprecated && input.deprecation.is_empty() {
            out.add(
                pos,
                format!(
                    "input {} is deprecated but \"deprecationMessage\" is empty in metadata of {name} action at {file}",
                    quote(&input.name)
                ),
            );
        }
    }
    RunsCheck {
        runs: &action.runs,
        action: name,
        dir: &action.dir,
        shown_dir: quote(&action.dir.display().to_string()),
        pos,
        inputs,
        out,
    }
    .run();
}

impl<'a> Rule<'a> for Action {
    fn step(&mut self, cx: &mut Context<'a>, step: &'a Step, out: &mut Reports) {
        let Some(Exec::Action(exec)) = &step.exec else {
            return;
        };
        let Some(uses) = exec
            .uses
            .as_ref()
            .filter(|uses| !uses.contains_expression())
        else {
            return;
        };
        let (spec, pos) = (&*uses.value, uses.pos);
        if spec.starts_with("./") {
            let found: Result<Option<(Rc<LocalAction>, bool)>, String> = cx.actions.find(spec);
            match found {
                Err(message) => out.add(pos, message),
                Ok(None) => {}
                Ok(Some((action, cached))) => {
                    if !cached {
                        check_metadata(&action, pos, &mut cx.actions.inputs, out);
                    }
                    let described = format!("{} defined at {}", quote(&action.name), quote(spec));
                    check_inputs(&action.interface, exec, pos, &described, out);
                }
            }
        } else if spec.starts_with(DOCKER_SCHEME) {
            check_docker(spec, pos, out);
        } else {
            check_repository(spec, exec, pos, out);
        }
    }
}
