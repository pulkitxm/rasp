use serde::Serialize;

use super::config::FormFactor;
use super::remedies::Kind;
use super::sources::Place;
use crate::diagnostic::Severity;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Judge {
    Static,
    Lighthouse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Problem {
    pub(crate) rule: String,
    pub(crate) from: Judge,
    pub(crate) severity: Severity,
    pub(crate) page: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) form_factors: Vec<FormFactor>,
    pub(crate) selector: Option<String>,
    pub(crate) snippet: Option<String>,
    pub(crate) file: Option<String>,
    pub(crate) line: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) candidates: Vec<Place>,
    pub(crate) message: String,
    pub(crate) expected: String,
    pub(crate) fix: Option<Kind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
}

pub(crate) fn static_name(audit: &str) -> &str {
    match audit {
        "html-has-lang" => "html-lang",
        "meta-viewport" => "viewport-zoom",
        "viewport" | "viewport-insight" => "meta-viewport",
        "unsized-images" => "image-dimensions",
        other => other,
    }
}

pub(crate) fn fix_for(rule: &str) -> Option<&'static str> {
    Some(match rule {
        "html-lang" => "html-lang",
        "charset" => "charset",
        "doctype" => "doctype",
        "meta-viewport" => "meta-viewport",
        "viewport-zoom" => "viewport-zoom",
        "image-dimensions" => "image-dimensions",
        "image-alt" => "decorative-alt",
        "aria-valid-attr" => "aria-attribute",
        "aria-roles" => "aria-role",
        "render-blocking-script" | "render-blocking-insight" => "defer-script",
        "font-display-insight" => "font-display",
        "lcp-discovery-insight" => "fetchpriority",
        "network-dependency-tree-insight" => "preconnect",
        "image-delivery-insight" => "image-size",
        "is-on-https" => "https-link",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{fix_for, static_name};
    use crate::audit::remedies::FIXES;
    use crate::audit::static_audit::rule_description;

    #[test]
    fn audits_and_rules_lead_to_a_fix_that_exists() {
        for (audit, rule) in [
            ("html-has-lang", "html-lang"),
            ("meta-viewport", "viewport-zoom"),
            ("viewport-insight", "meta-viewport"),
            ("unsized-images", "image-dimensions"),
            ("aria-valid-attr", "aria-valid-attr"),
        ] {
            assert_eq!(static_name(audit), rule, "{audit}");
            assert!(rule_description(rule).is_some(), "{rule}");
            let fix = fix_for(rule).unwrap();
            assert!(FIXES.iter().any(|(id, _, _)| *id == fix), "{fix}");
        }
        assert_eq!(fix_for("color-contrast"), None, "no fix");
    }
}
