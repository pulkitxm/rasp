use std::path::Path;

use rustc_hash::FxHashMap;

use super::defaults::{DEFAULTS, plugin};
use super::environment::Environment;
use super::erb::{self, Scope};
use super::gems::{GemDirs, Lockfile, parse_lockfile};
use super::merge::{
    apply_preview, disable_departments, merge, override_departments, set_enabled, with_preview,
};
use super::obsoletion::is_deprecated;
use super::path::{
    Patterns, basename, dirname, expand, find_upwards, glob, is_absolute, join, parents, relative,
};
use super::presets;
use super::standard::{is_off, is_standard};
use super::target_ruby::{Lookup, smart_path};
use super::validator::Validator;
use super::value::{Map, Value};
use crate::cops::{built_in_version, department, is_built_in};
use crate::ruby_regex::Regexp;

use super::{Config, ConfigError, Options, Unsupported, fnmatch, registry, remote, yaml};

const MAX_INHERITANCE: usize = 50;

#[derive(Clone)]
pub(super) struct File {
    pub(super) path: String,
    pub(super) uri: Option<String>,
}

#[derive(Clone)]
pub(super) struct Layer {
    pub(super) map: Map,
    path: String,
}

pub(super) struct Context {
    pub(super) options: Options,
    pub(super) environment: Environment,
    pub(super) cwd: String,
    pub(super) project_root: Option<String>,
}

impl Context {
    pub(super) fn new(cwd: String, options: Options, environment: Environment) -> Self {
        let root = ["Gemfile", "gems.rb"]
            .iter()
            .find_map(|name| find_upwards(name, &cwd, None).last())
            .map(|file| dirname(&file).to_owned());
        Self {
            options,
            environment,
            cwd,
            project_root: root,
        }
    }

    pub(super) fn gemfile(&self) -> Option<String> {
        let given = self.environment.get("BUNDLE_GEMFILE");
        let given = given.filter(|file| !file.is_empty());
        given.map(ToOwned::to_owned).or_else(|| {
            parents(&self.cwd)
                .flat_map(|dir| ["gems.rb", "Gemfile"].map(|name| join(dir, name)))
                .find(|file| rasp_write::is_there(Path::new(file)))
        })
    }

    pub(super) fn base_dir(&self, loaded_path: Option<&str>) -> String {
        let home = self
            .environment
            .home()
            .map(|home| join(&home, ".rubocop.yml"));
        match loaded_path {
            Some(path)
                if basename(path).starts_with(".rubocop") && Some(path) != home.as_deref() =>
            {
                expand(dirname(path), &self.cwd)
            }
            _ => self.cwd.clone(),
        }
    }

    pub(super) fn lookup<'a>(
        &'a self,
        map: &'a Map,
        path: Option<&'a str>,
        base_dir: &'a str,
    ) -> Lookup<'a> {
        Lookup {
            environment: &self.environment,
            all_cops: map.get("AllCops").and_then(Value::as_map),
            loaded_path: path,
            base_dir,
            cwd: &self.cwd,
            project_root: self.project_root.as_deref(),
        }
    }
}

pub(super) fn defaults(context: &Context) -> Map {
    let mut defaults = DEFAULTS.clone();
    default_excludes(&mut defaults, context);
    defaults
}

fn default_excludes(map: &mut Map, context: &Context) {
    if context.options.beside_files {
        excludes_beside_files(map);
    } else {
        excludes_absolute(map, &context.cwd);
    }
}

fn excludes_beside_files(map: &mut Map) {
    for section in map.values_mut() {
        if let Value::Map(section) = section
            && let Some(Value::Array(patterns)) = section.get_mut("Exclude")
        {
            patterns.retain_mut(|pattern| {
                let Value::Str(text) = pattern else {
                    return true;
                };
                if is_absolute(text) {
                    return true;
                }
                let name = text.trim_start_matches("**/").to_owned();
                *text = format!("**/{name}");
                !name.contains('/')
            });
        }
    }
}

fn sure_settings(text: &str) -> Value {
    if let Ok(sure) = yaml::parse(text) {
        return sure.value;
    }
    let mut sections: Vec<String> = Vec::new();
    for line in text.lines() {
        let starts = line.starts_with(|c: char| c.is_alphabetic() || c == '"' || c == '\'');
        match sections.last_mut().filter(|_| !starts) {
            Some(section) => section.push_str(line),
            None => sections.push(line.to_owned()),
        }
        if let Some(section) = sections.last_mut() {
            section.push('\n');
        }
    }
    let mut anchors = String::new();
    let mut settings = Map::default();
    for section in sections {
        let alone = yaml::parse(&section);
        let sure = if alone.is_err() && section.contains('*') {
            yaml::parse(&format!("{anchors}{section}"))
        } else {
            alone
        };
        if let Ok(yaml::Document {
            value: Value::Map(sure),
            ..
        }) = sure
        {
            settings.extend(sure);
            if section.contains('&') {
                anchors.push_str(&section);
            }
        }
    }
    Value::Map(settings)
}

fn forget_unsure(value: &mut Value, sure: Option<&Value>) {
    let Value::Map(map) = value else {
        return;
    };
    map.retain(|key, value| {
        let sure = sure.and_then(|sure| sure.get(key));
        if key == "inherit_gem"
            && let Value::Map(gems) = value
        {
            gems.retain(|gem, paths| sure.and_then(|sure| sure.get(gem)) == Some(&*paths));
            return true;
        }
        if !["Exclude", "Excludes", "Include", "ignore", "inherit_from"].contains(&key.as_str()) {
            forget_unsure(value, sure);
            return true;
        }
        let known = sure.map(Value::list).unwrap_or_default();
        match value {
            Value::Array(patterns) if key == "Include" => {
                patterns.iter().all(|pattern| known.contains(pattern))
            }
            Value::Array(patterns) => {
                patterns.retain(|pattern| known.contains(pattern));
                true
            }
            Value::Str(_) => known.contains(value),
            _ => true,
        }
    });
}

fn excludes_absolute(map: &mut Map, base: &str) {
    for section in map.values_mut() {
        if let Value::Map(section) = section
            && let Some(Value::Array(patterns)) = section.get_mut("Exclude")
        {
            make_absolute(patterns, base);
        }
    }
}

fn add_plugin(defaults: &mut Map, mut plugin: Map, context: &Context) {
    default_excludes(&mut plugin, context);
    let mode = plugin
        .get("inherit_mode")
        .and_then(Value::as_map)
        .cloned()
        .unwrap_or_default();
    *defaults = merge(defaults, &plugin, &mode, false);
}

pub(super) fn make_absolute(patterns: &mut [Value], base: &str) {
    for pattern in patterns {
        if let Value::Str(text) = pattern
            && !is_absolute(text)
        {
            *text = expand(&format!("{base}/{text}"), base);
        }
    }
}

pub(super) fn invalid(message: impl Into<String>) -> ConfigError {
    ConfigError::Invalid(message.into())
}

pub(super) struct Loader<'a> {
    pub(super) context: &'a Context,
    extensions: &'a mut Vec<String>,
    pub(super) defaults: &'a mut Map,
    warnings: Vec<String>,
    unknown: Vec<String>,
    left_out: Vec<Unsupported>,
    is_lenient: bool,
    open: Vec<String>,
    finished: FxHashMap<String, Result<Layer, ConfigError>>,
}

impl<'a> Loader<'a> {
    pub(super) fn new(
        context: &'a Context,
        extensions: &'a mut Vec<String>,
        defaults: &'a mut Map,
    ) -> Self {
        Self {
            context,
            extensions,
            defaults,
            warnings: Vec::new(),
            unknown: Vec::new(),
            left_out: Vec::new(),
            is_lenient: false,
            open: Vec::new(),
            finished: FxHashMap::default(),
        }
    }

    pub(super) fn excludes(mut self, path: String) -> (Vec<Value>, Vec<Unsupported>) {
        self.is_lenient = true;
        let base = dirname(&path).to_owned();
        let layer = self.load(&File { path, uri: None });
        let settings = layer
            .ok()
            .and_then(|mut layer| layer.map.shift_remove("AllCops"));
        let patterns = settings.and_then(|settings| settings.get("Exclude").map(Value::list));
        let mut patterns = patterns.unwrap_or_default();
        make_absolute(&mut patterns, &base);
        let mut gaps = self.left_out;
        gaps.retain(|gap| matches!(gap, Unsupported::Erb { .. } | Unsupported::Remote(_)));
        patterns.retain(|pattern| {
            let is_known = Patterns::new(&Value::Array(vec![pattern.clone()]), "Exclude").is_ok();
            if !is_known {
                gaps.push(Unsupported::Pattern {
                    cop: "AllCops/Exclude".to_owned(),
                    pattern: pattern.inspect(),
                });
            }
            is_known
        });
        (patterns, gaps)
    }

    fn unless_lenient(&self, result: Result<(), ConfigError>) -> Result<(), ConfigError> {
        if self.is_lenient { Ok(()) } else { result }
    }

    pub(super) fn default_config(self) -> Result<Config, ConfigError> {
        let options = &self.context.options;
        let mut map = apply_preview(self.defaults, options.preview == Some(true));
        if options.disable_all_cops || options.enable_all_cops {
            set_enabled(&mut map, !options.disable_all_cops);
        }
        self.finish(map, None)
    }

    pub(super) fn config(mut self, path: &str) -> Result<Config, ConfigError> {
        let layer = self.load(&File {
            path: path.to_owned(),
            uri: None,
        })?;
        let base_dir = self.context.base_dir(Some(path));
        self.context
            .lookup(&layer.map, Some(path), &base_dir)
            .find()?
            .check()?;
        let mut map = layer.map;
        if !self.context.options.ignore_parent_exclusion && self.context.options.config.is_none() {
            self.add_parent_excludes(&mut map, path)?;
        }
        let map = self.merge_with_default(map)?;
        self.finish(map, Some(path.to_owned()))
    }

    pub(super) fn finish(mut self, map: Map, path: Option<String>) -> Result<Config, ConfigError> {
        let is_standard = path.as_deref().is_some_and(is_standard);
        for gem in self.extensions.clone() {
            if (!is_standard || gem == "standard")
                && let Some(used) = built_in_version(&gem)
            {
                self.compare_version(&gem, used);
            }
        }
        let foreign = self
            .extensions
            .iter()
            .filter(|name| !is_built_in(name) && (is_standard || !is_switched_off(name, &map)));
        let foreign = foreign.map(|name| {
            if name.starts_with('.') || name.contains('/') {
                Unsupported::RequiredFile(name.clone())
            } else {
                Unsupported::Plugin(name.clone())
            }
        });
        let unsupported = foreign
            .chain(self.unknown.into_iter().map(Unsupported::Cop))
            .chain(self.left_out)
            .chain(patterns(&map))
            .collect();
        let extensions = self.extensions.clone();
        Config::new(
            self.context,
            map,
            path,
            self.warnings,
            unsupported,
            extensions,
        )
    }

    fn smart_path(&self, file: &File) -> String {
        file.uri
            .clone()
            .unwrap_or_else(|| smart_path(&file.path, &self.context.cwd))
    }

    pub(super) fn load(&mut self, file: &File) -> Result<Layer, ConfigError> {
        if let Some(layer) = self.finished.get(&file.path) {
            return layer.clone();
        }
        let is_open = self.is_lenient && self.open.contains(&file.path);
        if is_open || self.open.len() > MAX_INHERITANCE {
            return Err(invalid(format!(
                "{} inherits from itself",
                self.smart_path(file)
            )));
        }
        self.open.push(file.path.clone());
        let layer = self.load_nested(file);
        self.open.truncate(self.open.len().saturating_sub(1));
        if self.is_lenient {
            self.finished.insert(file.path.clone(), layer.clone());
        }
        layer
    }

    fn load_nested(&mut self, file: &File) -> Result<Layer, ConfigError> {
        let path = file.path.as_str();
        let mut map = self.read(path)?;
        let plugins = map.shift_remove("plugins").unwrap_or(Value::Nil);
        let wanted = match &plugins {
            Value::Map(plugins) => {
                let is_wanted = |options: &Value| options.get("enabled").is_none_or(Value::truthy);
                let plugins = plugins.iter().filter(|(_, options)| is_wanted(options));
                plugins.map(|(name, _)| name.clone()).collect()
            }
            plugins => {
                let plugins = plugins.list().into_iter().filter(|plugin| !is_off(plugin));
                extension_names(&Value::Array(plugins.collect()))
            }
        };
        self.extend(wanted);
        let required = map.shift_remove("require").unwrap_or(Value::Nil);
        self.extend(extension_names(&required));
        self.inherit_gems(&mut map)?;
        self.inherit_files(&mut map, file)?;
        map.shift_remove("inherit_from");
        let checked = self.add_namespaces(&mut map, path);
        let checked = checked.and_then(|()| self.check(&mut map, path));
        self.unless_lenient(checked)?;
        Ok(Layer {
            map,
            path: file.path.clone(),
        })
    }

    pub(super) fn extend(&mut self, names: impl IntoIterator<Item = String>) {
        for name in names {
            if !self.extensions.contains(&name) {
                if let Some(plugin) = self.plugin(&name) {
                    add_plugin(self.defaults, plugin, self.context);
                }
                self.extensions.push(name);
            }
        }
    }

    fn plugin(&self, name: &str) -> Option<Map> {
        if let Some(known) = plugin(name) {
            return known.as_map().cloned();
        }
        let file = join(&self.gem_dir(name).ok()?, "config/default.yml");
        let text = rasp_write::own_utf8(Path::new(&file))?;
        let Value::Map(mut plugin) = yaml::parse(&text).ok()?.value else {
            return None;
        };
        plugin.retain(|name, _| DEFAULTS.contains_key(name) || name == "inherit_mode");
        Some(plugin)
    }

    fn has_foreign_extensions(&self) -> bool {
        self.extensions.iter().any(|name| !is_built_in(name))
    }

    pub(super) fn leave_out(&mut self, item: Unsupported) {
        if !self.left_out.contains(&item) {
            self.left_out.push(item);
        }
    }

    pub(super) fn read(&mut self, path: &str) -> Result<Map, ConfigError> {
        let preset = presets::text(path).map(|text| Ok(text.as_bytes().to_vec()));
        let bytes = preset.unwrap_or_else(|| rasp_write::read(Path::new(path)));
        let bytes = bytes.map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ConfigError::NotFound(format!("Configuration file not found: {path}"))
            } else {
                invalid(format!("{path}: {error}"))
            }
        })?;
        let text = String::from_utf8(bytes)
            .map_err(|_| ConfigError::Syntax(format!("{path}: the file is not valid UTF-8")))?;
        let scope = Scope {
            environment: &self.context.environment,
            cwd: &self.context.cwd,
        };
        let rendered = erb::render(&text, &scope);
        let smart = smart_path(path, &self.context.cwd);
        let is_unsure = !rendered.unknown.is_empty();
        for code in rendered.unknown {
            self.leave_out(Unsupported::Erb {
                file: smart.clone(),
                code,
            });
        }
        let mut document = yaml::parse(&rendered.text).map_err(|error| error.within(path))?;
        if is_unsure {
            forget_unsure(&mut document.value, Some(&sure_settings(&rendered.sure)));
        }
        self.warnings
            .extend(document.duplicates.iter().map(|duplicate| {
                let yaml::Duplicate { key, first, second } = duplicate;
                format!("{smart}:{first}: `{key}` is concealed by line {second}")
            }));
        match document.value {
            Value::Nil | Value::Bool(false) => Ok(Map::default()),
            Value::Map(map) => Ok(map),
            _ => Err(invalid(format!("Malformed configuration in {path}"))),
        }
    }

    fn inherit_gems(&mut self, map: &mut Map) -> Result<(), ConfigError> {
        let gems = match map.shift_remove("inherit_gem") {
            None | Some(Value::Nil | Value::Bool(false)) => return Ok(()),
            Some(Value::Map(gems)) => gems,
            Some(other) => return Err(invalid(format!("inherit_gem is not a Hash: {other}"))),
        };
        let mut files = map.get("inherit_from").map(Value::list).unwrap_or_default();
        for (gem, paths) in &gems {
            if gem == "rubocop" {
                return Err(invalid("can't inherit configuration from the rubocop gem"));
            }
            let paths = paths.strings();
            if !paths.is_empty() {
                match self.gem_files(gem, &paths) {
                    Ok(paths) => drop(files.splice(0..0, paths.into_iter().map(Value::Str))),
                    Err(error) => self.unless_lenient(Err(error))?,
                }
            }
        }
        map.insert("inherit_from".to_owned(), Value::Array(files));
        Ok(())
    }

    fn gem_files(&mut self, gem: &str, paths: &[String]) -> Result<Vec<String>, ConfigError> {
        let missing = match self.gem_dir(gem) {
            Ok(dir) => return Ok(paths.iter().map(|path| join(&dir, path)).collect()),
            Err(error) => error,
        };
        let files = paths.iter().map(|path| presets::path(gem, path));
        let files = files.collect::<Option<_>>().ok_or(missing)?;
        if let Some(used) = built_in_version(gem) {
            self.compare_version(gem, used);
        }
        Ok(files)
    }

    fn compare_version(&mut self, gem: &str, used: &'static str) {
        let mut gems = self.locked_gems().unwrap_or_default();
        let locked = gems.shift_remove(gem).map(|gem| gem.version);
        if let Some(locked) = locked.filter(|version| version.as_str() != used) {
            self.leave_out(Unsupported::GemVersion {
                gem: gem.to_owned(),
                wanted: locked.as_str().to_owned(),
                used,
            });
        }
    }

    fn locked_gems(&self) -> Option<Lockfile> {
        let gemfile = self.context.gemfile()?;
        let lockfile = if gemfile.ends_with("gems.rb") {
            join(dirname(&gemfile), "gems.locked")
        } else {
            format!("{gemfile}.lock")
        };
        parse_lockfile(&rasp_write::own_utf8(Path::new(&lockfile))?)
    }

    fn gem_dir(&self, gem: &str) -> Result<String, ConfigError> {
        let environment = &self.context.environment;
        let gemfile = self.context.gemfile();
        let gemfile_dir = gemfile
            .as_deref()
            .map_or(self.context.cwd.as_str(), dirname);
        let gems = self.locked_gems();
        let locked = gems
            .as_ref()
            .and_then(|gems| Some((gems.get(gem)?, gemfile_dir)));
        GemDirs {
            gem_paths: &environment.gem_paths(&self.context.cwd),
            bundle_paths: &environment.bundle_paths(gemfile_dir),
        }
        .locate(gem, locked)
        .ok_or_else(|| {
            ConfigError::MissingGem(format!("Unable to find gem {gem}; is the gem installed?"))
        })
    }

    fn inherited_files(&mut self, map: &Map, file: &File) -> Result<Vec<File>, ConfigError> {
        let mut files = Vec::new();
        for entry in map.get("inherit_from").map(Value::list).unwrap_or_default() {
            match entry {
                Value::Nil => {}
                Value::Str(name) if fnmatch::has_glob(&name) => {
                    files.extend(glob(&name, &self.context.cwd));
                }
                Value::Str(name) => files.push(name),
                other => return Err(invalid(format!("inherit_from is not a file name: {other}"))),
            }
        }
        Ok(files
            .into_iter()
            .filter_map(|name| self.inherited_file(name, file))
            .collect())
    }

    fn inherited_file(&mut self, name: String, file: &File) -> Option<File> {
        if presets::is_preset(&name) {
            return Some(File {
                path: name,
                uri: None,
            });
        }
        let uri = match &file.uri {
            _ if remote::is_remote(&name) => name,
            Some(uri) if !is_absolute(&name) => remote::relative(uri, &name),
            _ => {
                let path = self.context.environment.expand(&name, dirname(&file.path));
                return Some(File { path, uri: None });
            }
        };
        let context = self.context;
        let root = context
            .environment
            .cache_root(&context.cwd, context.project_root.as_deref());
        let Some(path) = remote::cached(&uri, root.as_deref()) else {
            self.leave_out(Unsupported::Remote(uri));
            return None;
        };
        Some(File {
            path,
            uri: Some(uri),
        })
    }

    fn inherit_files(&mut self, map: &mut Map, file: &File) -> Result<(), ConfigError> {
        let mut layers = Vec::new();
        for file in self.inherited_files(map, file)? {
            match self.load(&file) {
                Ok(layer) => layers.push(layer),
                Err(error) => self.unless_lenient(Err(error))?,
            }
        }
        let preview = self.inherited_preview(map, &layers);
        for layer in layers.iter().rev() {
            override_departments(&layer.map, map);
            disable_departments(&layer.map, map);
            for (name, value) in &layer.map {
                if let Value::Map(section) = value {
                    self.inherit_section(map, file, layer, (name, section), preview)?;
                }
            }
        }
        Ok(())
    }

    fn inherit_section(
        &self,
        map: &mut Map,
        file: &File,
        layer: &Layer,
        (name, section): (&String, &Map),
        preview: bool,
    ) -> Result<(), ConfigError> {
        let own = map.get(name);
        let inherits_include = section.contains_key("Include")
            && !own
                .and_then(|own| own.get("Include"))
                .is_some_and(Value::truthy);
        let mut merged = match own {
            None => section.clone(),
            Some(Value::Map(own)) => {
                let mode = own
                    .get("inherit_mode")
                    .filter(|mode| mode.truthy())
                    .or_else(|| map.get("inherit_mode"))
                    .and_then(Value::as_map);
                let mode = with_preview(mode.unwrap_or(&Map::default()), preview);
                merge(section, own, &mode, false)
            }
            Some(_) => {
                let path = self.smart_path(file);
                return Err(invalid(format!(
                    "the section {name:?} in {path} is not a Hash"
                )));
            }
        };
        if inherits_include && basename(&layer.path).starts_with(".rubocop") {
            let Some(Value::Array(patterns)) = merged.get_mut("Include") else {
                return Err(invalid(format!(
                    "{name}/Include in {} is not a list",
                    layer.path
                )));
            };
            for pattern in patterns {
                let Value::Str(text) = pattern else {
                    return Err(invalid(format!(
                        "{name}/Include in {} has an entry that is not a string",
                        layer.path
                    )));
                };
                let absolute = join(dirname(&layer.path), text);
                *text = relative(&absolute, dirname(&file.path), &self.context.cwd);
            }
        }
        map.insert(name.clone(), Value::Map(merged));
        Ok(())
    }

    fn inherited_preview(&self, map: &Map, layers: &[Layer]) -> bool {
        if let Some(preview) = self.context.options.preview {
            return preview;
        }
        std::iter::once(map)
            .chain(layers.iter().rev().map(|layer| &layer.map))
            .find_map(|map| map.get("AllCops")?.get("Preview"))
            .is_some_and(Value::is_true)
    }

    fn add_namespaces(&mut self, map: &mut Map, path: &str) -> Result<(), ConfigError> {
        let names: Vec<String> = map.keys().cloned().collect();
        let is_open = self.has_foreign_extensions();
        let foreign = |name: &str| {
            is_open
                && name
                    .rfind('/')
                    .is_some_and(|at| !registry::is_department(&name[..at]))
        };
        let names = names
            .iter()
            .filter(|name| !is_deprecated(name) && !foreign(name));
        for name in names {
            let cops = self.defaults.keys().map(String::as_str);
            let qualified = registry::qualify(name, path, cops.filter(|cop| cop.contains('/')))?;
            let smart = smart_path(path, &self.context.cwd);
            self.warnings.extend(
                qualified
                    .warnings
                    .iter()
                    .map(|warning| format!("{smart}: Warning: {warning}")),
            );
            if qualified.name != *name
                && let Some(section) = map.shift_remove(name)
            {
                map.insert(qualified.name, section);
            }
        }
        Ok(())
    }

    fn check(&mut self, map: &mut Map, path: &str) -> Result<(), ConfigError> {
        if let Some(Value::Map(all_cops)) = map.get_mut("AllCops") {
            for key in ["Exclude", "Include"] {
                let old = format!("{key}s");
                if all_cops.get(&old).is_some_and(Value::truthy)
                    && let Some(value) = all_cops.shift_remove(&old)
                {
                    all_cops.insert(key.to_owned(), value);
                    self.warnings.push(format!(
                        "{path} - AllCops/{old} was renamed to AllCops/{key}"
                    ));
                }
            }
        }
        let base_dir = self.context.base_dir(Some(path));
        let target_ruby = || {
            let target = self.context.lookup(map, Some(path), &base_dir).find();
            target.map_or(f64::INFINITY, |target| target.version)
        };
        let is_complete = self.left_out.is_empty();
        let findings = Validator {
            map,
            path: &smart_path(path, &self.context.cwd),
            extensions: self.extensions,
            is_complete,
            defaults: self.defaults,
            target_ruby: &target_ruby,
        }
        .run(
            self.context.options.ignore_unrecognized_cops
                || !is_complete
                || self.has_foreign_extensions(),
        )?;
        self.warnings.extend(findings.warnings);
        for name in findings.unknown {
            if !self.unknown.contains(&name) {
                self.unknown.push(name);
            }
        }
        for (name, section) in map.iter_mut() {
            let patterns = match section {
                Value::Nil => continue,
                Value::Map(section) => section.get_mut("Exclude"),
                _ => {
                    return Err(invalid(format!(
                        "the section {name:?} in {path} is not a Hash"
                    )));
                }
            };
            match patterns {
                None | Some(Value::Nil | Value::Bool(false)) => {}
                Some(Value::Array(patterns)) => make_absolute(patterns, &base_dir),
                Some(_) => {
                    return Err(invalid(format!("{name}/Exclude in {path} is not a list")));
                }
            }
        }
        Ok(())
    }

    fn add_parent_excludes(&mut self, map: &mut Map, path: &str) -> Result<(), ConfigError> {
        let root = self.context.project_root.as_deref();
        let Some(parent) = find_upwards(".rubocop.yml", path, root).last() else {
            return Ok(());
        };
        let cwd = self.context.cwd.as_str();
        if relative(&parent, cwd, cwd) == relative(path, cwd, cwd) {
            return Ok(());
        }
        let highest = self.load(&File {
            path: parent.clone(),
            uri: None,
        })?;
        let excludes = highest
            .map
            .get("AllCops")
            .and_then(|all_cops| all_cops.get("Exclude"));
        let Some(excludes) = excludes.filter(|excludes| excludes.truthy()) else {
            return Ok(());
        };
        let Some(Value::Map(all_cops)) = map.get_mut("AllCops") else {
            return Ok(());
        };
        let mut own = all_cops.get("Exclude").map(Value::list).unwrap_or_default();
        for exclude in excludes.list() {
            if !own.contains(&exclude) {
                own.push(exclude);
            }
        }
        all_cops.insert("Exclude".to_owned(), Value::Array(own));
        Ok(())
    }

    fn merge_with_default(&self, mut config: Map) -> Result<Map, ConfigError> {
        let options = &self.context.options;
        let all_cops = |key: &str| config.get("AllCops").and_then(|all_cops| all_cops.get(key));
        let preview = options
            .preview
            .unwrap_or_else(|| all_cops("Preview").is_some_and(Value::is_true));
        let (disabled, enabled) = if options.disable_all_cops || options.enable_all_cops {
            (options.disable_all_cops, options.enable_all_cops)
        } else {
            let truthy = |key: &str| all_cops(key).is_some_and(Value::truthy);
            (truthy("DisabledByDefault"), truthy("EnabledByDefault"))
        };
        let base = apply_preview(self.defaults, preview);
        let mut defaults = base.clone();
        if disabled || enabled {
            set_enabled(&mut defaults, !disabled);
        }
        if disabled {
            config = enable_listed(config, &base, &mut defaults)?;
        }
        disable_departments(&defaults, &mut config);
        let mode = config.get("inherit_mode").and_then(Value::as_map);
        let mode = with_preview(mode.unwrap_or(&Map::default()), preview);
        Ok(merge(&defaults, &config, &mode, true))
    }
}

fn is_switched_off(gem: &str, map: &Map) -> bool {
    let Some(department) = department(gem) else {
        return false;
    };
    let truthy = |name: &str, key: &str| {
        let value = map.get(name).and_then(|section| section.get(key));
        value.map(Value::truthy)
    };
    let is_off = match truthy(department, "Enabled") {
        Some(is_on) => !is_on,
        None => truthy("AllCops", "DisabledByDefault") == Some(true),
    };
    is_off
        && !map.keys().any(|name| {
            let cop = name.strip_prefix(department);
            cop.is_some_and(|cop| cop.starts_with('/')) && truthy(name, "Enabled") == Some(true)
        })
}

fn enable_listed(config: Map, base: &Map, defaults: &mut Map) -> Result<Map, ConfigError> {
    for (name, section) in &config {
        if name.contains('/') || !section.get("Enabled").is_some_and(Value::truthy) {
            continue;
        }
        for (cop, section) in defaults.iter_mut() {
            if cop
                .strip_prefix(name.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
                && let Value::Map(section) = section
            {
                let enabled = base[cop].get("Enabled").cloned().unwrap_or(Value::Nil);
                section.insert("Enabled".to_owned(), enabled);
            }
        }
    }
    let mut out = Map::default();
    for (name, section) in config {
        let Value::Map(section) = section else {
            return Err(invalid(format!("the section {name:?} is not a Hash")));
        };
        let mut listed = Map::from_iter([("Enabled".to_owned(), Value::Bool(true))]);
        listed.extend(section);
        out.insert(name, Value::Map(listed));
    }
    Ok(out)
}

pub(super) fn extension_names(value: &Value) -> Vec<String> {
    match value {
        Value::Map(map) => map.keys().cloned().collect(),
        other => other
            .list()
            .iter()
            .flat_map(|item| match item {
                Value::Map(map) => map.keys().cloned().collect(),
                other => vec![other.to_string()],
            })
            .collect(),
    }
}

fn patterns(map: &Map) -> Vec<Unsupported> {
    let mut unsupported = Vec::new();
    for (cop, section) in map {
        for key in ["AllowedPatterns", "IgnoredPatterns", "ForbiddenPatterns"] {
            for pattern in section.get(key).map(Value::strings).unwrap_or_default() {
                if Regexp::compile(&pattern, "").is_err() {
                    unsupported.push(Unsupported::Pattern {
                        cop: cop.clone(),
                        pattern,
                    });
                }
            }
        }
    }
    unsupported
}
