const PUBLISHING: &str = "abstract acknowledgments afterword appendix backlink biblioentry bibliography biblioref chapter colophon conclusion cover credit credits dedication endnote endnotes epigraph epilogue errata example footnote foreword glossary glossref index introduction noteref notice pagebreak pagelist part preface prologue pullquote qna subtitle tip toc";

const ATTRIBUTES: [&str; 54] = [
    "aria-actions",
    "aria-activedescendant",
    "aria-atomic",
    "aria-autocomplete",
    "aria-braillelabel",
    "aria-brailleroledescription",
    "aria-busy",
    "aria-checked",
    "aria-colcount",
    "aria-colindex",
    "aria-colindextext",
    "aria-colspan",
    "aria-controls",
    "aria-current",
    "aria-describedby",
    "aria-description",
    "aria-details",
    "aria-disabled",
    "aria-dropeffect",
    "aria-errormessage",
    "aria-expanded",
    "aria-flowto",
    "aria-grabbed",
    "aria-haspopup",
    "aria-hidden",
    "aria-invalid",
    "aria-keyshortcuts",
    "aria-label",
    "aria-labelledby",
    "aria-level",
    "aria-live",
    "aria-modal",
    "aria-multiline",
    "aria-multiselectable",
    "aria-orientation",
    "aria-owns",
    "aria-placeholder",
    "aria-posinset",
    "aria-pressed",
    "aria-readonly",
    "aria-relevant",
    "aria-required",
    "aria-roledescription",
    "aria-rowcount",
    "aria-rowindex",
    "aria-rowindextext",
    "aria-rowspan",
    "aria-selected",
    "aria-setsize",
    "aria-sort",
    "aria-valuemax",
    "aria-valuemin",
    "aria-valuenow",
    "aria-valuetext",
];

const ROLES: [&str; 91] = [
    "alert",
    "alertdialog",
    "application",
    "article",
    "banner",
    "blockquote",
    "button",
    "caption",
    "cell",
    "checkbox",
    "code",
    "columnheader",
    "combobox",
    "comment",
    "complementary",
    "contentinfo",
    "definition",
    "deletion",
    "dialog",
    "directory",
    "document",
    "emphasis",
    "feed",
    "figure",
    "form",
    "graphics-document",
    "graphics-object",
    "graphics-symbol",
    "grid",
    "gridcell",
    "group",
    "heading",
    "image",
    "img",
    "insertion",
    "link",
    "list",
    "listbox",
    "listitem",
    "log",
    "main",
    "mark",
    "marquee",
    "math",
    "menu",
    "menubar",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "meter",
    "navigation",
    "none",
    "note",
    "option",
    "paragraph",
    "presentation",
    "progressbar",
    "radio",
    "radiogroup",
    "region",
    "row",
    "rowgroup",
    "rowheader",
    "scrollbar",
    "search",
    "searchbox",
    "sectionfooter",
    "sectionheader",
    "separator",
    "slider",
    "spinbutton",
    "status",
    "strong",
    "subscript",
    "suggestion",
    "superscript",
    "switch",
    "tab",
    "table",
    "tablist",
    "tabpanel",
    "term",
    "text",
    "textbox",
    "time",
    "timer",
    "toolbar",
    "tooltip",
    "tree",
    "treegrid",
    "treeitem",
];

pub(crate) fn known_attribute(name: &str) -> bool {
    ATTRIBUTES.contains(&name)
}

pub(crate) fn known_role(role: &str) -> bool {
    ROLES.contains(&role)
        || role
            .strip_prefix("doc-")
            .is_some_and(|name| PUBLISHING.split(' ').any(|known| known == name))
}

fn closest(
    name: &str,
    reach: usize,
    known: impl Iterator<Item = &'static str>,
) -> Option<&'static str> {
    let mut best = None;
    let mut nearest = reach + 1;
    for candidate in known {
        let distance = strsim::osa_distance(name, candidate);
        if distance < nearest {
            nearest = distance;
            best = Some(candidate);
        } else if distance == nearest {
            best = None;
        }
    }
    best.filter(|right| !right.starts_with(name) && !name.starts_with(right))
}

const fn reach(length: usize) -> usize {
    match length {
        0..5 => 0,
        5..9 => 1,
        _ => 2,
    }
}

pub(crate) fn closest_attribute(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    let own = name.strip_prefix("aria-")?.chars().count();
    closest(&name, reach(own), ATTRIBUTES.into_iter())
}

pub(crate) fn closest_role(role: &str) -> Option<&'static str> {
    let role = role.trim().to_ascii_lowercase();
    let reach = usize::from(role.chars().count() >= 4);
    let letters = |text: &str| {
        let mut letters: Vec<char> = text.chars().collect();
        letters.sort_unstable();
        letters
    };
    let single = |text: &str| {
        let mut letters: Vec<char> = text.chars().collect();
        letters.dedup();
        letters
    };
    let short = role.chars().count() < 6;
    closest(&role, reach, ROLES.into_iter()).filter(|right| {
        letters(right) == letters(&role)
            || single(right) == single(&role)
            || (!short && right.chars().next_back() == role.chars().next_back())
    })
}

#[cfg(test)]
mod tests {
    use super::{closest_attribute, closest_role, known_attribute, known_role};

    #[test]
    fn only_a_clear_misspelling_has_a_right_spelling() {
        assert!(known_attribute("aria-label") && !known_attribute("aria-labeledby"));
        assert!(known_role("button") && known_role("doc-toc") && !known_role("widget"));
        for (given, expected) in [
            ("aria-labeledby", Some("aria-labelledby")),
            ("aria-labxl", Some("aria-label")),
            ("aria-hiden", Some("aria-hidden")),
            ("aria-rows", None),
            ("aria-size", None),
            ("aria-owner", None),
            ("aria-xyz", None),
        ] {
            assert_eq!(closest_attribute(given), expected, "{given}");
        }
        for (given, expected) in [
            ("butxon", Some("button")),
            ("tabs", None),
            ("slide", None),
            ("mainly", None),
            ("slides", None),
            ("stats", None),
            ("particles", None),
            ("navigaton", Some("navigation")),
            ("dialgo", Some("dialog")),
            ("mian", Some("main")),
            ("buton", Some("button")),
            ("x", None),
        ] {
            assert_eq!(closest_role(given), expected, "{given}");
        }
    }
}
