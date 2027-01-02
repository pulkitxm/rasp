mod callers;
mod clients;
mod code;
mod imports;
mod outside;
mod refusal;
mod request;
mod settings;
mod shared;
mod styles;
mod texts;
mod types;
mod value;
mod walk;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use jsonc_parser::ParseOptions;
use jsonc_parser::cst::CstRootNode;
use oxc_resolver::Resolver;
use serde_json::{Map, Value};

use self::callers::Made;
use self::code::{Maker, Moved, Project};
use self::outside::Catalogs;
use self::request::Request;
use self::value::Place;
use super::config::{FormatKind, Formats};
use super::{MigrateArgs, discover, formats, generate};
use crate::migrate::Files;
use crate::style::{Style, plural, visible};

const LISTS: [&str; 3] = ["dependencies", "devDependencies", "peerDependencies"];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Lost {
    path: PathBuf,
    line: usize,
    is_open: bool,
    what: String,
}

impl Lost {
    fn new(path: &Path, line: usize, is_open: bool, what: impl Into<String>) -> Self {
        Self {
            path: path.to_path_buf(),
            line,
            is_open,
            what: what.into(),
        }
    }

    fn open(path: &Path, line: usize, what: impl Into<String>) -> Self {
        Self::new(path, line, true, what)
    }

    fn told(path: &Path, line: usize, what: impl Into<String>) -> Self {
        Self::new(path, line, false, what)
    }
}

#[derive(Debug)]
struct Source {
    path: PathBuf,
    rel: String,
    text: String,
}

#[derive(Debug, Default)]
struct Found {
    settings: Map<String, Value>,
    request: Option<Request>,
    is_typed: bool,
    keeps_package: bool,
    made: Made,
    base: Option<String>,
    lost: BTreeSet<Lost>,
    changed: usize,
}

pub(crate) fn run(args: &MigrateArgs) -> Result<ExitCode> {
    let root = std::env::current_dir()?.canonicalize()?;
    let mut files = Files::new(&root);
    let package = files.path("package.json");
    let text = files
        .read(&package)?
        .context("found no package.json here; run this in the folder of the Next.js app")?;
    let sources = sources(&root);
    let is_used = sources
        .iter()
        .any(|source| code::names_package(&source.text));
    if !is_used && !lists_next_intl(&text)? {
        crate::footer::say("Found no next-intl in package.json");
        return Ok(ExitCode::SUCCESS);
    }
    let app = app(&root, &text, &sources)?;
    let resolver = crate::deadcode::js::resolver(false);
    let is_version_3 = is_version_3(&text);
    let project = project(&root, &sources, &resolver, is_version_3)?;
    let mut found = Found::default();
    found.move_all(&mut files, &sources, &resolver, &root, &project)?;
    let config = settings::write(&root, &mut files, &mut found, &resolver)?;
    if config.i18n.generate.strict {
        found.check_formats(&sources, &resolver, &config.i18n.generate.formats);
    }
    if is_version_3 && app.segment.is_some() {
        let what = "next-intl 3 set the language cookie on each visit and kept it for a year: as in next-intl 4, it is now set only when the language is not the one of the browser, and ends with the session unless `cookie` has a `max-age`; a redirect no longer names the other languages in a `link` header";
        found.lose(Lost::told(&package, line_of(&text, "\"next-intl\""), what));
    }
    let is_free = !found.keeps_package;
    if is_free {
        files.write(package, without_next_intl(&text)?);
    }
    let shown: BTreeSet<PathBuf> = files.changed_paths().map(Path::to_path_buf).collect();
    let entry = app.new_entry();
    let has_entry = app.entry().is_some();
    let generated = generate::generate(&root, &config, &mut files);
    if !has_entry && files.changed_paths().any(|path| path == entry) {
        let what = "this file is new: it chooses the language and sends visitors to the address of their language, which nothing did before";
        found.lose(Lost::told(&entry, 1, what));
    }
    let notes = match &generated {
        Ok(generated) => {
            found.check_borrowed(&root, &config.i18n.paths, generated);
            generated.notes.clone()
        }
        Err(error) => {
            let names = crate::config::FILE_NAMES.iter();
            let path = names
                .map(|name| root.join(name))
                .find(|path| path.is_file());
            let path = path.unwrap_or_else(|| root.join(crate::config::FILE_NAMES[0]));
            let what = format!("`rasp i18n generate` cannot run yet: {error:#}");
            found.lose(Lost::open(&path, 1, what));
            Vec::new()
        }
    };
    let open = found.lost.iter().filter(|lost| lost.is_open).count();
    let is_refused = args.write && (generated.is_err() || (open > 0 && !args.force));
    let mut out = rasp_write::stdout().lock();
    if is_refused {
        found.print(&mut out, &files, &notes)?;
        crate::footer::say(if generated.is_err() {
            "Wrote nothing, because the app could not be built without the generated files"
                .to_owned()
        } else {
            let count = if open == 1 {
                "1 thing has".to_owned()
            } else {
                format!("{open} things have")
            };
            format!(
                "Wrote nothing, because {count} to be moved by hand; add --force to move the rest"
            )
        });
        return Ok(ExitCode::FAILURE);
    }
    if args.write {
        crate::keep::refuse_now(shown.iter())?;
        files.save()?;
        for name in shown.iter().map(|path| files.shown(path)) {
            writeln!(out, "{}", visible(&name))?;
        }
    } else {
        files.print_diff(&shown, &mut out)?;
    }
    found.print(&mut out, &files, &notes)?;
    if let Ok(generated) = &generated {
        let verb = if args.write { "wrote" } else { "would write" };
        writeln!(
            out,
            "{verb} the typed texts to {}",
            visible(&generated.folder)
        )?;
    }
    if is_free {
        let command = shared::install_command(&root);
        writeln!(
            out,
            "next-intl leaves package.json: run `{command}` afterwards"
        )?;
    } else {
        writeln!(
            out,
            "kept next-intl in package.json, because code still imports it"
        )?;
    }
    let count = plural(found.changed, "file");
    let left = plural(found.lost.len() + notes.len(), "thing");
    crate::footer::say(match (args.write, open) {
        (true, _) => format!("Moved {count}, {left} to look at"),
        (false, 0) => format!("Would move {count}, {left} to look at; add --write to do it"),
        (false, _) if generated.is_err() => format!(
            "Would move {count}, {left} to look at; --write works once `rasp i18n generate` can run"
        ),
        (false, open) => format!(
            "Would move {count}, {left} to look at, {open} of them by hand first; --write --force moves the rest"
        ),
    });
    Ok(ExitCode::SUCCESS)
}

fn project(
    root: &Path,
    sources: &[Source],
    resolver: &Resolver,
    is_version_3: bool,
) -> Result<Project> {
    let mut project = Project {
        is_version_3,
        names_locale: types::names_locale(sources),
        ..Project::default()
    };
    if sources
        .iter()
        .any(|source| source.text.contains("createTranslator"))
    {
        let mut files = Files::new(root);
        let mut found = Found::default();
        found.move_all(&mut files, sources, resolver, root, &project)?;
        let config = settings::write(root, &mut files, &mut found, resolver)?;
        project.catalogs = Catalogs::new(root, &config.i18n);
    }
    Ok(project)
}

fn sources(root: &Path) -> Vec<Source> {
    let everything = discover::source_files(root);
    let read = everything.into_iter().filter_map(|(path, rel)| {
        let text = code_of(&path)?;
        Some(Source { path, rel, text })
    });
    read.collect()
}

fn app(root: &Path, package: &str, sources: &[Source]) -> Result<generate::next::App> {
    let options = generate_options(root)?;
    let folder = generate::folder_of(root, &options);
    let error = match generate::next::App::find(root, &folder, &options) {
        Ok(app) => return Ok(app),
        Err(error) => error,
    };
    let json: Value = serde_json::from_str(package).context("invalid package.json")?;
    let has_next = LISTS.iter().any(|list| {
        json.get(list)
            .is_some_and(|list| list.get("next").is_some())
    });
    if has_next {
        bail!("next-intl stays, and nothing was changed: {error:#}");
    }
    let users = sources
        .iter()
        .filter(|source| code::names_package(&source.text))
        .filter_map(|source| {
            let mut folders = source.path.ancestors().skip(1);
            let folder = folders.find(|folder| folder.join("package.json").is_file())?;
            let below = folder.strip_prefix(root).ok()?;
            Some(discover::normalize(below)).filter(|below| !below.is_empty())
        });
    let users: BTreeSet<String> = users.collect();
    if users.is_empty() {
        bail!("next-intl stays, and nothing was changed: {error:#}");
    }
    let users: Vec<String> = users.into_iter().collect();
    bail!(
        "this folder is no Next.js app; next-intl is used in {}: run `rasp i18n migrate` in the folder of the app",
        users.join(", ")
    )
}

fn generate_options(root: &Path) -> Result<super::config::Generate> {
    for name in crate::config::FILE_NAMES {
        let path = root.join(name);
        if path.is_file() {
            let text = crate::engine::read_text(&path)?;
            return Ok(crate::config::Config::parse(&text, &path)?.i18n.generate);
        }
    }
    Ok(super::config::Generate::default())
}

fn code_of(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?;
    let is_code = matches!(
        extension,
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" | "cts" | "mdx"
    );
    is_code.then(|| formats::read_text(path).ok()).flatten()
}

fn line_of(text: &str, what: &str) -> usize {
    text.find(what)
        .map_or(1, |start| formats::line_at(text, start))
}

fn is_version_3(package: &str) -> bool {
    let json: Option<Value> = serde_json::from_str(package).ok();
    let range = LISTS
        .iter()
        .find_map(|list| json.as_ref()?.get(list)?.get("next-intl")?.as_str());
    range.is_some_and(|range| {
        let range = range.trim_start_matches(|each: char| !each.is_ascii_digit());
        range == "3" || range.starts_with("3.")
    })
}

fn lists_next_intl(package: &str) -> Result<bool> {
    let json: Value = serde_json::from_str(package).context("invalid package.json")?;
    let mut lists = LISTS.iter().filter_map(|list| json.get(list));
    Ok(lists.any(|list| list.get("next-intl").is_some()))
}

fn without_next_intl(text: &str) -> Result<String> {
    let package =
        CstRootNode::parse(text, &ParseOptions::default()).context("invalid package.json")?;
    let object = package.object_value_or_set();
    for list in LISTS {
        if let Some(property) = object
            .object_value(list)
            .and_then(|list| list.get("next-intl"))
        {
            property.remove();
        }
    }
    Ok(package.to_string())
}

fn loads_in_mdx(text: &str) -> bool {
    text.lines().any(|line| {
        (line.starts_with("import ") || line.starts_with("export ")) && code::names_package(line)
    })
}

fn is_page(rel: &str) -> bool {
    rel.starts_with("pages/") || rel.starts_with("src/pages/")
}

impl Found {
    fn move_all(
        &mut self,
        files: &mut Files,
        sources: &[Source],
        resolver: &Resolver,
        root: &Path,
        project: &Project,
    ) -> Result<()> {
        let clients = clients::all(sources, resolver);
        for source in sources {
            let is_text = source.path.extension().is_some_and(|end| end == "mdx");
            if !code::concerns(&source.text) || is_text && !loads_in_mdx(&source.text) {
                continue;
            }
            let line = line_of(&source.text, "next-intl");
            if is_page(&source.rel) {
                let what = "the Pages Router is not supported, so this page keeps next-intl";
                self.lose(Lost::open(&source.path, line, what));
                self.keeps_package = true;
                continue;
            }
            let is_client = clients.contains(&source.path);
            if let Some(moved) =
                code::moved(&source.path, &source.text, resolver, is_client, project)
            {
                self.take(files, &source.path, moved)?;
            } else {
                let what = "this file cannot be parsed, so next-intl stays in it";
                self.lose(Lost::open(&source.path, line, what));
                self.keeps_package = true;
            }
        }
        self.check_callers(sources, resolver);
        for package in shared::packages(root) {
            let name = discover::normalize(
                package
                    .folder
                    .strip_prefix(shared::top_of(root))
                    .unwrap_or(&package.folder),
            );
            let count = plural(package.uses.len(), "file");
            if let Some(first) = package.uses.first() {
                let what = format!(
                    "{name} is used by this app and imports next-intl in {count}: `#i18n` works only inside of the app, so pass the texts in or move these files to the app"
                );
                self.lose(Lost::open(first, 1, what));
            }
        }
        Ok(())
    }

    fn check_callers(&mut self, sources: &[Source], resolver: &Resolver) {
        let made = &self.made;
        let is_untouched = made.navigation.is_empty()
            && made.routing.is_empty()
            && made.providers.is_empty()
            && made.gone.is_empty();
        if is_untouched {
            return;
        }
        for source in sources {
            if self.made.gone.contains(&source.path) {
                continue;
            }
            let place = Place {
                path: &source.path,
                text: &source.text,
                resolver,
                steps: 0,
            };
            let lost = value::with_code(&source.path, &source.text, |semantic, program| {
                callers::check(&place, semantic, program, &self.made)
            });
            self.lost.extend(lost.into_iter().flatten());
        }
    }

    fn check_formats(
        &mut self,
        sources: &[Source],
        resolver: &Resolver,
        formats: &BTreeMap<FormatKind, Formats>,
    ) {
        for source in sources {
            if !source.text.contains("ormatter") {
                continue;
            }
            let place = Place {
                path: &source.path,
                text: &source.text,
                resolver,
                steps: 0,
            };
            let lost = value::with_code(&source.path, &source.text, |semantic, _| {
                styles::undefined(&place, semantic, formats)
            });
            self.lost.extend(lost.into_iter().flatten());
        }
    }

    fn check_borrowed(&mut self, root: &Path, paths: &[String], generated: &generate::Generated) {
        let source = &generated.source;
        if self.base.as_ref() == Some(source) {
            return;
        }
        let template = paths.first().map_or("", String::as_str);
        for each in &generated.borrowed {
            let (locale, used) = (&each.locale, &each.used);
            let Some(first) = used.first() else {
                continue;
            };
            let named = template.replace(texts::LOCALE, locale);
            let named = named.split(texts::NAMESPACE).next().unwrap_or_default();
            let count = plural(used.len(), "text");
            let shown = self.base.as_ref().map_or_else(
                || "the name of the text is shown now".to_owned(),
                |base| format!("the text in {base} is shown now"),
            );
            let what = format!(
                "{locale} has no translation of {count}, such as `{first}`: {shown}, and rasp would show the text in {source}: add the missing translations first"
            );
            self.lose(Lost::open(&root.join(named), 1, what));
        }
    }

    fn lose(&mut self, lost: Lost) {
        _ = self.lost.insert(lost);
    }

    fn take(&mut self, files: &mut Files, path: &Path, moved: Moved) -> Result<()> {
        self.lost.extend(moved.lost);
        self.is_typed |= moved.is_typed;
        self.keeps_package |= moved.keeps_package;
        for maker in moved.makes {
            _ = match maker {
                Maker::Navigation => self.made.navigation.insert(path.to_path_buf()),
                Maker::Routing => self.made.routing.insert(path.to_path_buf()),
                Maker::Provider => self.made.providers.insert(path.to_path_buf()),
                _ => false,
            };
        }
        for (name, value) in moved.settings {
            _ = self.settings.entry(name).or_insert(value);
        }
        if let Some(mut request) = moved.request {
            self.lost.extend(std::mem::take(&mut request.lost));
            self.request = Some(request);
        }
        if let Some(text) = moved.text {
            self.changed += 1;
            drop(files.read(path)?);
            if moved.is_empty {
                _ = self.made.gone.insert(path.to_path_buf());
                files.remove(path.to_path_buf());
            } else {
                files.write(path.to_path_buf(), text);
            }
        }
        Ok(())
    }

    fn print(&self, out: &mut impl std::io::Write, files: &Files, notes: &[String]) -> Result<()> {
        let style = Style::stdout();
        for (is_open, title) in [
            (true, "to do by hand, because it cannot be moved:"),
            (false, "different after the move:"),
        ] {
            let lost: Vec<&Lost> = self
                .lost
                .iter()
                .filter(|lost| lost.is_open == is_open)
                .collect();
            let notes = if is_open { &[] } else { notes };
            if lost.is_empty() && notes.is_empty() {
                continue;
            }
            writeln!(out, "{title}")?;
            for lost in lost {
                let place = format!("{}:{}", files.shown(&lost.path), lost.line);
                writeln!(
                    out,
                    "  {} {}",
                    style.yellow(&visible(&place)),
                    visible(&lost.what)
                )?;
            }
            for note in notes {
                writeln!(out, "  {}", visible(note))?;
            }
        }
        Ok(())
    }
}
