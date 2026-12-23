use std::collections::HashMap;
use std::sync::LazyLock;

use super::ConfigError;
use super::defaults::DEFAULTS;

pub(super) const DEPARTMENTS: [&str; 9] = [
    "Bundler",
    "Gemspec",
    "Layout",
    "Lint",
    "Metrics",
    "Migration",
    "Naming",
    "Security",
    "Style",
];

static BY_NAME: LazyLock<HashMap<&'static str, Vec<&'static str>>> = LazyLock::new(|| {
    let mut names: HashMap<&str, Vec<&str>> = HashMap::new();
    for cop in cop_names() {
        if let Some((_, name)) = cop.split_once('/') {
            names.entry(name).or_default().push(cop);
        }
    }
    names
});

pub fn cop_names() -> impl Iterator<Item = &'static str> {
    DEFAULTS
        .keys()
        .map(String::as_str)
        .filter(|name| name.contains('/'))
}

pub(super) fn is_cop(name: &str) -> bool {
    name.contains('/') && DEFAULTS.contains_key(name)
}

pub(super) fn is_department(name: &str) -> bool {
    DEPARTMENTS.contains(&name)
}

pub(super) struct Badge {
    pub(super) department: Option<String>,
    pub(super) cop: String,
}

impl Badge {
    pub(super) fn parse(name: &str) -> Self {
        let parts: Vec<String> = name
            .trim_end_matches('/')
            .split('/')
            .map(camel_case)
            .collect();
        let (cop, department) = parts
            .split_last()
            .map_or((String::new(), &[][..]), |(cop, rest)| (cop.clone(), rest));
        Self {
            department: (!department.is_empty()).then(|| department.join("/")),
            cop,
        }
    }

    pub(super) fn full_name(&self) -> String {
        match &self.department {
            Some(department) => format!("{department}/{}", self.cop),
            None => self.cop.clone(),
        }
    }
}

fn camel_case(part: &str) -> String {
    if part == "rspec" {
        return "RSpec".to_owned();
    }
    let mut out = String::with_capacity(part.len());
    let mut chars = part.chars().peekable();
    if let Some(first) = chars.next_if(char::is_ascii_lowercase) {
        out.push(first.to_ascii_uppercase());
    }
    while let Some(c) = chars.next() {
        if c == '_'
            && let Some(next) = chars.next_if(char::is_ascii_lowercase)
        {
            out.push(next.to_ascii_uppercase());
        } else {
            out.push(c);
        }
    }
    out
}

pub(super) struct Qualified {
    pub(super) name: String,
    pub(super) warnings: Vec<String>,
}

impl Qualified {
    pub(super) fn without_department(name: &str, cop: String) -> Self {
        Self {
            name: cop,
            warnings: vec![no_department(name)],
        }
    }
}

fn no_department(name: &str) -> String {
    format!("no department given for {name}.")
}

pub(super) fn is_base_name(name: &str) -> bool {
    BY_NAME.contains_key(name)
}

pub(super) fn qualify(name: &str, path: &str) -> Result<Qualified, ConfigError> {
    let mut warnings = Vec::new();
    let badge = Badge::parse(name);
    let full_name = badge.full_name();
    if is_cop(&full_name) {
        return Ok(Qualified {
            name: name.to_owned(),
            warnings,
        });
    }
    if badge.department.is_none() && is_base_name(name) {
        warnings.push(no_department(name));
    }
    let candidates = BY_NAME
        .get(badge.cop.as_str())
        .map_or(&[][..], Vec::as_slice);
    let name = match candidates {
        [] => name.to_owned(),
        [cop] => {
            if badge.department.is_some() {
                warnings.push(format!(
                    "{full_name} has the wrong namespace - replace it with {cop}"
                ));
            }
            (*cop).to_owned()
        }
        cops => {
            return Err(ConfigError::Invalid(format!(
                "Ambiguous cop name `{full_name}` used in {path} needs department qualifier. \
                 Did you mean {}?",
                cops.join(" or ")
            )));
        }
    };
    Ok(Qualified { name, warnings })
}
