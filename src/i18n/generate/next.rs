use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::{CstInputValue, CstRootNode};
use oxc_allocator::Allocator;
use oxc_ast::ast::{Expression, ObjectProperty};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use serde_json::Value;

use super::super::config::Generate;
use super::super::discover::normalize;
use super::super::formats;
use crate::migrate::Files;

const SEGMENTS: &[&str] = &["locale", "lang", "language", "lng", "locales"];
const SCRIPTS: &[&str] = &["tsx", "ts", "jsx", "js"];

#[derive(Debug)]
pub(crate) struct App {
    pub(crate) package: PathBuf,
    pub(crate) folder: PathBuf,
    pub(crate) segment: Option<String>,
    pub(crate) has_root_params: bool,
    major: u64,
}

impl App {
    pub(crate) fn find(root: &Path, output: &str, options: &Generate) -> Result<Self> {
        let output = root.join(output);
        let package = output
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(root))
            .find(|folder| folder.join("package.json").is_file())
            .context("found no package.json above the `output` of [i18n.generate]")?
            .to_path_buf();
        let text = crate::engine::read_text(package.join("package.json"))
            .context("cannot read package.json")?;
        let json: Value = serde_json::from_str(&text).context("invalid package.json")?;
        let Some((major, minor)) = next_version(&json, &package) else {
            bail!(
                "`rasp i18n generate` writes code for Next.js, and package.json does not list `next`"
            );
        };
        let folder = [package.join("src/app"), package.join("app")]
            .into_iter()
            .find(|folder| folder.is_dir())
            .context(
                "found no `app` folder; the generated code is for the App Router of Next.js",
            )?;
        let named = |name: &str| {
            options
                .segment
                .as_ref()
                .map_or_else(|| SEGMENTS.contains(&name), |wanted| wanted == name)
        };
        let found = segment(&folder, &named, false);
        if let (Some(wanted), None) = (&options.segment, &found) {
            bail!("`segment` in [i18n.generate] is {wanted}, and the app has no folder [{wanted}]");
        }
        let has_root_params =
            found.as_ref().is_some_and(|(_, is_root)| *is_root) && (major, minor) >= (16, 3);
        Ok(Self {
            package,
            folder,
            segment: found.map(|(name, _)| name),
            has_root_params,
            major,
        })
    }

    pub(crate) fn entry(&self) -> Option<PathBuf> {
        let above = self.folder.parent().unwrap_or(&self.package);
        let places = [above, &self.package];
        let names = places.iter().flat_map(|place| {
            ["proxy", "middleware"].into_iter().flat_map(move |name| {
                ["ts", "js", "mts", "mjs"].map(|end| place.join(format!("{name}.{end}")))
            })
        });
        names.into_iter().find(|path| path.is_file())
    }

    pub(crate) fn new_entry(&self) -> PathBuf {
        let name = if self.major >= 16 {
            "proxy.ts"
        } else {
            "middleware.ts"
        };
        self.folder.parent().unwrap_or(&self.package).join(name)
    }

    fn is_static_export(&self) -> bool {
        ["ts", "mts", "js", "mjs", "cjs"].iter().any(|end| {
            let path = self.package.join(format!("next.config.{end}"));
            formats::own_text(&path).is_some_and(|text| exports_files(&path, &text))
        })
    }

    pub(crate) fn connect(
        &self,
        root: &Path,
        output: &str,
        files: &mut Files,
        notes: &mut Vec<String>,
    ) -> Result<()> {
        let path = self.package.join("package.json");
        let text = files.read(&path)?.context("cannot read package.json")?;
        let below = root.join(output);
        let below = normalize(below.strip_prefix(&self.package).unwrap_or(&below));
        let changed = with_imports(&text, &below)?;
        if changed != text {
            files.write(path, changed);
        }
        if self.segment.is_none() || self.is_static_export() {
            return Ok(());
        }
        match self.entry() {
            None => files.write(self.new_entry(), super::PROXY.to_owned()),
            Some(entry) => {
                let text = files.read(&entry)?.unwrap_or_default();
                if !text.contains("#i18n/proxy") {
                    notes.push(format!(
                        "{} does not choose the language: return `proxy(request)` of `#i18n/proxy` from it",
                        files.shown(&entry)
                    ));
                }
            }
        }
        Ok(())
    }
}

struct Output(bool);

impl<'a> Visit<'a> for Output {
    fn visit_object_property(&mut self, property: &ObjectProperty<'a>) {
        self.0 |= property.key.is_specific_static_name("output")
            && matches!(
                property.value.get_inner_expression(),
                Expression::StringLiteral(text) if text.value == "export"
            );
        walk::walk_object_property(self, property);
    }
}

fn exports_files(path: &Path, text: &str) -> bool {
    let Some(kind) = crate::i18n::ast::source_type(path) else {
        return false;
    };
    if crate::i18n::ast::why_too_deep(text, kind).is_some() {
        return false;
    }
    crate::deadcode::with_room(text, || {
        let allocator = Allocator::default();
        let mut output = Output(false);
        output.visit_program(&Parser::new(&allocator, text, kind).parse().program);
        output.0
    })
}

fn next_version(package: &Value, folder: &Path) -> Option<(u64, u64)> {
    let range = ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .find_map(|list| package.get(list)?.get("next")?.as_str())?;
    let installed = || {
        let path = folder.join("node_modules/next/package.json");
        let json: Value = serde_json::from_str(&crate::engine::read_text(&path).ok()?).ok()?;
        numbers(json.get("version")?.as_str()?)
    };
    Some(numbers(range).or_else(installed).unwrap_or((16, 3)))
}

fn numbers(version: &str) -> Option<(u64, u64)> {
    let start = version.trim_start_matches(|c: char| !c.is_ascii_digit());
    let mut parts = start.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts
        .next()
        .and_then(|minor| minor.parse().ok())
        .unwrap_or(0);
    Some((major, minor))
}

fn has_layout(folder: &Path) -> bool {
    SCRIPTS
        .iter()
        .any(|end| folder.join(format!("layout.{end}")).is_file())
}

fn segment(
    folder: &Path,
    named: &dyn Fn(&str) -> bool,
    is_below_layout: bool,
) -> Option<(String, bool)> {
    let is_below_layout = is_below_layout || has_layout(folder);
    let mut inside: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_dir())
        .collect();
    inside.sort();
    let name_of = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    };
    for path in &inside {
        let name = name_of(path)?;
        let dynamic = name
            .strip_prefix('[')
            .and_then(|name| name.strip_suffix(']'));
        if let Some(name) = dynamic.filter(|name| named(name)) {
            return Some((name.to_owned(), !is_below_layout));
        }
    }
    inside.iter().find_map(|path| {
        let is_group = name_of(path)?.starts_with('(');
        is_group
            .then(|| segment(path, named, is_below_layout))
            .flatten()
    })
}

fn with_imports(text: &str, output: &str) -> Result<String> {
    let package =
        CstRootNode::parse(text, &ParseOptions::default()).context("invalid package.json")?;
    let imports = package.object_value_or_set().object_value_or_set("imports");
    let file = |name: &str| format!("./{output}/{name}");
    let text = |name: &str| CstInputValue::String(file(name));
    let sides = CstInputValue::Object(vec![
        ("react-server".to_owned(), text("server.tsx")),
        ("default".to_owned(), text("client.tsx")),
    ]);
    for (name, value) in [
        ("#i18n", sides),
        ("#i18n/server", text("server.tsx")),
        ("#i18n/format", text("format.ts")),
        ("#i18n/routing", text("routing.ts")),
        ("#i18n/proxy", text("proxy.ts")),
        ("#i18n/messages/*", text("messages/*.ts")),
    ] {
        match imports.get(name) {
            None => drop(imports.append(name, value)),
            Some(found) => {
                let is_same = found
                    .value()
                    .is_some_and(|found| found.to_serde_value() == as_json(&value));
                if !is_same {
                    found.set_value(value);
                }
            }
        }
    }
    Ok(package.to_string())
}

fn as_json(value: &CstInputValue) -> Option<Value> {
    Some(match value {
        CstInputValue::String(text) => Value::String(text.clone()),
        CstInputValue::Object(items) => {
            let items = items.iter();
            Value::Object(
                items
                    .map(|(key, value)| Some((key.clone(), as_json(value)?)))
                    .collect::<Option<_>>()?,
            )
        }
        _ => return None,
    })
}
