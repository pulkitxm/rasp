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

fn base_name(cop: &str) -> &str {
    cop.rsplit_once('/').map_or(cop, |(_, name)| name)
}

pub(super) fn qualify<'a>(
    name: &str,
    path: &str,
    cops: impl Iterator<Item = &'a str> + Clone,
) -> Result<Qualified, ConfigError> {
    let mut warnings = Vec::new();
    let badge = Badge::parse(name);
    let full_name = badge.full_name();
    if full_name.contains('/') && cops.clone().any(|cop| cop == full_name) {
        return Ok(Qualified {
            name: name.to_owned(),
            warnings,
        });
    }
    if badge.department.is_none() && cops.clone().any(|cop| base_name(cop) == name) {
        warnings.push(format!("no department given for {name}."));
    }
    let candidates: Vec<&str> = cops.filter(|cop| base_name(cop) == badge.cop).collect();
    let name = match candidates.as_slice() {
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
