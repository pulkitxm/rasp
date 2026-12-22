#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PackageVersion {
    numbers: [u64; 3],
    is_release: bool,
    pre_release: String,
    build: String,
}

impl PackageVersion {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (text, build) = text.split_once('+').unwrap_or((text, ""));
        let (core, pre_release) = text.split_once('-').unwrap_or((text, ""));
        let mut numbers = core.split('.').map(|part| part.parse().ok());
        let version = Self {
            numbers: [numbers.next()??, numbers.next()??, numbers.next()??],
            is_release: pre_release.is_empty(),
            pre_release: pre_release.to_owned(),
            build: build.to_owned(),
        };
        numbers.next().is_none().then_some(version)
    }

    fn next_breaking(&self) -> Self {
        let numbers = match self.numbers {
            [0, minor, _] => [0, minor + 1, 0],
            [major, ..] => [major + 1, 0, 0],
        };
        Self {
            numbers,
            is_release: false,
            pre_release: String::new(),
            build: String::new(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Constraint {
    exact: Option<PackageVersion>,
    lowest: Option<(PackageVersion, bool)>,
    highest: Option<(PackageVersion, bool)>,
}

impl Constraint {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut constraint = Self::default();
        let mut text = text.trim();
        if text.is_empty() || text == "any" {
            return Some(constraint);
        }
        while !text.is_empty() {
            let sign = text.len() - text.trim_start_matches(['<', '>', '=', '^']).len();
            let (sign, rest) = text.split_at(sign);
            let rest = rest.trim_start();
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '^'))
                .unwrap_or(rest.len());
            let (version, after) = rest.split_at(end);
            let version = PackageVersion::parse(version)?;
            match sign {
                "" => constraint.exact = Some(version),
                "^" => {
                    constraint.highest = Some((version.next_breaking(), false));
                    constraint.lowest = Some((version, true));
                }
                ">" => constraint.lowest = Some((version, false)),
                ">=" => constraint.lowest = Some((version, true)),
                "<" => constraint.highest = Some((version, false)),
                "<=" => constraint.highest = Some((version, true)),
                _ => return None,
            }
            text = after.trim_start();
        }
        Some(constraint)
    }

    pub(crate) fn exactly(version: PackageVersion) -> Self {
        Self {
            exact: Some(version),
            ..Self::default()
        }
    }

    pub(crate) fn allows(&self, version: &PackageVersion) -> bool {
        self.exact.as_ref().is_none_or(|exact| exact == version)
            && self
                .lowest
                .as_ref()
                .is_none_or(|(lowest, included)| version > lowest || *included && version == lowest)
            && self.highest.as_ref().is_none_or(|(highest, included)| {
                version < highest || *included && version == highest
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraints_allow_the_versions_that_pub_allows() {
        for (constraint, allowed, refused) in [
            (
                "^2.0.1",
                &["2.0.1", "2.9.0", "2.0.1+1"][..],
                &["2.0.0", "3.0.0"][..],
            ),
            ("^0.2.0", &["0.2.0+1", "0.2.9"], &["0.3.0", "1.0.0"]),
            (">=1.0.0 <2.0.0", &["1.0.0", "1.99.0"], &["0.9.0", "2.0.0"]),
            (">= 1.0.0 <= 2.0.0", &["1.0.0", "2.0.0"], &["2.0.1"]),
            (">1.0.0", &["1.0.1", "9.0.0"], &["1.0.0"]),
            ("5.1.0", &["5.1.0"], &["5.1.0+1", "5.1.1"]),
            ("any", &["0.0.1", "9.0.0"], &[]),
            ("", &["0.0.1"], &[]),
        ] {
            let found = Constraint::parse(constraint).unwrap();
            let allows = |text: &str| found.allows(&PackageVersion::parse(text).unwrap());
            assert!(allowed.iter().all(|text| allows(text)), "{constraint}");
            assert!(!refused.iter().any(|text| allows(text)), "{constraint}");
        }
        for text in ["one", "^1", ">=1.0.0 x", "1.2.3.4", "=>1.0.0"] {
            assert!(Constraint::parse(text).is_none(), "{text}");
        }
    }
}
