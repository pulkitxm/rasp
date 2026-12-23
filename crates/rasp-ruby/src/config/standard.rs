use super::gems::GemVersion;
use super::loader::{File, Layer, Loader, extension_names, invalid, make_absolute};
use super::merge::{apply_preview, merge, set_enabled};
use super::path::{basename, dirname, find_upwards, join};
use super::value::{Map, Value, float_text, union};
use super::{Config, ConfigError, presets};

pub(super) const FILE: &str = ".standard.yml";
const TODO: &str = ".standard_todo.yml";
const NEWEST_RUBY: f64 = 3.4;
const OLDEST_RUBY: f64 = 2.0;

const GEMS: &[&str] = &[
    "standard",
    "standard-custom",
    "standard-performance",
    "rubocop-performance",
];

const IGNORED: &[&str] = &[
    ".git/**/*",
    "node_modules/**/*",
    "vendor/**/*",
    "bin/*",
    "db/schema.rb",
    "tmp/**/*",
];

const FIXED_SETTINGS: &[&str] = &[
    "Include",
    "Exclude",
    "StyleGuideBaseURL",
    "StyleGuideCopsOnly",
    "TargetRubyVersion",
    "EnabledByDefault",
    "DisabledByDefault",
    "Enabled",
];

#[must_use]
pub fn is_standard(path: &str) -> bool {
    basename(path) == FILE
}

fn parts(version: &str) -> Option<(u32, u32)> {
    GemVersion::parse(version)?;
    let mut parts = version.split('.').map(str::parse);
    let major = parts.next()?.ok()?;
    let minor = parts.next().and_then(Result::ok).unwrap_or(0);
    Some((major, minor))
}

fn base_rules((major, minor): (u32, u32)) -> String {
    match (major, minor) {
        (0, _) | (1, 0..9) => "config/ruby-1.8.yml".to_owned(),
        (1, _) => "config/ruby-1.9.yml".to_owned(),
        (2, 6..) => "config/ruby-2.7.yml".to_owned(),
        (2, _) | (3, 0..=3) => format!("config/ruby-{major}.{minor}.yml"),
        _ => "config/base.yml".to_owned(),
    }
}

fn performance_rules((major, minor): (u32, u32)) -> String {
    match (major, minor) {
        (0, _) | (1, 0..9) => "config/ruby-1.8.yml".to_owned(),
        (1, _) => "config/ruby-1.9.yml".to_owned(),
        (2, 0..=2) => format!("config/ruby-{major}.{minor}.yml"),
        _ => "config/base.yml".to_owned(),
    }
}

fn section<'a>(map: &'a mut Map, name: &str) -> Result<&'a mut Map, ConfigError> {
    let section = map
        .entry(name.to_owned())
        .or_insert_with(|| Value::Map(Map::new()));
    match section {
        Value::Map(section) => Ok(section),
        _ => Err(invalid(format!("the section {name:?} is not a Hash"))),
    }
}

fn exclude(map: &mut Map, cop: &str, pattern: &str, root: &str) -> Result<(), ConfigError> {
    let mut patterns = [Value::Str(pattern.to_owned())];
    make_absolute(&mut patterns, root);
    let section = section(map, cop)?;
    let known = section.get("Exclude").cloned();
    let known = known.unwrap_or_else(|| Value::Array(Vec::new()));
    let patterns = union(&known, &Value::Array(patterns.to_vec()));
    section.insert("Exclude".to_owned(), patterns);
    Ok(())
}

fn is_off(plugin: &Value) -> bool {
    let options = plugin.as_map().and_then(|plugin| plugin.values().next());
    let enabled = options.and_then(|options| options.get("enabled"));
    enabled.is_some_and(|enabled| !enabled.truthy())
}

impl Loader<'_> {
    pub(super) fn standard(mut self, path: &str) -> Result<Config, ConfigError> {
        let own = self.read(path)?;
        let todo = find_upwards(TODO, dirname(path), None).next();
        let todo = todo.map(|todo| self.read(&todo)).transpose()?;
        let list = |map: &Map, key: &str| map.get(key).map(Value::list).unwrap_or_default();

        self.extend(GEMS.iter().map(|gem| (*gem).to_owned()));
        let mut map = apply_preview(self.defaults, false);
        set_enabled(&mut map, false);
        let (version, wanted) = self.ruby_version(&own, path)?;
        let all_cops = section(&mut map, "AllCops")?;
        all_cops.insert("TargetRubyVersion".to_owned(), Value::Float(version));
        all_cops.insert("DisabledByDefault".to_owned(), Value::Bool(true));
        all_cops.insert("Exclude".to_owned(), Value::Array(Vec::new()));

        let plugins = list(&own, "plugins");
        let names = |plugin: &Value| extension_names(&Value::Array(vec![plugin.clone()]));
        let is_on = |gem: &str| {
            let mut switches = plugins.iter().filter(|plugin| names(plugin) == [gem]);
            switches.next_back().is_none_or(|plugin| !is_off(plugin))
        };
        let rules = [
            ("standard", base_rules(wanted), true),
            ("standard-custom", "config/base.yml".to_owned(), true),
            (
                "standard-performance",
                performance_rules(wanted),
                is_on("standard-performance"),
            ),
        ];
        let mut listed = Vec::new();
        for (gem, file, is_on) in rules {
            if is_on && let Some(path) = presets::path(gem, &file) {
                let layer = self.load(&File { path, uri: None })?;
                enable(&mut map, layer, &mut listed);
            }
        }
        let others = plugins.iter().filter(|plugin| !is_off(plugin));
        self.extend(others.flat_map(names));
        for file in list(&own, "extend_config") {
            self.extend_config(&file, &mut map)?;
        }

        let root = dirname(path).to_owned();
        let has_defaults = own.get("default_ignores").is_none_or(Value::truthy);
        for pattern in IGNORED.iter().filter(|_| has_defaults) {
            exclude(&mut map, "AllCops", pattern, &root)?;
        }
        for rule in [Some(&own), todo.as_ref()]
            .into_iter()
            .flatten()
            .flat_map(|map| list(map, "ignore"))
        {
            match rule {
                Value::Map(rule) => {
                    let cops = rule.iter().take(1);
                    for (pattern, cop) in cops.flat_map(|(pattern, cops)| {
                        cops.strings().into_iter().map(move |cop| (pattern, cop))
                    }) {
                        exclude(&mut map, &cop, pattern, &root)?;
                    }
                }
                rule => exclude(&mut map, "AllCops", &rule.to_string(), &root)?,
            }
        }
        self.finish(map, Some(path.to_owned()))
    }

    fn ruby_version(&self, own: &Map, path: &str) -> Result<(f64, (u32, u32)), ConfigError> {
        let wanted = match own.get("ruby_version").filter(|version| version.truthy()) {
            Some(version) => version.to_string(),
            None => {
                let base = dirname(path);
                let lookup = self.context.lookup(own, None, base);
                float_text(lookup.installed().unwrap_or(NEWEST_RUBY))
            }
        };
        let wanted = parts(&wanted)
            .ok_or_else(|| invalid(format!("`ruby_version` is not a version: {wanted}")))?;
        let version = format!("{}.{}", wanted.0, wanted.1);
        let version = version.parse().unwrap_or(NEWEST_RUBY);
        Ok((OLDEST_RUBY.max(version), wanted))
    }

    fn extend_config(&mut self, file: &Value, map: &mut Map) -> Result<(), ConfigError> {
        let name = file.to_string();
        let path = find_upwards(&name, &self.context.cwd, None).next();
        let path = path.unwrap_or_else(|| join(&self.context.cwd, &name));
        let mut layer = self.load(&File { path, uri: None })?;
        if let Some(Value::Map(settings)) = layer.map.shift_remove("AllCops") {
            let known = section(map, "AllCops")?;
            for (key, value) in settings {
                let is_new = !known.contains_key(&key) || self.is_default(&key, known);
                if is_new && !FIXED_SETTINGS.contains(&key.as_str()) {
                    known.insert(key, value);
                }
            }
        }
        layer.map.retain(|name, _| !map.contains_key(name));
        enable(map, layer, &mut Vec::new());
        Ok(())
    }

    fn is_default(&self, key: &str, settings: &Map) -> bool {
        let defaults = self.defaults.get("AllCops");
        defaults.and_then(|defaults| defaults.get(key)) == settings.get(key)
    }
}

fn enable(map: &mut Map, mut layer: Layer, listed: &mut Vec<String>) {
    layer.map.retain(|name, _| !listed.contains(name));
    for section in layer.map.values_mut() {
        if let Value::Map(section) = section
            && !section.contains_key("Enabled")
        {
            section.insert("Enabled".to_owned(), Value::Bool(true));
        }
    }
    *map = merge(map, &layer.map, &Map::new(), true);
    listed.extend(layer.map.into_keys());
}
