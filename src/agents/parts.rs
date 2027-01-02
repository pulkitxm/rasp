use anyhow::{Context as _, Result, bail};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstArray, CstInputValue, CstNode, CstObject, CstRootNode};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::setup::Target;

pub(super) const SKILL: &str = include_str!("../../plugin/skills/rasp/SKILL.md");
const SKILLS: [(&str, &str); 6] = [
    ("rasp/SKILL.md", SKILL),
    (
        "rasp-config/SKILL.md",
        include_str!("../../plugin/skills/rasp-config/SKILL.md"),
    ),
    (
        "rasp-config/references/settings.md",
        include_str!("../../plugin/skills/rasp-config/references/settings.md"),
    ),
    (
        "rasp-migrate/SKILL.md",
        include_str!("../../plugin/skills/rasp-migrate/SKILL.md"),
    ),
    (
        "rasp-migrate/references/tools.md",
        include_str!("../../plugin/skills/rasp-migrate/references/tools.md"),
    ),
    (
        "rasp-setup/SKILL.md",
        include_str!("../../plugin/skills/rasp-setup/SKILL.md"),
    ),
];

const RELEASED: &[&str] = &[
    "1989f98e24c45a7f487796ccfee81d00fe806449824951b828fc070911277029",
    "2630dea0d8c8ec5d43560b5b0c25774cf937f41913345734cf606b0eca95dbb4",
    "29583953020bedb9fb1ba3e62adda870108e765eabb81b826b13bdb49ac1945b",
    "36570d159596a6ecbeafa2e83be7b209c84de784bafb8f122ed444e185b93fdc",
    "448ee87fc0b8aee74abaa6e7504d561a929238833550d4f0e495f1955b79bd4f",
    "4bcfc0de73d96856947deb6f09b862d85b4a31dd7056ef540d3d7f06d97336a5",
    "8269e029c05364bff0ddc6a748766e023722a204724bc1cda328873aed13e4ce",
    "a0d9c1b1c992b7cdcbe2705e61c2e8b18e04861e3bbc433c3caf7e5419f46b8a",
    "b0a0c9ee1242787e820c7d938e9c1947915c06cd93513c7f877bb42da438bedc",
    "d48efd305ae1516c5273682fbeb01595669f708b1a7cc59222cf41ccd3f5afcb",
    "e89a2ab125ea11e60065707ca9906dd259499e6e8c0723d33bda74e76cee1d06",
    "e9bfbcd0df68d5b4403083a2a2c9340a860fe16e2d583c536812a8aa3b379d1e",
    "fa13808ce5b6be59c7db205825277c3501838dba85e9a8a05862e3bb92f9de29",
];

pub(super) fn is_of_an_older_release(text: &str) -> bool {
    let text = text.replace("\r\n", "\n");
    let digest = crate::output::hex(&Sha256::digest(text.as_bytes()));
    RELEASED.contains(&digest.as_str())
}

pub(super) const SHARED: &str = "AGENTS.md";

pub(super) enum Part {
    Json(Settings),
    CodexServer(&'static str),
    Owned {
        file: String,
        content: String,
        executable: bool,
    },
    Section(String),
}

impl Part {
    pub(super) fn file(&self) -> &str {
        match self {
            Self::Json(settings) => settings.file,
            Self::CodexServer(file) => file,
            Self::Owned { file, .. } | Self::Section(file) => file,
        }
    }
}

pub(super) struct Settings {
    pub(super) file: &'static str,
    pub(super) alternatives: &'static [&'static str],
    versioned: bool,
    hooks: Vec<Hook>,
    server: Option<(&'static str, Value)>,
}

struct Hook {
    event: &'static str,
    command: String,
    entry: Value,
}

pub(super) enum Edited {
    Unchanged,
    Text(String),
    Empty(&'static str),
}

impl Settings {
    const fn hooks(file: &'static str, versioned: bool, hooks: Vec<Hook>) -> Self {
        Self {
            file,
            alternatives: &[],
            versioned,
            hooks,
            server: None,
        }
    }

    const fn server(file: &'static str, key: &'static str, server: Value) -> Self {
        Self {
            file,
            alternatives: &[],
            versioned: false,
            hooks: Vec::new(),
            server: Some((key, server)),
        }
    }

    fn refuse_repeats(&self, object: &CstObject) -> Result<()> {
        let events: Vec<_> = self.hooks.iter().map(|hook| hook.event).collect();
        let hooks = (!events.is_empty()).then_some(("hooks", events));
        let server = self.server.as_ref().map(|(key, _)| (*key, vec!["rasp"]));
        for (key, names) in hooks.into_iter().chain(server) {
            let inner = object.object_value(key);
            let repeated =
                std::iter::once(key)
                    .filter(|name| is_repeated(object, name))
                    .chain(names.into_iter().filter(|name| {
                        inner.as_ref().is_some_and(|inner| is_repeated(inner, name))
                    }))
                    .next();
            if let Some(name) = repeated {
                bail!(
                    "{} sets `{name}` more than once; keep one of them and rerun",
                    self.file
                );
            }
        }
        Ok(())
    }

    pub(super) fn add(&self, text: &str, changes: &mut Vec<String>) -> Result<Edited> {
        let file = self.file;
        let before = changes.len();
        let root = parse(file, text)?;
        let object = root
            .object_value_or_create()
            .with_context(|| format!("{file} must contain a JSON object"))?;
        self.refuse_repeats(&object)?;
        if self.versioned && object.get("version").is_none() {
            drop(object.append("version", CstInputValue::Number("1".to_owned())));
        }
        if !self.hooks.is_empty() {
            let events = object
                .object_value_or_create("hooks")
                .with_context(|| format!("`hooks` in {file} must be an object"))?;
            for hook in &self.hooks {
                let entries = events.array_value_or_create(hook.event).with_context(|| {
                    format!("`hooks.{}` in {file} must be an array", hook.event)
                })?;
                if entries.elements().iter().any(|entry| hook.runs_in(entry)) {
                    continue;
                }
                drop(entries.append(input(&hook.entry)));
                changes.push(format!(
                    "{file}: added {} hook `{}`",
                    hook.event, hook.command
                ));
            }
        }
        if let Some((key, server)) = &self.server {
            let servers = object
                .object_value_or_create(key)
                .with_context(|| format!("`{key}` in {file} must be an object"))?;
            if servers.get("rasp").is_none() {
                drop(servers.append("rasp", input(server)));
                changes.push(format!("{file}: added {key}.rasp"));
            }
        }
        Ok(if changes.len() == before {
            Edited::Unchanged
        } else {
            Edited::Text(root.to_string())
        })
    }

    pub(super) fn remove(&self, text: &str, changes: &mut Vec<String>) -> Result<Edited> {
        let file = self.file;
        let before = changes.len();
        let root = parse(file, text)?;
        let Some(object) = root.object_value() else {
            return Ok(Edited::Unchanged);
        };
        self.refuse_repeats(&object)?;
        if let Some(events) = object.object_value("hooks") {
            for hook in &self.hooks {
                let Some(entries) = events.array_value(hook.event) else {
                    continue;
                };
                if !hook.remove_from(&entries) {
                    continue;
                }
                changes.push(format!(
                    "{file}: removed {} hook `{}`",
                    hook.event, hook.command
                ));
                if is_bare(&entries.children()) {
                    remove_property(&events, hook.event);
                }
            }
            if changes.len() > before && is_bare(&events.children()) {
                remove_property(&object, "hooks");
            }
        }
        if let Some((key, server)) = &self.server
            && let Some(servers) = object.object_value(key)
            && servers
                .get("rasp")
                .and_then(|property| property.value())
                .and_then(|value| value.to_serde_value())
                .is_some_and(|value| value == *server)
        {
            remove_property(&servers, "rasp");
            changes.push(format!("{file}: removed {key}.rasp"));
            if is_bare(&servers.children()) {
                remove_property(&object, key);
            }
        }
        if changes.len() == before {
            return Ok(Edited::Unchanged);
        }
        let left = root.to_serde_value().unwrap_or(Value::Null);
        let only_ours = left == json!({}) || self.versioned && left == json!({ "version": 1 });
        let has_comments = root.children().iter().any(CstNode::is_comment)
            || object.children().iter().any(CstNode::is_comment);
        Ok(if only_ours && !has_comments {
            Edited::Empty("{}\n")
        } else {
            Edited::Text(root.to_string())
        })
    }
}

impl Hook {
    fn grouped(event: &'static str, matcher: Option<&str>, command: &str) -> Self {
        let hooks = json!([{ "type": "command", "command": command }]);
        Self {
            event,
            command: command.to_owned(),
            entry: matcher.map_or_else(
                || json!({ "hooks": hooks }),
                |matcher| json!({ "matcher": matcher, "hooks": hooks }),
            ),
        }
    }

    fn flat(event: &'static str, command: &str, entry: Value) -> Self {
        Self {
            event,
            command: command.to_owned(),
            entry,
        }
    }

    fn is_command(&self, entry: &Value) -> bool {
        ["command", "bash"]
            .iter()
            .any(|key| entry.get(key).and_then(Value::as_str) == Some(&self.command))
    }

    fn runs_in(&self, entry: &CstNode) -> bool {
        entry.to_serde_value().is_some_and(|entry| {
            self.is_command(&entry)
                || entry
                    .get("hooks")
                    .and_then(Value::as_array)
                    .is_some_and(|hooks| hooks.iter().any(|hook| self.is_command(hook)))
        })
    }

    fn remove_from(&self, entries: &CstArray) -> bool {
        let mut removed = false;
        for entry in entries.elements() {
            if !self.runs_in(&entry) {
                continue;
            }
            removed = true;
            let group = entry
                .as_object()
                .and_then(|entry| entry.array_value("hooks"));
            if let Some(group) = group {
                for hook in group.elements() {
                    if hook
                        .to_serde_value()
                        .is_some_and(|hook| self.is_command(&hook))
                    {
                        hook.remove();
                    }
                }
                if !is_bare(&group.children()) {
                    continue;
                }
            }
            entry.remove();
        }
        removed
    }
}

pub(super) fn of(target: Target) -> Vec<Part> {
    let section = instructions(target).map(|file| Part::Section(file.to_owned()));
    settings(target)
        .into_iter()
        .chain(skills(target))
        .chain(section)
        .collect()
}

const fn instructions(target: Target) -> Option<&'static str> {
    match target {
        Target::Claude => Some("CLAUDE.md"),
        Target::Codex | Target::Cursor | Target::Windsurf | Target::Zed | Target::Opencode => {
            Some(SHARED)
        }
        Target::Gemini => Some("GEMINI.md"),
        Target::Qwen => Some("QWEN.md"),
        Target::Copilot => Some(".github/copilot-instructions.md"),
        Target::Cline => Some(".clinerules/rasp.md"),
        Target::All => None,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "one table lists what every agent gets"
)]
fn settings(target: Target) -> Vec<Part> {
    let grouped = |events: &[(&'static str, Option<&str>, &str)], agent: &str| {
        events
            .iter()
            .map(|(event, matcher, step)| {
                Hook::grouped(event, *matcher, &format!("rasp hook {agent} {step}"))
            })
            .collect::<Vec<_>>()
    };
    let server = || json!({ "command": "rasp", "args": ["mcp"] });
    match target {
        Target::Claude => vec![
            Part::Json(Settings::hooks(
                ".claude/settings.json",
                false,
                grouped(
                    &[
                        ("PostToolUse", Some("Edit|Write|MultiEdit"), "post-tool"),
                        ("Stop", None, "stop"),
                        ("SessionStart", None, "session-start"),
                    ],
                    "claude",
                ),
            )),
            Part::Json(Settings::server(".mcp.json", "mcpServers", server())),
        ],
        Target::Codex => vec![
            Part::Json(Settings::hooks(
                ".codex/hooks.json",
                false,
                grouped(
                    &[
                        ("PostToolUse", Some("apply_patch|Edit|Write"), "post-tool"),
                        ("Stop", None, "stop"),
                        ("SessionStart", None, "session-start"),
                    ],
                    "codex",
                ),
            )),
            Part::CodexServer(".codex/config.toml"),
        ],
        Target::Cursor => vec![
            Part::Json(Settings::hooks(
                ".cursor/hooks.json",
                true,
                vec![
                    Hook::flat(
                        "afterFileEdit",
                        "rasp hook cursor post-tool",
                        json!({ "command": "rasp hook cursor post-tool" }),
                    ),
                    Hook::flat(
                        "stop",
                        "rasp hook cursor stop",
                        json!({ "command": "rasp hook cursor stop", "loop_limit": 3 }),
                    ),
                    Hook::flat(
                        "sessionStart",
                        "rasp hook cursor session-start",
                        json!({ "command": "rasp hook cursor session-start" }),
                    ),
                ],
            )),
            Part::Json(Settings::server(".cursor/mcp.json", "mcpServers", server())),
        ],
        Target::Gemini => vec![Part::Json(Settings {
            server: Some(("mcpServers", server())),
            ..Settings::hooks(
                ".gemini/settings.json",
                false,
                grouped(
                    &[
                        ("AfterTool", Some("write_file|replace"), "post-tool"),
                        ("AfterAgent", None, "stop"),
                        ("SessionStart", None, "session-start"),
                    ],
                    "gemini",
                ),
            )
        })],
        Target::Qwen => vec![Part::Json(Settings {
            server: Some(("mcpServers", server())),
            ..Settings::hooks(
                ".qwen/settings.json",
                false,
                grouped(
                    &[
                        ("PostToolUse", Some("write_file|edit"), "post-tool"),
                        ("Stop", None, "stop"),
                        ("SessionStart", None, "session-start"),
                    ],
                    "qwen",
                ),
            )
        })],
        Target::Opencode => vec![Part::Json(Settings {
            alternatives: &[
                "opencode.jsonc",
                ".opencode/opencode.json",
                ".opencode/opencode.jsonc",
            ],
            ..Settings::server(
                "opencode.json",
                "mcp",
                json!({ "type": "local", "command": ["rasp", "mcp"] }),
            )
        })],
        Target::Windsurf => vec![Part::Json(Settings::hooks(
            ".windsurf/hooks.json",
            false,
            vec![Hook::flat(
                "post_write_code",
                "rasp hook windsurf post-tool",
                json!({ "command": "rasp hook windsurf post-tool", "show_output": true }),
            )],
        ))],
        Target::Cline => [
            ("PostToolUse", "post-tool"),
            ("TaskComplete", "stop"),
            ("TaskStart", "session-start"),
        ]
        .into_iter()
        .flat_map(|(name, event)| {
            [
                Part::Owned {
                    file: format!(".clinerules/hooks/{name}"),
                    content: format!("#!/bin/sh\nexec rasp hook cline {event}\n"),
                    executable: true,
                },
                Part::Owned {
                    file: format!(".clinerules/hooks/{name}.ps1"),
                    content: format!("rasp hook cline {event}\nexit $LASTEXITCODE\n"),
                    executable: false,
                },
            ]
        })
        .collect(),
        Target::Zed => vec![Part::Json(Settings::server(
            ".zed/settings.json",
            "context_servers",
            server(),
        ))],
        Target::Copilot => vec![
            Part::Json(Settings::hooks(
                ".github/hooks/rasp.json",
                true,
                [
                    ("postToolUse", "post-tool"),
                    ("agentStop", "stop"),
                    ("sessionStart", "session-start"),
                ]
                .into_iter()
                .map(|(event, step)| {
                    let command = format!("rasp hook copilot {step}");
                    let entry = json!({
                        "type": "command",
                        "bash": command,
                        "powershell": command,
                        "timeoutSec": 60
                    });
                    Hook::flat(event, &command, entry)
                })
                .collect(),
            )),
            Part::Json(Settings::server(".mcp.json", "mcpServers", server())),
        ],
        Target::All => Vec::new(),
    }
}

fn skills(target: Target) -> impl Iterator<Item = Part> {
    let folder = match target {
        Target::Claude => Some(".claude"),
        Target::Codex | Target::Copilot | Target::Cursor | Target::Gemini | Target::Zed => {
            Some(".agents")
        }
        Target::Cline => Some(".cline"),
        Target::Opencode => Some(".opencode"),
        Target::Qwen => Some(".qwen"),
        Target::Windsurf | Target::All => None,
    };
    folder.into_iter().flat_map(|folder| {
        SKILLS.map(|(file, content)| Part::Owned {
            file: format!("{folder}/skills/{file}"),
            content: content.to_owned(),
            executable: false,
        })
    })
}

pub(super) fn add_codex_server(
    file: &str,
    text: &str,
    changes: &mut Vec<String>,
) -> Result<Edited> {
    let mut document = parse_toml(file, text)?;
    let servers = document
        .entry("mcp_servers")
        .or_insert_with(|| {
            let mut table = toml_edit::Table::new();
            table.set_implicit(true);
            toml_edit::Item::Table(table)
        })
        .as_table_mut()
        .with_context(|| format!("`mcp_servers` in {file} must be a table"))?;
    if servers.contains_key("rasp") {
        return Ok(Edited::Unchanged);
    }
    let mut server = toml_edit::Table::new();
    drop(server.insert("command", toml_edit::value("rasp")));
    drop(server.insert(
        "args",
        toml_edit::value(toml_edit::Array::from_iter(["mcp"])),
    ));
    drop(servers.insert("rasp", toml_edit::Item::Table(server)));
    changes.push(format!("{file}: added mcp_servers.rasp"));
    Ok(Edited::Text(written(&document, text)))
}

pub(super) fn remove_codex_server(
    file: &str,
    text: &str,
    changes: &mut Vec<String>,
) -> Result<Edited> {
    let mut document = parse_toml(file, text)?;
    let Some(servers) = document
        .get_mut("mcp_servers")
        .and_then(toml_edit::Item::as_table_mut)
    else {
        return Ok(Edited::Unchanged);
    };
    let ours = servers
        .get("rasp")
        .and_then(|server| server.get("command"))
        .and_then(toml_edit::Item::as_str)
        == Some("rasp");
    if !ours {
        return Ok(Edited::Unchanged);
    }
    drop(servers.remove("rasp"));
    if servers.is_empty() && servers.is_implicit() {
        drop(document.remove("mcp_servers"));
    }
    changes.push(format!("{file}: removed mcp_servers.rasp"));
    let text = written(&document, text);
    Ok(if text.trim().is_empty() {
        Edited::Empty("")
    } else {
        Edited::Text(text)
    })
}

fn written(document: &toml_edit::DocumentMut, before: &str) -> String {
    let text = document.to_string();
    let lines = before.matches('\n').count();
    if lines == 0 || before.matches("\r\n").count() < lines {
        return text;
    }
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn parse_toml(file: &str, text: &str) -> Result<toml_edit::DocumentMut> {
    text.parse()
        .with_context(|| format!("{file} is not valid TOML; fix it and rerun"))
}

fn parse(file: &str, text: &str) -> Result<CstRootNode> {
    let options = ParseOptions {
        allow_missing_commas: false,
        ..ParseOptions::default()
    };
    CstRootNode::parse(text, &options)
        .with_context(|| format!("{file} is not valid JSON; fix it and rerun"))
}

fn is_repeated(object: &CstObject, name: &str) -> bool {
    let names = object.properties().into_iter().filter_map(|property| {
        property
            .name()
            .and_then(|property| property.decoded_value().ok())
    });
    names.filter(|property| property == name).count() > 1
}

fn remove_property(object: &CstObject, name: &str) {
    if let Some(property) = object.get(name) {
        property.remove();
    }
}

fn is_bare(children: &[CstNode]) -> bool {
    children
        .iter()
        .all(|child| child.is_whitespace() || child.is_newline() || child.is_token())
}

fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(flag) => CstInputValue::Bool(*flag),
        Value::Number(number) => CstInputValue::Number(number.to_string()),
        Value::String(text) => CstInputValue::String(text.clone()),
        Value::Array(items) => CstInputValue::Array(items.iter().map(input).collect()),
        Value::Object(map) => CstInputValue::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), input(value)))
                .collect(),
        ),
    }
}
