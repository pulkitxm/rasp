use std::fmt;

use serde_yaml_ng::Value;

use super::Rule;
use crate::lint::file::File;
use crate::lint::options::{Options, Severity};
use crate::lint::report::Report;
use crate::syntax::{
    AttributeSyntax, AvailabilityArgumentListSyntax, AvailabilityConditionSyntax,
    PlatformVersionSyntax, SyntaxCollection, TokenKind,
};

pub const RULE: Rule = Rule::warning("deployment_target", check);

const DEFAULTS: [(&str, Version); 4] = [
    ("iOS", Version(7, 0, 0)),
    ("macOS", Version(10, 9, 0)),
    ("tvOS", Version(9, 0, 0)),
    ("watchOS", Version(1, 0, 0)),
];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version(u64, u64, u64);

impl Version {
    fn parse(text: &str) -> Option<Self> {
        let parts: Vec<u64> = text
            .split('.')
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        let part = |index: usize| parts.get(index).copied().unwrap_or(0);
        Some(Self(part(0), part(1), part(2)))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(major, minor, patch) = self;
        write!(formatter, "{major}.{minor}")?;
        if *patch > 0 {
            write!(formatter, ".{patch}")?;
        }
        Ok(())
    }
}

struct Targets {
    severity: Severity,
    versions: Vec<(String, Version)>,
}

impl Targets {
    fn new(options: &Options) -> Self {
        let mut versions = Vec::new();
        for (platform, default) in DEFAULTS {
            let extension = format!("{platform}ApplicationExtension");
            let target = configured(options, platform).unwrap_or(default);
            let extension_target = configured(options, &extension).unwrap_or(target);
            versions.push((platform.to_owned(), target));
            versions.push((extension, extension_target));
        }
        Self {
            severity: options.severity_of("severity").unwrap_or(RULE.severity),
            versions,
        }
    }

    fn of(&self, platform: &str) -> Option<Version> {
        let platform = if platform == "OSX" { "macOS" } else { platform };
        self.versions
            .iter()
            .find_map(|(name, version)| (name == platform).then_some(*version))
    }
}

fn configured(options: &Options, platform: &str) -> Option<Version> {
    let key = format!("{platform}_deployment_target");
    let text = match options.get(&key)? {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    };
    let version = Version::parse(&text);
    if version.is_none() {
        options.reject(&key);
    }
    version
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let targets = Targets::new(options);
    for attribute in file.nodes::<AttributeSyntax<'_>>() {
        let list = attribute
            .arguments()
            .and_then(|arguments| arguments.as_::<AvailabilityArgumentListSyntax<'_>>());
        if let Some(list) = list {
            let position = attribute.start_position();
            check_versions(position, "attribute", list, &targets, report);
        }
    }
    for condition in file.nodes::<AvailabilityConditionSyntax<'_>>() {
        let kind = match condition.availability_keyword().token_kind() {
            TokenKind::PoundUnavailable => "negative condition",
            _ => "condition",
        };
        let position = condition.start_position();
        let list = condition.availability_arguments();
        check_versions(position, kind, list, &targets, report);
    }
}

fn check_versions(
    position: usize,
    kind: &str,
    list: AvailabilityArgumentListSyntax<'_>,
    targets: &Targets,
    report: &mut Report<'_, '_>,
) {
    let platforms = list
        .iter()
        .filter_map(|argument| argument.argument().as_::<PlatformVersionSyntax<'_>>());
    for required in platforms {
        let platform = required.platform().text();
        let Some(target) = targets.of(platform) else {
            continue;
        };
        let version = required
            .version()
            .map(|version| version.description())
            .unwrap_or_default();
        if Version::parse(&version).is_some_and(|version| version <= target) {
            report.at_with(
                position,
                targets.severity,
                format!(
                    "Availability {kind} is using a version ({version}) that is satisfied by the deployment target ({target}) for platform {platform}"
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Severity;
    use crate::lint::marked::{assert_marked, violations};

    const RULE: &str = "deployment_target";

    fn reasons(options: &str, source: &str) -> Vec<String> {
        violations(RULE, options, source)
            .into_iter()
            .map(|violation| violation.reason)
            .collect()
    }

    #[test]
    fn every_platform_has_its_own_finding() {
        assert_eq!(
            reasons("", "@available(OSX 10.8.0, iOS 7, tvOS 10, *) class A {}"),
            [
                "Availability attribute is using a version (10.8.0) that is satisfied by the deployment target (10.9) for platform OSX",
                "Availability attribute is using a version (7) that is satisfied by the deployment target (7.0) for platform iOS",
            ]
        );
    }

    #[test]
    fn the_severity_needs_its_key() {
        let severity =
            |options| violations(RULE, options, "@available(iOS 6, *) class A {}")[0].severity;
        assert_eq!(severity("error"), Severity::Warning);
        assert_eq!(severity("{severity: error}"), Severity::Error);
    }

    #[test]
    fn extensions_follow_their_platform() {
        let source = "↓@available(iOSApplicationExtension 8, *) class A {}";
        let unmarked = "@available(iOSApplicationExtension 8, *) class A {}";
        assert_marked(RULE, "{iOS_deployment_target: 8}", source);
        let both = "{iOS_deployment_target: 8, iOSApplicationExtension_deployment_target: 7.1}";
        assert_marked(RULE, both, unmarked);
    }

    #[test]
    fn targets_can_have_three_parts() {
        let source = "if #unavailable(iOS 11.2.3) {}";
        assert_eq!(
            reasons("{iOS_deployment_target: 11.2.3}", source),
            [
                "Availability negative condition is using a version (11.2.3) that is satisfied by the deployment target (11.2.3) for platform iOS"
            ]
        );
        assert_marked(RULE, "{iOS_deployment_target: 11.2.2}", source);
    }
}
