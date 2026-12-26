#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PackageVersion {
    numbers: [u64; 3],
    is_release: bool,
    pre_release: Vec<Part>,
    build: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Text(String),
}

fn parts(text: &str) -> Vec<Part> {
    text.split('.')
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.parse()
                .map_or_else(|_| Part::Text(part.to_owned()), Part::Number)
        })
        .collect()
}

impl PackageVersion {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (text, build) = text.split_once('+').unwrap_or((text, ""));
        let (core, pre_release) = text.split_once('-').unwrap_or((text, ""));
        let mut numbers = core.split('.').map(|part| part.parse().ok());
        let version = Self {
            numbers: [numbers.next()??, numbers.next()??, numbers.next()??],
            is_release: pre_release.is_empty(),
            pre_release: parts(pre_release),
            build: parts(build),
        };
        numbers.next().is_none().then_some(version)
    }

    fn next_breaking(&self) -> Self {
        let numbers = match self.numbers {
            [0, minor, _] => [0, minor.saturating_add(1), 0],
            [major, ..] => [major.saturating_add(1), 0, 0],
        };
        Self {
            numbers,
            is_release: false,
            pre_release: Vec::new(),
            build: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Constraint {
    lowest: Option<(PackageVersion, bool)>,
    highest: Option<(PackageVersion, bool)>,
}

impl Constraint {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut constraint = Self::default();
        let mut text = text.trim();
        if text == "any" {
            return Some(constraint);
        }
        let mut count = 0;
        let mut has_caret = false;
        while !text.is_empty() {
            let sign = text.len() - text.trim_start_matches(['<', '>', '=', '^']).len();
            let (sign, rest) = text.split_at(sign);
            let rest = rest.trim_start();
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '^'))
                .unwrap_or(rest.len());
            let (version, after) = rest.split_at(end);
            let version = PackageVersion::parse(version)?;
            count += 1;
            match sign {
                "" => {
                    constraint.at_least(version.clone(), true);
                    constraint.at_most(version, true);
                }
                "^" => {
                    has_caret = true;
                    constraint.at_most(version.next_breaking(), false);
                    constraint.at_least(version, true);
                }
                ">" => constraint.at_least(version, false),
                ">=" => constraint.at_least(version, true),
                "<" => constraint.at_most(version, false),
                "<=" => constraint.at_most(version, true),
                _ => return None,
            }
            text = after.trim_start();
        }
        (count == 1 || count > 1 && !has_caret).then_some(constraint)
    }

    fn at_least(&mut self, version: PackageVersion, included: bool) {
        let is_tighter = self.lowest.as_ref().is_none_or(|(known, known_included)| {
            version > *known || version == *known && *known_included
        });
        if is_tighter {
            self.lowest = Some((version, included));
        }
    }

    fn at_most(&mut self, version: PackageVersion, included: bool) {
        let is_tighter = self.highest.as_ref().is_none_or(|(known, known_included)| {
            version < *known || version == *known && *known_included
        });
        if is_tighter {
            self.highest = Some((version, included));
        }
    }

    pub(crate) fn exactly(version: PackageVersion) -> Self {
        Self {
            lowest: Some((version.clone(), true)),
            highest: Some((version, true)),
        }
    }

    pub(crate) fn allows(&self, version: &PackageVersion) -> bool {
        self.lowest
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
            (
                ">=1.0.0 >=2.0.0 <4.0.0 <=3.0.0",
                &["2.0.0", "3.0.0"],
                &["1.5.0", "3.0.1"],
            ),
            (">1.0.0 >=1.0.0", &["1.0.1"], &["1.0.0"]),
            (
                ">=1.0.0-dev.9",
                &["1.0.0-dev.10", "1.0.0"],
                &["1.0.0-dev.8"],
            ),
            (">1.0.0+9", &["1.0.0+10"], &["1.0.0+9"]),
            ("^1.0.0-dev.1", &["1.0.0-dev.2", "1.0.0"], &["2.0.0"]),
            ("^18446744073709551615.0.0", &[], &["1.0.0"]),
        ] {
            let found = Constraint::parse(constraint).unwrap();
            let allows = |text: &str| found.allows(&PackageVersion::parse(text).unwrap());
            assert!(allowed.iter().all(|text| allows(text)), "{constraint}");
            assert!(!refused.iter().any(|text| allows(text)), "{constraint}");
        }
        for text in [
            "",
            "one",
            "^1",
            ">=1.0.0 x",
            "1.2.3.4",
            "=>1.0.0",
            "^1.0.0 <1.5.0",
        ] {
            assert!(Constraint::parse(text).is_none(), "{text}");
        }
    }
}
