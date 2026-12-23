use super::short_name;

const TABLE: &str = include_str!("../../../../data/modules.txt");

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone, Copy)]
pub struct Known {
    is_check: bool,
    pub is_tree: bool,
    properties: &'static str,
    tokens: &'static str,
}

impl Known {
    #[must_use]
    pub fn find(module: &str) -> Option<Self> {
        let is_own = !module.contains('.') || module.starts_with("com.puppycrawl.");
        let name = short_name(module);
        let row = TABLE.lines().filter(|_| is_own).find_map(|line| {
            let rest = line.strip_prefix(name)?;
            rest.strip_prefix(' ')
        })?;
        let mut parts = row.split(' ');
        let kind = parts.next()?;
        Some(Self {
            is_check: matches!(kind, "T" | "R"),
            is_tree: kind.eq_ignore_ascii_case("t"),
            properties: parts.next().unwrap_or_default(),
            tokens: parts.next().unwrap_or_default(),
        })
    }

    #[must_use]
    pub fn has_property(&self, name: &str) -> bool {
        self.properties.split(',').any(|known| known == name)
            || (self.is_check
                && (matches!(name, "id" | "severity" | "tabWidth")
                    || (self.is_tree && name == "tokens")))
    }

    #[must_use]
    pub fn has_token(&self, name: &str) -> bool {
        self.tokens.split(',').any(|known| known == name)
    }
}

#[cfg(test)]
mod tests {
    use super::super::classes::{class_name, is_in_place};
    use super::super::modules::GROUPS;
    use super::Known;

    #[test]
    fn every_rule_of_rasp_is_a_module_of_checkstyle() {
        for (name, _) in GROUPS.iter().copied().flatten() {
            let known = Known::find(name).unwrap_or_else(|| panic!("{name} is not listed"));
            assert!(is_in_place(name, known.is_tree), "{name}");
            assert!(Known::find(&class_name(name)).is_some(), "{name}");
        }
    }

    #[test]
    fn what_checkstyle_does_not_have_is_not_known() {
        for name in ["JavadocStyle", "JUnitTestCase", "org.acme.LeftCurly", ""] {
            assert!(Known::find(name).is_none(), "{name}");
        }
        let curly = Known::find("LeftCurlyCheck").unwrap();
        assert!(curly.has_property("option") && curly.has_property("tokens"));
        assert!(!curly.has_property("maxLineLength"));
        assert!(curly.has_token("CLASS_DEF") && !curly.has_token("IDENT"));
    }
}
