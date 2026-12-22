use std::collections::{BTreeMap, HashMap, HashSet};

use scraper::{ElementRef, Node};
use url::Url;

use super::aria::{
    self, Meaning, Value, attr, filled, focusable, global_attribute, has_word, meaning, parents,
    tabbable,
};
use super::page::{Page, is_stylesheet};
use super::static_audit::{Emitter, hidden_from_readers, in_svg};
use crate::diagnostic::Severity;

pub(crate) const RULES: [(&str, Severity, &str); 63] = [
    (
        "accesskeys",
        Severity::Warn,
        "Give every accesskey on a page a different key",
    ),
    (
        "aria-allowed-attr",
        Severity::Warn,
        "Use only the aria-* attributes that the role of the element supports",
    ),
    (
        "aria-allowed-role",
        Severity::Warn,
        "Put a role only on an element that may have it, or use the element that already means it",
    ),
    (
        "aria-command-name",
        Severity::Warn,
        "Give elements with role=button, link or menuitem text or an aria-label",
    ),
    (
        "aria-conditional-attr",
        Severity::Warn,
        "Leave out aria-checked on native checkboxes, and tree attributes on rows outside a treegrid",
    ),
    (
        "aria-deprecated-role",
        Severity::Warn,
        "Replace deprecated roles such as directory with the role that took their place",
    ),
    (
        "aria-dialog-name",
        Severity::Warn,
        "Give elements with role=dialog or alertdialog an aria-label or aria-labelledby",
    ),
    (
        "aria-hidden-body",
        Severity::Warn,
        "Do not put aria-hidden=\"true\" on <body>",
    ),
    (
        "aria-hidden-focus",
        Severity::Warn,
        "Keep elements that take keyboard focus out of aria-hidden=\"true\" parts",
    ),
    (
        "aria-input-field-name",
        Severity::Warn,
        "Give custom input fields an aria-label or aria-labelledby",
    ),
    (
        "aria-meter-name",
        Severity::Warn,
        "Give elements with role=meter an aria-label or aria-labelledby",
    ),
    (
        "aria-progressbar-name",
        Severity::Warn,
        "Give elements with role=progressbar an aria-label or aria-labelledby",
    ),
    (
        "aria-prohibited-attr",
        Severity::Warn,
        "Do not name an element with aria-label when its role cannot have a name",
    ),
    (
        "aria-required-attr",
        Severity::Warn,
        "Set the aria-* attributes that the role requires",
    ),
    (
        "aria-required-children",
        Severity::Warn,
        "Fill composite roles such as list or tablist with the child roles they require",
    ),
    (
        "aria-required-parent",
        Severity::Warn,
        "Put roles such as tab or listitem inside the parent role they require",
    ),
    (
        "aria-roles",
        Severity::Warn,
        "Use a role that exists in WAI-ARIA",
    ),
    (
        "aria-toggle-field-name",
        Severity::Warn,
        "Give custom checkboxes, radios, switches and options text or an aria-label",
    ),
    (
        "aria-tooltip-name",
        Severity::Warn,
        "Give elements with role=tooltip text or an aria-label",
    ),
    (
        "aria-treeitem-name",
        Severity::Warn,
        "Give elements with role=treeitem text or an aria-label",
    ),
    (
        "aria-valid-attr",
        Severity::Warn,
        "Use only aria-* attributes that exist",
    ),
    (
        "aria-valid-attr-value",
        Severity::Warn,
        "Give aria-* attributes a value they accept, and refer only to ids on the page",
    ),
    (
        "autocomplete-valid",
        Severity::Warn,
        "Use the autocomplete tokens that the HTML standard defines",
    ),
    (
        "button-name",
        Severity::Warn,
        "Give every <button> text or an aria-label",
    ),
    (
        "bypass",
        Severity::Warn,
        "Give the page a <main>, a heading or a skip link so keyboard users can pass the navigation",
    ),
    (
        "canonical",
        Severity::Warn,
        "Use one absolute URL in <link rel=\"canonical\">",
    ),
    (
        "charset",
        Severity::Warn,
        "Declare <meta charset=\"utf-8\"> in the first 1024 bytes of the page",
    ),
    (
        "crawlable-anchors",
        Severity::Warn,
        "Give links an href with a URL that crawlers can follow",
    ),
    (
        "definition-list",
        Severity::Warn,
        "Put only <dt> and <dd> groups, <script>, <template> or <div> inside <dl>",
    ),
    ("dlitem", Severity::Warn, "Put <dt> and <dd> inside a <dl>"),
    (
        "doctype",
        Severity::Warn,
        "Start the page with <!doctype html>",
    ),
    (
        "duplicate-id-aria",
        Severity::Warn,
        "Use an id that a label or an aria-* attribute refers to only once",
    ),
    ("empty-heading", Severity::Warn, "Give every heading text"),
    (
        "form-field-multiple-labels",
        Severity::Warn,
        "Give a form field one <label>",
    ),
    ("frame-title", Severity::Warn, "Give every <iframe> a title"),
    (
        "heading-order",
        Severity::Warn,
        "Do not skip a heading level on the way down",
    ),
    (
        "hreflang",
        Severity::Warn,
        "Use a valid language code and an absolute URL in hreflang links",
    ),
    (
        "html-lang-valid",
        Severity::Warn,
        "Use a valid language code in the lang attribute of <html>",
    ),
    (
        "html-xml-lang-mismatch",
        Severity::Warn,
        "Use the same language in lang and xml:lang on <html>",
    ),
    (
        "identical-links-same-purpose",
        Severity::Warn,
        "Use the same text only for links that go to the same place",
    ),
    (
        "image-redundant-alt",
        Severity::Warn,
        "Do not repeat the text next to an image in its alt attribute",
    ),
    (
        "input-button-name",
        Severity::Warn,
        "Give button inputs a value",
    ),
    (
        "input-image-alt",
        Severity::Warn,
        "Give <input type=\"image\"> an alt attribute",
    ),
    (
        "is-crawlable",
        Severity::Warn,
        "Remove noindex from pages that search engines should find",
    ),
    (
        "label",
        Severity::Warn,
        "Give every form field a <label>, an aria-label or a title",
    ),
    (
        "landmark-one-main",
        Severity::Warn,
        "Put the main content of the page in one <main> element",
    ),
    (
        "link-name",
        Severity::Warn,
        "Give every link text, an image with alt text or an aria-label",
    ),
    (
        "link-text",
        Severity::Warn,
        "Use link text that says where the link goes",
    ),
    (
        "list",
        Severity::Warn,
        "Put only <li>, <script> or <template> directly inside <ul> and <ol>",
    ),
    (
        "listitem",
        Severity::Warn,
        "Put <li> inside <ul>, <ol> or <menu>",
    ),
    (
        "meta-description",
        Severity::Warn,
        "Pages need a <meta name=\"description\"> with text",
    ),
    (
        "meta-refresh",
        Severity::Warn,
        "Do not refresh or redirect the page after a delay",
    ),
    (
        "object-alt",
        Severity::Warn,
        "Give every <object> a title or an aria-label",
    ),
    (
        "presentation-role-conflict",
        Severity::Warn,
        "Do not make an element with role=none focusable or give it a global aria-* attribute",
    ),
    (
        "robots-txt",
        Severity::Warn,
        "Use only directives in robots.txt that crawlers understand",
    ),
    (
        "select-name",
        Severity::Warn,
        "Give every <select> a <label> or an aria-label",
    ),
    (
        "svg-img-alt",
        Severity::Warn,
        "Give an <svg> with role=img a <title> or an aria-label",
    ),
    ("tabindex", Severity::Warn, "Do not use a tabindex above 0"),
    (
        "table-duplicate-name",
        Severity::Warn,
        "Do not repeat the <caption> of a table in its summary",
    ),
    (
        "td-headers-attr",
        Severity::Warn,
        "Refer only to header cells of the same table in the headers attribute",
    ),
    (
        "th-has-data-cells",
        Severity::Warn,
        "Give every table header cells to describe",
    ),
    (
        "valid-lang",
        Severity::Warn,
        "Use valid language codes in lang attributes",
    ),
    (
        "video-caption",
        Severity::Warn,
        "Give every <video> a <track kind=\"captions\">",
    ),
];

struct Facts<'a> {
    page: &'a Page,
    all: Vec<ElementRef<'a>>,
    ids: HashMap<&'a str, Vec<ElementRef<'a>>>,
    labels: HashMap<&'a str, Vec<ElementRef<'a>>>,
    owned: HashSet<&'a str>,
    sheets_known: bool,
}

fn only_fonts_missing(page: &Page, all: &[ElementRef<'_>]) -> bool {
    let remote = |link: &&ElementRef<'_>| {
        link.value().name() == "link"
            && is_stylesheet(link)
            && attr(link, "href").is_some_and(|href| href.contains("//"))
    };
    let imports_known =
        !page.styles.mentions("@import") || page.styles.mentions("fonts.googleapis.com");
    imports_known
        && all.iter().filter(remote).all(|link| {
            attr(link, "href").is_some_and(|href| FONT_HOSTS.iter().any(|host| href.contains(host)))
        })
}

const FONT_HOSTS: [&str; 5] = [
    "//fonts.googleapis.com/",
    "//fonts.bunny.net/",
    "//fonts.cdnfonts.com/",
    "//use.typekit.net/",
    "//rsms.me/",
];

const REFERENCES: [&str; 9] = [
    "aria-activedescendant",
    "aria-actions",
    "aria-controls",
    "aria-describedby",
    "aria-details",
    "aria-errormessage",
    "aria-flowto",
    "aria-labelledby",
    "aria-owns",
];

const HIDING_WORDS: [&str; 14] = [
    "hidden",
    "hide",
    "invisible",
    "none",
    "collapse",
    "modal",
    "dropdown",
    "offcanvas",
    "tab-pane",
    "menu",
    "popup",
    "drawer",
    "overlay",
    "dialog",
];

fn sounds_hidden(element: &ElementRef<'_>) -> bool {
    std::iter::once(*element)
        .chain(parents(element))
        .filter_map(|part| attr(&part, "class"))
        .any(|class| {
            let class = class.to_ascii_lowercase();
            HIDING_WORDS.iter().any(|word| class.contains(word))
        })
}

impl<'a> Facts<'a> {
    fn gather(page: &'a Page) -> Self {
        let mut facts = Self {
            page,
            all: page.elements().collect(),
            ids: HashMap::new(),
            labels: HashMap::new(),
            owned: HashSet::new(),
            sheets_known: !page.styles.unclear(&["display", "visibility"]),
        };
        facts.sheets_known |= !page.styles.complete && only_fonts_missing(page, &facts.all);
        for element in &facts.all {
            for (name, value) in element.value().attrs() {
                match name {
                    "id" if !value.is_empty() => {
                        facts.ids.entry(value).or_default().push(*element);
                    }
                    "for" if element.value().name() == "label" => {
                        facts.labels.entry(value).or_default().push(*element);
                    }
                    "aria-owns" => facts.owned.extend(value.split_ascii_whitespace()),
                    _ => {}
                }
            }
        }
        facts
    }

    fn rendered(&self, element: &ElementRef<'_>) -> bool {
        !self.page.styles.may_be_hidden(element) && (self.sheets_known || !sounds_hidden(element))
    }

    fn shown(&self, element: &ElementRef<'_>) -> bool {
        !hidden_from_readers(element) && self.rendered(element)
    }

    fn refers(&self, ids: &str) -> bool {
        ids.split_ascii_whitespace()
            .any(|id| self.ids.contains_key(id))
    }

    fn named_by_itself(&self, element: &ElementRef<'_>) -> bool {
        filled(element, "aria-label").is_some()
            || filled(element, "title").is_some()
            || attr(element, "aria-labelledby").is_some_and(|ids| self.refers(ids))
    }

    fn named_by_content(&self, element: &ElementRef<'_>, except: Option<&ElementRef<'_>>) -> bool {
        element.children().any(|child| match child.value() {
            Node::Text(text) => !text.trim().is_empty(),
            Node::Element(_) => ElementRef::wrap(child).is_some_and(|inside| {
                except != Some(&inside)
                    && !silent(&inside)
                    && (self.names_its_parent(&inside) || self.named_by_content(&inside, except))
            }),
            _ => false,
        })
    }

    fn names_its_parent(&self, element: &ElementRef<'_>) -> bool {
        let name = element.value().name();
        self.named_by_itself(element)
            || filled(element, "alt").is_some()
            || filled(element, "placeholder").is_some()
            || matches!(name, "input" | "select" | "textarea" | "slot" | "object")
            || name.contains('-')
    }

    fn unnamed(&self, element: &ElementRef<'_>) -> bool {
        !self.named_by_itself(element) && !self.named_by_content(element, None)
    }

    fn labels_of(&self, field: &ElementRef<'a>) -> Vec<ElementRef<'a>> {
        let mut found: Vec<ElementRef<'a>> = attr(field, "id")
            .and_then(|id| self.labels.get(id))
            .cloned()
            .unwrap_or_default();
        for parent in parents(field) {
            if parent.value().name() == "label" && !found.contains(&parent) {
                found.push(parent);
            }
        }
        found
    }

    fn labelled(&self, field: &ElementRef<'a>) -> bool {
        self.labels_of(field).iter().any(|label| {
            self.named_by_itself(label)
                || self.named_by_content(label, Some(field))
                || !self.rendered(label)
        })
    }

    fn line(&self, element: &ElementRef<'_>) -> usize {
        self.page.line(element)
    }
}

pub(crate) fn redirects(page: &Page) -> bool {
    page.elements().any(|element| match element.value().name() {
        "meta" => {
            attr(&element, "http-equiv").is_some_and(|kind| kind.eq_ignore_ascii_case("refresh"))
                && attr(&element, "content").is_some_and(|content| {
                    content.trim_start().starts_with('0')
                        && content.to_ascii_lowercase().contains("url")
                })
        }
        "noscript" => {
            parents(&element).any(|parent| parent.value().name() == "head")
                && element
                    .text()
                    .any(|text| text.to_ascii_lowercase().contains("http-equiv=\"refresh\""))
        }
        _ => false,
    })
}

fn silent(element: &ElementRef<'_>) -> bool {
    matches!(
        element.value().name(),
        "script" | "style" | "template" | "noscript"
    ) || attr(element, "aria-hidden").is_some_and(|value| value.eq_ignore_ascii_case("true"))
        || attr(element, "hidden").is_some()
        || (element.value().name() == "input"
            && attr(element, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("hidden")))
}

fn tag(element: &ElementRef<'_>) -> String {
    format!("<{}>", element.value().name())
}

fn role_attribute<'a>(element: &ElementRef<'a>) -> Option<&'a str> {
    filled(element, "role")
}

fn list_of(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

const HIDDEN_ROLE: &str = "aria-allowed-role ";

struct Check<'a, 'e, 'c> {
    facts: &'a Facts<'a>,
    emitter: &'e mut Emitter<'c>,
    firsts: BTreeMap<&'static str, Vec<First<'a>>>,
    visible_role: bool,
}

pub(crate) fn check_page(emitter: &mut Emitter<'_>, page: &Page) {
    let facts = Facts::gather(page);
    let mut check = Check {
        facts: &facts,
        emitter,
        firsts: BTreeMap::new(),
        visible_role: false,
    };
    for element in &facts.all {
        if element.value().attrs().next().is_some() {
            check.attributes(element);
        }
        check.element(element);
    }
    check.access_keys();
    check.repeated_ids();
    check.link_destinations();
    check.link_texts();
    if page.is_document() {
        check.document();
    }
    check.report_firsts();
}

impl<'a> Check<'a, '_, '_> {
    fn report(&mut self, rule: &str, element: &ElementRef<'_>, message: String) {
        self.emitter.at(rule, self.facts.page, element, message);
    }

    fn report_first(
        &mut self,
        rule: &'static str,
        element: &ElementRef<'a>,
        certain: bool,
        message: String,
    ) {
        self.firsts.entry(rule).or_default().push(First {
            place: Page::tag_index(element).unwrap_or_default(),
            element: *element,
            certain,
            message,
        });
    }

    fn report_firsts(&mut self) {
        for (rule, mut found) in std::mem::take(&mut self.firsts) {
            if rule == HIDDEN_ROLE && self.visible_role {
                continue;
            }
            found.sort_by_key(|first| first.place);
            let more = found.iter().skip(1).filter(|other| other.certain).count();
            if let Some(first) = found.into_iter().next().filter(|first| first.certain) {
                let message = if more == 0 {
                    first.message
                } else {
                    format!("{} ({more} more like it on this page)", first.message)
                };
                self.report(rule.trim_end(), &first.element, message);
            }
        }
    }

    fn attributes(&mut self, element: &ElementRef<'a>) {
        let mut any_aria = false;
        for (name, value) in element.value().attrs() {
            match name {
                "tabindex" => self.tab_order(element),
                "lang" | "xml:lang" => self.language(element, name, value),
                "autocomplete" => self.autocomplete(element, value),
                "role" => self.role(element, value),
                _ => any_aria |= name.starts_with("aria-"),
            }
        }
        if any_aria && self.facts.shown(element) {
            self.aria_names(element);
            self.aria_values(element);
            self.aria_support(element);
            self.aria_conditions(element);
            self.useless_name(element);
        }
        self.presentation_conflict(element);
        if attr(element, "aria-hidden") == Some("true") {
            self.hidden_focus(element);
        }
    }

    fn tab_order(&mut self, element: &ElementRef<'a>) {
        let Some(index) = aria::tab_index(element).filter(|index| *index > 0) else {
            return;
        };
        if self.facts.shown(element) {
            self.report(
                "tabindex",
                element,
                format!("{} has tabindex {index}, which moves it ahead of the rest of the page in the tab order", tag(element)),
            );
        }
    }

    fn language(&mut self, element: &ElementRef<'a>, name: &str, value: &str) {
        let html = element.value().name() == "html";
        let base = base_language(value);
        let blank = !value.is_empty() && value.trim().is_empty();
        if in_svg(element)
            || !(blank || (!base.is_empty() && !known_language(&base)))
            || (name != "lang"
                && attr(element, "lang").is_some_and(|lang| !known_language(&base_language(lang))))
            || (!html && (!has_own_text(element) || !self.facts.shown(element)))
        {
            return;
        }
        let rule = if html {
            "html-lang-valid"
        } else {
            "valid-lang"
        };
        self.report(
            rule,
            element,
            format!(
                "{name}=\"{value}\" on {} is not a known language",
                tag(element)
            ),
        );
    }

    fn autocomplete(&mut self, element: &ElementRef<'a>, value: &str) {
        let field = match element.value().name() {
            "textarea" | "select" => true,
            "input" => !matches!(
                input_type(element).as_str(),
                "submit" | "reset" | "button" | "hidden"
            ),
            _ => false,
        };
        let off = ["readonly", "disabled", "aria-readonly", "aria-disabled"]
            .iter()
            .any(|name| attr(element, name).is_some_and(|value| value != "false"));
        if field
            && !off
            && (role_attribute(element).is_none()
                || aria::tab_index(element).is_none_or(|index| index >= 0))
            && !valid_autocomplete(value)
            && self.facts.shown(element)
        {
            self.report(
                "autocomplete-valid",
                element,
                format!(
                    "autocomplete=\"{value}\" on {} is not a value browsers know",
                    tag(element)
                ),
            );
        }
    }

    fn role(&mut self, element: &ElementRef<'a>, value: &str) {
        let lower = value.to_ascii_lowercase();
        let tokens: Vec<&str> = lower.split_ascii_whitespace().collect();
        if tokens.is_empty() {
            return;
        }
        for role in &tokens {
            if aria::known_role(role) && !aria::role_fits(element, role) {
                let message = format!("role=\"{role}\" is not allowed on {}", tag(element));
                if self.facts.shown(element) {
                    self.visible_role = true;
                    self.report("aria-allowed-role", element, message);
                } else {
                    self.report_first(HIDDEN_ROLE, element, true, message);
                }
                break;
            }
        }
        if !self.facts.shown(element) {
            return;
        }
        let made_up = tokens
            .iter()
            .all(|role| !aria::known_role(role) && !aria::abstract_role(role));
        if made_up || tokens.iter().any(|role| aria::abstract_role(role)) {
            self.report(
                "aria-roles",
                element,
                format!("role=\"{value}\" on {} is not a role", tag(element)),
            );
            return;
        }
        if let Some(role) = tokens
            .iter()
            .find(|role| aria::known_role(role))
            .filter(|role| aria::deprecated_role(role))
        {
            self.report(
                "aria-deprecated-role",
                element,
                format!("role=\"{role}\" on {} is deprecated", tag(element)),
            );
        }
        self.required_name(element, value);
        let Some(role) = aria::explicit_role(element) else {
            return;
        };
        self.required_attributes(element, role);
        self.required_parent(element, role);
        self.required_children(element, role);
    }

    fn required_name(&mut self, element: &ElementRef<'a>, role: &str) {
        let (audit, by_content) = match role {
            "link" | "button" | "menuitem" => ("aria-command-name", true),
            "dialog" | "alertdialog" => ("aria-dialog-name", false),
            "combobox" | "listbox" | "searchbox" | "slider" | "spinbutton" | "textbox" => {
                ("aria-input-field-name", false)
            }
            "meter" => ("aria-meter-name", false),
            "progressbar" => ("aria-progressbar-name", false),
            "checkbox" | "menuitemcheckbox" | "menuitemradio" | "radio" | "switch" | "option" => {
                ("aria-toggle-field-name", true)
            }
            "tooltip" => ("aria-tooltip-name", true),
            "treeitem" => ("aria-treeitem-name", true),
            "img" | "graphics-symbol" if in_svg(element) || element.value().name() == "svg" => {
                ("svg-img-alt", false)
            }
            "graphics-document" if element.value().name() == "svg" => ("svg-img-alt", false),
            _ => return,
        };
        let drawing = audit == "svg-img-alt";
        if !drawing && (aria::has_own_naming(element) || in_svg(element)) {
            return;
        }
        if role == "combobox" && has_field_inside(element)
            || role == "listbox" && self.is_popup(element)
        {
            return;
        }
        let named = self.facts.named_by_itself(element)
            || (by_content && self.facts.named_by_content(element, None))
            || (drawing && has_drawing_title(element))
            || !self.facts.labels_of(element).is_empty();
        if named {
            return;
        }
        let message = if drawing {
            format!(
                "{} with role=\"{role}\" has no <title> or aria-label",
                tag(element)
            )
        } else {
            format!(
                "{} with role=\"{role}\" has no accessible name",
                tag(element)
            )
        };
        self.report(audit, element, message);
    }

    fn is_popup(&self, element: &ElementRef<'_>) -> bool {
        attr(element, "id").is_some_and(|id| {
            self.facts.all.iter().any(|other| {
                ["aria-controls", "aria-owns"].iter().any(|name| {
                    attr(other, name)
                        .is_some_and(|ids| ids.split_ascii_whitespace().any(|x| x == id))
                })
            })
        })
    }

    fn required_attributes(&mut self, element: &ElementRef<'a>, role: &aria::Role) {
        let value = |name: &str| filled(element, name);
        let excused = role.must.is_empty()
            || (role.name == "separator" && !focusable(element))
            || (role.name == "combobox" && value("aria-expanded") == Some("false"))
            || (role.name == "slider" && value("aria-valuetext").is_some());
        if excused {
            return;
        }
        let missing: Vec<String> = role
            .must
            .split(' ')
            .map(|name| format!("aria-{name}"))
            .filter(|name| filled(element, name).is_none() && !built_in(element, name))
            .collect();
        if missing.is_empty() {
            return;
        }
        self.report(
            "aria-required-attr",
            element,
            format!(
                "{} with role=\"{}\" needs {}",
                tag(element),
                role.name,
                missing.join(" and ")
            ),
        );
    }

    fn required_parent(&mut self, element: &ElementRef<'a>, role: &aria::Role) {
        if role.inside.is_empty() || self.is_owned(element) {
            return;
        }
        let mut wanted: Vec<&str> = role.inside.split(' ').collect();
        for parent in parents(element) {
            match meaning(&parent) {
                Meaning::Unclear => return,
                Meaning::Nothing => {}
                Meaning::Role(found) if matches!(found.name, "none" | "presentation") => {}
                Meaning::Role(found) if found.name == "group" && wanted.contains(&"group") => {
                    wanted.retain(|name| *name != "group");
                    if matches!(role.name, "listitem" | "treeitem") {
                        wanted.push(role.name);
                    }
                }
                Meaning::Role(found) if wanted.contains(&found.name) => return,
                Meaning::Role(_) => break,
            }
        }
        self.report(
            "aria-required-parent",
            element,
            format!(
                "{} with role=\"{}\" is not inside an element with role {}",
                tag(element),
                role.name,
                list_of(&role.inside.split(' ').collect::<Vec<_>>())
            ),
        );
    }

    fn is_owned(&self, element: &ElementRef<'_>) -> bool {
        !self.facts.owned.is_empty()
            && std::iter::once(*element)
                .chain(parents(element))
                .filter_map(|part| attr(&part, "id"))
                .any(|id| self.facts.owned.contains(id))
    }

    fn required_children(&mut self, element: &ElementRef<'a>, role: &aria::Role) {
        if role.owns.is_empty() || attr(element, "aria-owns").is_some() {
            return;
        }
        let busy = attr(element, "aria-busy").is_some_and(|busy| busy.eq_ignore_ascii_case("true"));
        let mut children = Children::default();
        self.collect_children(element, role, &mut children);
        if children.unclear {
            return;
        }
        let wanted = list_of(&role.owns.split(' ').collect::<Vec<_>>());
        if let Some(wrong) = children.wrong {
            self.report(
                "aria-required-children",
                element,
                format!(
                    "{} with role=\"{}\" may only contain children with role {wanted}, but {} on line {} is not one",
                    tag(element),
                    role.name,
                    tag(&wrong),
                    self.facts.line(&wrong)
                ),
            );
        } else if !children.fits && children.text && !busy {
            self.report(
                "aria-required-children",
                element,
                format!(
                    "{} with role=\"{}\" has content but no child with role {wanted}",
                    tag(element),
                    role.name
                ),
            );
        }
    }

    fn collect_children(
        &self,
        element: &ElementRef<'a>,
        role: &aria::Role,
        found: &mut Children<'a>,
    ) {
        for child in element.children() {
            if let Node::Text(text) = child.value() {
                found.text |= !text.trim().is_empty();
            }
            let Some(inside) = ElementRef::wrap(child) else {
                continue;
            };
            if silent(&inside) || attr(&inside, "inert").is_some() {
                continue;
            }
            if !self.facts.rendered(&inside) {
                found.unclear |= !matches!(meaning(&inside), Meaning::Role(role_of) if !has_word(role.owns, role_of.name));
                continue;
            }
            let reached = global_attribute(&inside).is_some() || focusable(&inside);
            let named = match meaning(&inside) {
                Meaning::Unclear => {
                    found.unclear = true;
                    return;
                }
                Meaning::Role(known) if !matches!(known.name, "none" | "presentation") => {
                    Some(known)
                }
                Meaning::Role(_) | Meaning::Nothing => None,
            };
            match named {
                Some(known)
                    if matches!(known.name, "group" | "rowgroup")
                        && has_word(role.owns, known.name) =>
                {
                    self.collect_children(&inside, role, found);
                }
                Some(known) if has_word(role.owns, known.name) => found.fits = true,
                Some(known) if has_word(known.inside, role.name) => {}
                None if !reached => self.collect_children(&inside, role, found),
                _ => found.wrong = found.wrong.or(Some(inside)),
            }
        }
    }

    fn aria_names(&mut self, element: &ElementRef<'a>) {
        for (name, _) in element.value().attrs() {
            if name.starts_with("aria-") && !aria::known_attribute(name) {
                self.report(
                    "aria-valid-attr",
                    element,
                    format!("{name} on {} is not an ARIA attribute", tag(element)),
                );
                return;
            }
        }
    }

    fn aria_values(&mut self, element: &ElementRef<'a>) {
        for (name, value) in element.value().attrs() {
            let Some(known) = aria::attribute(name) else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            let wrong = match known.value {
                Value::Id | Value::Ids => {
                    !self.facts.refers(value) && points_somewhere(element, name)
                }
                _ => name != "aria-current" && !accepts(known.value, value),
            };
            if wrong {
                let problem = if matches!(known.value, Value::Id | Value::Ids) {
                    "refers to an id that is not on the page"
                } else {
                    "is not a value it accepts"
                };
                self.report(
                    "aria-valid-attr-value",
                    element,
                    format!("{name}=\"{value}\" on {} {problem}", tag(element)),
                );
                return;
            }
        }
    }

    fn aria_support(&mut self, element: &ElementRef<'a>) {
        let role = match meaning(element) {
            Meaning::Unclear => return,
            Meaning::Role(role) => Some(role),
            Meaning::Nothing => None,
        };
        if role.is_none()
            && (in_svg(element) || !aria::known_element(element))
            && !focusable(element)
        {
            return;
        }
        let no_globals = role.is_none()
            && attr(element, "role").is_none()
            && matches!(element.value().name(), "br" | "wbr" | "picture");
        for (name, value) in element.value().attrs() {
            let Some(known) = aria::attribute(name) else {
                continue;
            };
            let short = name.strip_prefix("aria-").unwrap_or(name);
            let supported = (known.global && !no_globals)
                || role.is_some_and(|role| role.takes(short))
                || (name == "aria-required" && value == "false")
                || (name == "aria-multiline" && value == "false");
            if !supported {
                let who = role.map_or_else(
                    || format!("{} without a role", tag(element)),
                    |role| format!("{} with role {}", tag(element), role.name),
                );
                self.report(
                    "aria-allowed-attr",
                    element,
                    format!("{name} is not supported on {who}"),
                );
                return;
            }
        }
        let upper = element.value().attrs().find(|(name, value)| {
            matches!(*name, "aria-pressed" | "aria-checked" | "aria-busy")
                && matches!(value.to_ascii_lowercase().as_str(), "true" | "mixed")
                && value.bytes().any(|byte| byte.is_ascii_uppercase())
        });
        if let Some((name, value)) = upper {
            self.report(
                "aria-allowed-attr",
                element,
                format!("{name}=\"{value}\" on {} must be lower case", tag(element)),
            );
        }
    }

    fn aria_conditions(&mut self, element: &ElementRef<'a>) {
        let native_box = element.value().name() == "input"
            && matches!(input_type(element).as_str(), "checkbox" | "radio")
            && role_attribute(element).is_none();
        if native_box && let Some(said) = filled(element, "aria-checked") {
            let checked = attr(element, "checked").is_some();
            let said = said.to_ascii_lowercase();
            let mixed = said == "mixed" && input_type(element) == "checkbox";
            if mixed || (said == "true") != checked {
                self.report(
                    "aria-conditional-attr",
                    element,
                    format!(
                        "aria-checked=\"{said}\" contradicts the checked state of the native {}",
                        tag(element)
                    ),
                );
            }
            return;
        }
        if !matches!(meaning(element), Meaning::Role(role) if role.name == "row") {
            return;
        }
        let Some(name) = [
            "aria-posinset",
            "aria-setsize",
            "aria-expanded",
            "aria-level",
        ]
        .into_iter()
        .find(|name| attr(element, name).is_some()) else {
            return;
        };
        let owner = parents(element).find(|parent| {
            attr(parent, "role").map_or_else(
                || parent.value().name() == "table",
                |role| {
                    role.split_ascii_whitespace()
                        .any(|role| matches!(role, "treegrid" | "table" | "grid"))
                },
            )
        });
        let owner = owner.map(|owner| meaning(&owner));
        if let Some(Meaning::Role(role)) = owner
            && role.name != "treegrid"
        {
            self.report(
                "aria-conditional-attr",
                element,
                format!("{name} on a row is only supported inside a treegrid"),
            );
        }
    }

    fn useless_name(&mut self, element: &ElementRef<'a>) {
        if filled(element, "aria-label").is_none()
            || filled(element, "aria-labelledby").is_some()
            || self.facts.named_by_content(element, None)
        {
            return;
        }
        let known = role_attribute(element).and_then(|role| {
            role.split_ascii_whitespace()
                .find_map(|role| aria::role_named(&role.to_ascii_lowercase()))
        });
        let forbidden = known.map_or_else(
            || {
                !role_attribute(element).is_some_and(|role| role.contains("doc-"))
                    && aria::takes_no_name(element)
                    && !parents(element).any(|parent| {
                        !matches!(meaning(&parent), Meaning::Role(role) if !role.widget)
                            && !matches!(meaning(&parent), Meaning::Nothing)
                    })
            },
            |role| role.nameless,
        );
        if forbidden {
            let who = known.map_or_else(
                || format!("{} without a role", tag(element)),
                |role| format!("{} with role=\"{}\"", tag(element), role.name),
            );
            self.report(
                "aria-prohibited-attr",
                element,
                format!("aria-label has no effect on {who}"),
            );
        }
    }

    fn presentation_conflict(&mut self, element: &ElementRef<'a>) {
        let name = element.value().name();
        let role = attr(element, "role");
        let decorative = name == "img" && attr(element, "alt") == Some("");
        if !(decorative || matches!(role, Some("none" | "presentation"))) {
            return;
        }
        let means_something = match aria::native_meaning(element) {
            Meaning::Role(_) => true,
            Meaning::Unclear => return,
            Meaning::Nothing => matches!(
                name,
                "audio"
                    | "canvas"
                    | "dl"
                    | "embed"
                    | "iframe"
                    | "label"
                    | "object"
                    | "svg"
                    | "video"
            ),
        };
        let reason = global_attribute(element)
            .map(|name| format!("has {name}"))
            .or_else(|| focusable(element).then(|| "can be focused".to_owned()));
        if let Some(reason) = reason.filter(|_| means_something && self.facts.shown(element)) {
            let how = if decorative { "alt=\"\"" } else { "its role" };
            self.report(
                "presentation-role-conflict",
                element,
                format!(
                    "{} is marked as decorative by {how} but {reason}",
                    tag(element)
                ),
            );
        }
    }

    fn hidden_focus(&mut self, element: &ElementRef<'a>) {
        if element.value().name() == "body" {
            self.report(
                "aria-hidden-body",
                element,
                "aria-hidden=\"true\" on <body> hides the whole page from screen readers"
                    .to_owned(),
            );
            return;
        }
        if parents(element).any(|parent| attr(&parent, "aria-hidden") == Some("true"))
            || !self.facts.rendered(element)
        {
            return;
        }
        let inside = element
            .descendants()
            .filter_map(ElementRef::wrap)
            .find(|inside| tabbable(inside) && self.facts.rendered(inside));
        let Some(inside) = inside else {
            return;
        };
        if self.modal_open() || self.collapsed(&inside) {
            return;
        }
        let message = if inside == *element {
            format!(
                "{} is aria-hidden but still takes keyboard focus",
                tag(element)
            )
        } else {
            format!(
                "{} is aria-hidden but {} on line {} inside it takes keyboard focus",
                tag(element),
                tag(&inside),
                self.facts.line(&inside)
            )
        };
        self.report("aria-hidden-focus", element, message);
    }

    fn collapsed(&self, element: &ElementRef<'_>) -> bool {
        ["width", "height"].iter().any(|side| {
            self.facts
                .page
                .styles
                .values(element, side)
                .iter()
                .any(|value| matches!(value.as_str(), "0" | "0px"))
        }) || attr(element, "onfocus").is_some()
    }

    fn modal_open(&self) -> bool {
        self.facts.all.iter().any(|element| {
            (element.value().name() == "dialog"
                || attr(element, "role") == Some("dialog")
                || attr(element, "aria-modal") == Some("true"))
                && (self.facts.rendered(element) || !self.facts.sheets_known)
        }) || self.covered()
    }

    fn covered(&self) -> bool {
        let styles = &self.facts.page.styles;
        if !(styles.mentions("100%") || styles.mentions("100vh")) {
            return false;
        }
        let set = |element: &ElementRef<'_>, property: &str, wanted: &[&str]| {
            styles
                .values(element, property)
                .iter()
                .any(|value| wanted.iter().any(|start| value.starts_with(start)))
        };
        let tall = |element: &ElementRef<'_>| set(element, "height", &["100%", "100vh", "100dvh"]);
        self.facts.all.iter().any(|element| {
            set(element, "position", &["absolute", "fixed"])
                && tall(element)
                && set(element, "width", &["100%", "100vw"])
                && self.facts.rendered(element)
                && (set(element, "position", &["fixed"])
                    || parents(element)
                        .filter(|parent| {
                            set(
                                parent,
                                "position",
                                &["relative", "absolute", "sticky", "fixed"],
                            )
                        })
                        .all(|parent| tall(&parent)))
        })
    }

    fn element(&mut self, element: &ElementRef<'a>) {
        if in_svg(element) {
            return;
        }
        match element.value().name() {
            "button" => self.button(element),
            "a" => {
                self.link(element);
                self.crawlable(element);
            }
            "input" => self.input(element),
            "textarea" => self.field(element, "label"),
            "select" => self.field(element, "select-name"),
            "iframe" | "frame" => self.frame(element),
            "object" => self.object(element),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.heading_text(element),
            "ul" | "ol" => self.list(element),
            "dl" => self.definition_list(element),
            "li" | "dt" | "dd" => self.list_item(element),
            "img" => self.repeated_alt(element),
            "video" => self.video(element),
            "table" => self.table(element),
            "meta" => self.refresh(element),
            _ if attr(element, "role") == Some("heading") => self.heading_text(element),
            _ => {}
        }
    }

    fn button(&mut self, element: &ElementRef<'a>) {
        if !decorative_role(element)
            && self.facts.unnamed(element)
            && !self.facts.labelled(element)
            && self.facts.shown(element)
        {
            self.report(
                "button-name",
                element,
                "<button> has no text, aria-label or title".to_owned(),
            );
        }
    }

    fn link(&mut self, element: &ElementRef<'a>) {
        if attr(element, "href").is_some()
            && !decorative_role(element)
            && self.facts.unnamed(element)
            && self.facts.shown(element)
        {
            self.report(
                "link-name",
                element,
                "<a> has no text, no image with alt text and no aria-label".to_owned(),
            );
        }
    }

    fn crawlable(&mut self, element: &ElementRef<'a>) {
        let raw: String = attr(element, "href")
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        if role_attribute(element).is_some()
            || raw.starts_with("mailto:")
            || (raw.is_empty() && filled(element, "id").is_some())
        {
            return;
        }
        let problem = if raw.starts_with("file:") {
            format!("{raw} is a file on one computer, not a URL")
        } else if filled(element, "name").is_some() {
            return;
        } else if attr(element, "href").is_none() {
            let promises = [
                "target",
                "download",
                "ping",
                "rel",
                "hreflang",
                "type",
                "referrerpolicy",
                "onclick",
            ]
            .into_iter()
            .find(|name| attr(element, name).is_some());
            let Some(name) = promises else {
                return;
            };
            format!("it has {name} but no href")
        } else if ["javascript:void0", "javascript:void(0"]
            .iter()
            .any(|void| raw.contains(void))
        {
            format!("{raw} leads nowhere")
        } else if resolved(self.facts.page, &raw).is_none() {
            format!("{raw} is not a valid URL")
        } else {
            return;
        };
        self.report(
            "crawlable-anchors",
            element,
            format!("Crawlers cannot follow this <a>: {problem}"),
        );
    }

    fn input(&mut self, element: &ElementRef<'a>) {
        let kind = input_type(element);
        let (rule, problem) = match kind.as_str() {
            "button" if filled(element, "value").is_none() => {
                ("input-button-name", "has no value, title or aria-label")
            }
            "submit" | "reset"
                if attr(element, "value").is_some_and(|value| value.trim().is_empty()) =>
            {
                ("input-button-name", "has an empty value")
            }
            "image" if filled(element, "alt").is_none() => (
                "input-image-alt",
                "has no alt attribute, title or aria-label",
            ),
            "hidden" | "button" | "submit" | "reset" | "image" => return,
            _ => return self.field(element, "label"),
        };
        if !self.facts.named_by_itself(element)
            && self.facts.labels_of(element).is_empty()
            && !decorative_role(element)
            && self.facts.shown(element)
        {
            self.report(rule, element, format!("<input type=\"{kind}\"> {problem}"));
        }
    }

    fn field(&mut self, element: &ElementRef<'a>, rule: &str) {
        let many = self.many_labels(element);
        if self.facts.named_by_itself(element)
            || (rule == "label" && filled(element, "placeholder").is_some())
            || decorative_role(element)
            || (many || self.facts.labelled(element))
            || !self.facts.shown(element)
        {
            return;
        }
        self.report(
            rule,
            element,
            format!("{} has no <label>, aria-label or title", tag(element)),
        );
    }

    fn many_labels(&mut self, element: &ElementRef<'a>) -> bool {
        let labels = self.facts.labels_of(element);
        let [first, .., last] = labels.as_slice() else {
            return false;
        };
        if attr(element, "aria-labelledby").is_none() {
            let certain =
                self.facts.shown(element) && labels.iter().all(|label| self.facts.rendered(label));
            self.report_first(
                "form-field-multiple-labels",
                element,
                certain,
                format!(
                    "{} has {} labels, on lines {} and {}",
                    tag(element),
                    labels.len(),
                    self.facts.line(first),
                    self.facts.line(last)
                ),
            );
        }
        true
    }

    fn frame(&mut self, element: &ElementRef<'a>) {
        if !self.facts.named_by_itself(element)
            && !decorative_role(element)
            && aria::tab_index(element).is_none_or(|index| index >= 0)
            && self.facts.shown(element)
        {
            self.report(
                "frame-title",
                element,
                format!("{} has no title", tag(element)),
            );
        }
    }

    fn object(&mut self, element: &ElementRef<'a>) {
        if attr(element, "data").is_some()
            && element.children().next().is_none()
            && !self.facts.named_by_itself(element)
            && !decorative_role(element)
            && self.facts.shown(element)
        {
            self.report(
                "object-alt",
                element,
                "<object> has no title or aria-label".to_owned(),
            );
        }
    }

    fn heading_text(&mut self, element: &ElementRef<'a>) {
        if role_attribute(element).is_none_or(|role| role == "heading")
            && self.facts.unnamed(element)
            && self.facts.shown(element)
        {
            self.report(
                "empty-heading",
                element,
                format!("{} has no text", tag(element)),
            );
        }
    }

    fn list(&mut self, element: &ElementRef<'a>) {
        if role_attribute(element).is_some() {
            return;
        }
        let mut problem = None;
        for child in element.children() {
            if matches!(child.value(), Node::Text(text) if !text.trim().is_empty()) {
                problem = Some("text".to_owned());
                break;
            }
            let Some(inside) = ElementRef::wrap(child) else {
                continue;
            };
            let item = role_attribute(&inside)
                .map_or_else(|| inside.value().name() == "li", |role| role == "listitem");
            if !item && !silent(&inside) && self.facts.shown(&inside) {
                problem = Some(format!(
                    "{} on line {}",
                    tag(&inside),
                    self.facts.line(&inside)
                ));
                break;
            }
        }
        if let Some(problem) = problem.filter(|_| self.facts.shown(element)) {
            self.report(
                "list",
                element,
                format!(
                    "{} directly contains {problem}, not only <li>",
                    tag(element)
                ),
            );
        }
    }

    fn definition_list(&mut self, element: &ElementRef<'a>) {
        if role_attribute(element).is_some() {
            return;
        }
        let problem = misplaced_terms(element).or_else(|| self.stranger_in(element));
        if let Some(problem) = problem.filter(|_| self.facts.shown(element)) {
            self.report("definition-list", element, format!("<dl> {problem}"));
        }
    }

    fn stranger_in(&self, list: &ElementRef<'a>) -> Option<String> {
        let mut inside: Vec<_> = Vec::new();
        for child in list.children() {
            let grouped = ElementRef::wrap(child)
                .filter(|group| group.value().name() == "div" && role_attribute(group).is_none());
            match grouped {
                Some(group) => inside.extend(group.children()),
                None => inside.push(child),
            }
        }
        inside.into_iter().find_map(|child| {
            if matches!(child.value(), Node::Text(text) if !text.trim().is_empty()) {
                return Some("directly contains text".to_owned());
            }
            let child = ElementRef::wrap(child)?;
            let fits = role_attribute(&child).map_or_else(
                || matches!(child.value().name(), "dt" | "dd" | "li"),
                |role| matches!(role, "term" | "definition" | "listitem"),
            );
            (!fits && !silent(&child) && self.facts.shown(&child)).then(|| {
                format!(
                    "directly contains {} on line {}",
                    tag(&child),
                    self.facts.line(&child)
                )
            })
        })
    }

    fn list_item(&mut self, element: &ElementRef<'a>) {
        if role_attribute(element).is_some() {
            return;
        }
        let item = element.value().name() == "li";
        let mut around = parents(element);
        let Some(parent) = around.next() else {
            return;
        };
        let plain = |role: &str| matches!(role, "none" | "presentation" | "list");
        let fine = if item {
            role_attribute(&parent).map_or_else(
                || matches!(parent.value().name(), "ul" | "ol" | "menu"),
                plain,
            )
        } else {
            let group = parent.value().name() == "div"
                && role_attribute(&parent)
                    .is_none_or(|role| matches!(role, "none" | "presentation"));
            let list = if group { around.next() } else { Some(parent) };
            list.is_some_and(|list| {
                list.value().name() == "dl" && role_attribute(&list).is_none_or(plain)
            })
        };
        if !fine && self.facts.shown(element) {
            let (rule, wanted) = if item {
                ("listitem", "a <ul>, <ol> or <menu>")
            } else {
                ("dlitem", "a <dl>")
            };
            self.report(
                rule,
                element,
                format!(
                    "{} is inside {}, not directly inside {wanted}",
                    tag(element),
                    tag(&parent)
                ),
            );
        }
    }

    fn repeated_alt(&mut self, element: &ElementRef<'a>) {
        let Some(alt) = filled(element, "alt") else {
            return;
        };
        if role_attribute(element).is_some()
            || attr(element, "aria-label").is_some()
            || attr(element, "aria-labelledby").is_some()
        {
            return;
        }
        let holder = parents(element).find(|parent| {
            matches!(parent.value().name(), "button" | "p" | "li" | "td" | "th")
                || attr(parent, "role") == Some("button")
                || (parent.value().name() == "a" && attr(parent, "href").is_some())
        });
        let Some(holder) = holder else {
            return;
        };
        let mut seen = String::new();
        self.visible_text(&holder, &mut seen);
        if clean(&seen).to_lowercase() == clean(alt).to_lowercase() && self.facts.shown(element) {
            self.report(
                "image-redundant-alt",
                element,
                format!("alt=\"{alt}\" repeats the text next to the image"),
            );
        }
    }

    fn visible_text(&self, element: &ElementRef<'a>, out: &mut String) {
        for child in element.children() {
            if let Node::Text(text) = child.value() {
                out.push_str(text);
            } else if let Some(inside) = ElementRef::wrap(child)
                && !silent(&inside)
                && self.facts.rendered(&inside)
            {
                self.visible_text(&inside, out);
            }
        }
    }

    fn video(&mut self, element: &ElementRef<'a>) {
        let captioned = element
            .descendants()
            .filter_map(ElementRef::wrap)
            .any(|track| {
                track.value().name() == "track"
                    && attr(&track, "kind")
                        .is_some_and(|kind| kind.eq_ignore_ascii_case("captions"))
            });
        if !captioned {
            let certain = self.facts.shown(element);
            self.report_first(
                "video-caption",
                element,
                certain,
                "<video> has no <track kind=\"captions\">".to_owned(),
            );
        }
    }

    fn table(&mut self, element: &ElementRef<'a>) {
        let rows = rows_of(element);
        let caption = element
            .children()
            .filter_map(ElementRef::wrap)
            .find(|child| child.value().name() == "caption");
        if let Some(caption) = caption
            && let Some(summary) = filled(element, "summary")
        {
            let text: String = caption.text().collect();
            if clean(&text).to_lowercase() == clean(summary).to_lowercase()
                && self.facts.shown(element)
            {
                self.report(
                    "table-duplicate-name",
                    element,
                    "The summary of this <table> repeats its <caption>".to_owned(),
                );
            }
        }
        if role_attribute(element).is_some() {
            return;
        }
        self.header_references(element, &rows);
        if let Some(header) = lonely_header(&rows, self.scripted()) {
            let certain = self.facts.shown(element);
            let message = format!(
                "The header cell on line {} has no data cell below or beside it",
                self.facts.line(&header)
            );
            self.report_first("th-has-data-cells", element, certain, message);
        }
    }

    fn scripted(&self) -> bool {
        self.facts
            .all
            .iter()
            .any(|element| element.value().name() == "script")
    }

    fn header_references(&mut self, table: &ElementRef<'a>, rows: &[Vec<ElementRef<'a>>]) {
        let cells: Vec<&ElementRef<'a>> = rows.iter().flatten().collect();
        let problem = cells.iter().find_map(|cell| {
            let headers = filled(cell, "headers")?;
            headers.split_ascii_whitespace().find_map(|id| {
                if attr(cell, "id") == Some(id) {
                    return Some((*cell, format!("refers to its own id \"{id}\"")));
                }
                let target = cells.iter().find(|cell| attr(cell, "id") == Some(id));
                match target {
                    None => Some((
                        *cell,
                        format!("refers to \"{id}\", which is not a cell of this table"),
                    )),
                    Some(target)
                        if target.value().name() == "td" && role_attribute(target).is_none() =>
                    {
                        Some((
                            *cell,
                            format!("refers to \"{id}\", which is not a header cell"),
                        ))
                    }
                    Some(_) => None,
                }
            })
        });
        if let Some((cell, problem)) = problem
            && self.facts.shown(cell)
            && self.facts.shown(table)
        {
            self.report(
                "td-headers-attr",
                table,
                format!(
                    "headers on {} on line {} {problem}",
                    tag(cell),
                    self.facts.line(cell)
                ),
            );
        }
    }

    fn refresh(&mut self, element: &ElementRef<'a>) {
        if attr(element, "http-equiv") != Some("refresh") {
            return;
        }
        let Some(content) = attr(element, "content") else {
            return;
        };
        let first = content
            .trim()
            .split(|c: char| matches!(c, ';' | ',') || c.is_whitespace())
            .next()
            .unwrap_or_default();
        if first
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
            && first
                .parse::<f64>()
                .is_ok_and(|delay| (1.0..=72000.0).contains(&delay))
        {
            self.report(
                "meta-refresh",
                element,
                format!("The page refreshes by itself after {first} seconds"),
            );
        }
    }

    fn access_keys(&mut self) {
        let mut seen: HashMap<String, Vec<ElementRef<'a>>> = HashMap::new();
        for element in &self.facts.all {
            if let Some(key) = attr(element, "accesskey").filter(|key| !key.is_empty()) {
                seen.entry(key.to_uppercase()).or_default().push(*element);
            }
        }
        for users in seen.values_mut().filter(|users| users.len() > 1) {
            users.retain(|user| self.facts.rendered(user));
            if let [first, second, ..] = users.as_slice() {
                self.report(
                    "accesskeys",
                    first,
                    format!(
                        "accesskey=\"{}\" is also used by {} on line {}",
                        attr(first, "accesskey").unwrap_or_default(),
                        tag(second),
                        self.facts.line(second)
                    ),
                );
            }
        }
    }

    fn repeated_ids(&mut self) {
        let facts = self.facts;
        let repeated: Vec<(&str, &Vec<ElementRef<'a>>)> = facts
            .ids
            .iter()
            .filter(|(_, users)| users.len() > 1)
            .map(|(id, users)| (*id, users))
            .collect();
        if repeated.is_empty() {
            return;
        }
        let mut referred: HashSet<&str> = facts.labels.keys().copied().collect();
        for element in &facts.all {
            for (name, value) in element.value().attrs() {
                if REFERENCES.contains(&name) {
                    referred.extend(value.split_ascii_whitespace());
                }
            }
        }
        for (id, users) in repeated {
            if let [first, second, ..] = users.as_slice()
                && referred.contains(id)
            {
                self.report_first(
                    "duplicate-id-aria",
                    first,
                    true,
                    format!(
                        "id=\"{id}\" is also on {} on line {}, but a label or aria attribute refers to it",
                        tag(second),
                        facts.line(second)
                    ),
                );
            }
        }
    }

    fn link_destinations(&mut self) {
        if self
            .facts
            .all
            .iter()
            .any(|element| element.value().name() == "base")
        {
            return;
        }
        let mut order: Vec<NamedLinks<'a>> = Vec::new();
        let mut places: HashMap<String, usize> = HashMap::new();
        for element in &self.facts.all {
            let link = matches!(element.value().name(), "a" | "area") && !in_svg(element);
            let Some(href) = attr(element, "href").filter(|_| link) else {
                continue;
            };
            if role_attribute(element).is_some_and(|role| role != "link")
                || hidden_from_readers(element)
            {
                continue;
            }
            let Some(name) = self.link_name(element) else {
                break;
            };
            let name = spoken(&name);
            if name.is_empty() {
                continue;
            }
            let place = *places.entry(name.clone()).or_insert_with(|| {
                order.push(NamedLinks {
                    name,
                    links: Vec::new(),
                });
                order.len() - 1
            });
            if let Some(group) = order.get_mut(place) {
                group.links.push((*element, href));
            }
        }
        for group in order {
            if group.links.len() > 1 {
                self.conflicting_links(&group);
            }
        }
    }

    fn conflicting_links(&mut self, group: &NamedLinks<'a>) {
        let one_text = group.links.windows(2).all(|pair| match pair {
            [(_, one), (_, other)] => one == other,
            _ => true,
        });
        if one_text {
            return;
        }
        let page = self.facts.page;
        let links: Vec<(ElementRef<'a>, Destination, bool)> = group
            .links
            .iter()
            .map(|(link, href)| {
                (
                    *link,
                    Destination::of(page, href),
                    self.facts.rendered(link),
                )
            })
            .collect();
        let Some((first, target, rendered)) = links.first() else {
            return;
        };
        let others = || links.iter().filter(|(_, other, _)| !other.is_same(target));
        let surely = others().find(|(_, _, rendered)| *rendered);
        let Some((other, _, _)) = surely.or_else(|| others().next()) else {
            return;
        };
        self.report_first(
            "identical-links-same-purpose",
            first,
            *rendered && surely.is_some(),
            format!(
                "The link \"{}\" on line {} has the same text but goes somewhere else",
                group.name,
                self.facts.line(other)
            ),
        );
    }

    fn link_name(&self, element: &ElementRef<'a>) -> Option<String> {
        if let Some(ids) = filled(element, "aria-labelledby") {
            let mut text = String::new();
            for id in ids.split_ascii_whitespace() {
                match self.facts.ids.get(id).map(Vec::as_slice) {
                    Some([target]) => {
                        text.push_str(&self.text_of(target)?);
                        text.push(' ');
                    }
                    Some(_) => return None,
                    None => {}
                }
            }
            if !text.trim().is_empty() {
                return Some(text);
            }
        }
        if let Some(label) = filled(element, "aria-label") {
            return Some(label.to_owned());
        }
        let own = if element.value().name() == "area" {
            attr(element, "alt").unwrap_or_default().to_owned()
        } else {
            self.text_of(element)?
        };
        Some(if own.trim().is_empty() {
            attr(element, "title").unwrap_or_default().to_owned()
        } else {
            own
        })
    }

    fn text_of(&self, element: &ElementRef<'a>) -> Option<String> {
        let mut out = String::new();
        for child in element.children() {
            if let Node::Text(text) = child.value() {
                out.push_str(text);
                continue;
            }
            let Some(inside) = ElementRef::wrap(child) else {
                continue;
            };
            if silent(&inside) {
                continue;
            }
            if attr(&inside, "aria-labelledby").is_some() {
                return None;
            }
            let block = !has_word(INLINE, inside.value().name());
            if block {
                out.push(' ');
            }
            out.push_str(&self.name_inside(&inside)?);
            if block {
                out.push(' ');
            }
        }
        Some(out)
    }

    fn name_inside(&self, element: &ElementRef<'a>) -> Option<String> {
        if let Some(label) = filled(element, "aria-label") {
            return Some(label.to_owned());
        }
        let text = match element.value().name() {
            "img" => attr(element, "alt").unwrap_or_default().to_owned(),
            "br" | "hr" => " ".to_owned(),
            "svg" => {
                if has_drawing_title(element) {
                    return None;
                }
                String::new()
            }
            "input" | "select" | "textarea" | "object" | "video" | "audio" | "canvas"
            | "iframe" | "embed" | "math" | "table" | "figure" | "fieldset" => return None,
            name if name.contains('-') => return None,
            _ => self.text_of(element)?,
        };
        Some(
            if text.trim().is_empty() && element.value().name() != "br" {
                attr(element, "title").map_or(text, str::to_owned)
            } else {
                text
            },
        )
    }

    fn link_texts(&mut self) {
        let languages: Vec<ElementRef<'a>> = self
            .facts
            .all
            .iter()
            .filter(|element| attr(element, "lang").is_some())
            .copied()
            .collect();
        let html = self.facts.page.document.root_element();
        let root = attr(&html, "lang").map(|_| html);
        for element in &self.facts.all {
            if element.value().name() != "a" || in_svg(element) {
                continue;
            }
            let Some(href) = attr(element, "href") else {
                continue;
            };
            let mut text = String::new();
            if !plain_text(element, &mut text) {
                continue;
            }
            let text = clean(&text);
            if text.is_empty() || text.chars().count() > 2000 {
                continue;
            }
            let web_address = !text.contains(' ')
                && ["http://", "https://"].iter().any(|scheme| {
                    text.get(..scheme.len())
                        .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
                })
                && Url::parse(&text).is_ok();
            let lower = text.to_lowercase();
            if !web_address
                && !VAGUE
                    .iter()
                    .any(|(_, words)| words.contains(&lower.as_str()))
            {
                continue;
            }
            let language = nearest_language(element, root, &languages);
            let vague = VAGUE.iter().any(|(code, words)| {
                language.as_deref().is_none_or(|language| language == *code)
                    && words.contains(&lower.as_str())
            });
            if !(web_address || vague)
                || attr(element, "rel").is_some_and(|rel| rel.contains("nofollow"))
                || self.stays_here(href)
                || self.skipped_while_offscreen(element)
            {
                continue;
            }
            let message = if web_address {
                format!("The text of this link is a bare URL: {text}")
            } else {
                format!("The link text \"{text}\" does not say where the link goes")
            };
            self.report("link-text", element, message);
        }
    }

    fn skipped_while_offscreen(&self, element: &ElementRef<'a>) -> bool {
        let styles = &self.facts.page.styles;
        styles.mentions("content-visibility")
            && std::iter::once(*element)
                .chain(parents(element))
                .any(|part| !styles.values(&part, "content-visibility").is_empty())
    }

    fn stays_here(&self, href: &str) -> bool {
        let href = href.trim();
        let lower = href.to_ascii_lowercase();
        if href.is_empty()
            || href.starts_with('#')
            || href.starts_with('?')
            || lower.starts_with("javascript:")
            || lower.starts_with("mailto:")
        {
            return true;
        }
        let path = href.split(['#', '?']).next().unwrap_or_default();
        let file = self
            .facts
            .page
            .display
            .rsplit('/')
            .next()
            .unwrap_or_default();
        let own = path.trim_start_matches("./");
        own == file
            || (file.starts_with("index.") && matches!(path, "." | "./" | "/"))
            || (path.starts_with('/') && self.facts.page.display.ends_with(path))
    }

    fn document(&mut self) {
        let html = self.facts.page.document.root_element();
        let filled_later = self.filled_by_script();
        self.doctype();
        self.charset(&html);
        self.head(filled_later);
        if let (Some(lang), Some(xml)) = (attr(&html, "lang"), attr(&html, "xml:lang")) {
            let (one, other) = (base_language(lang), base_language(xml));
            if one != other && known_language(&one) && known_language(&other) {
                self.report(
                    "html-xml-lang-mismatch",
                    &html,
                    format!(
                        "lang=\"{lang}\" and xml:lang=\"{xml}\" on <html> name different languages"
                    ),
                );
            }
        }
        if filled_later || attr(&html, "aria-hidden").is_some() {
            return;
        }
        self.headings();
        self.landmarks(&html);
    }

    fn filled_by_script(&self) -> bool {
        self.scripted()
            && self.facts.all.iter().any(|element| {
                let mount = element.value().name() == "body"
                    || attr(element, "id").is_some_and(|id| {
                        matches!(
                            id,
                            "root" | "app" | "__next" | "__nuxt" | "svelte" | "main" | "app-root"
                        )
                    })
                    || element.value().name().contains('-');
                mount && !self.facts.named_by_content(element, None)
            })
    }

    fn doctype(&mut self) {
        let document = &self.facts.page.document;
        let standard = document.quirks_mode == scraper::Html::new_document().quirks_mode;
        if standard {
            return;
        }
        let given = document
            .tree
            .root()
            .children()
            .any(|node| node.value().is_doctype());
        let message = if given {
            "This doctype puts browsers in quirks mode; use <!doctype html>"
        } else {
            "The page has no <!doctype html>, so browsers use quirks mode"
        };
        self.emitter.emit("doctype", 1, message.to_owned());
    }

    fn charset(&mut self, html: &ElementRef<'a>) {
        let page = self.facts.page;
        if page.source.starts_with('\u{feff}') {
            return;
        }
        let declared = self
            .facts
            .all
            .iter()
            .filter(|element| element.value().name() == "meta")
            .filter(|meta| names_charset(meta))
            .find_map(|meta| page.tag(meta))
            .map(|tag| {
                page.source
                    .get(..tag.span.end)
                    .map_or(usize::MAX, |start| start.encode_utf16().count())
            });
        let message = match declared {
            Some(end) if end <= 1024 => return,
            Some(_) => "The charset is declared after the first 1024 bytes of the page",
            None => "The page has no <meta charset=\"utf-8\">",
        };
        self.report("charset", html, message.to_owned());
    }

    fn head(&mut self, filled_later: bool) {
        let head: Vec<ElementRef<'a>> = self
            .facts
            .all
            .iter()
            .find(|element| element.value().name() == "head")
            .map_or_default(|head| {
                head.descendants()
                    .filter_map(ElementRef::wrap)
                    .filter(|element| matches!(element.value().name(), "meta" | "link"))
                    .collect()
            });
        let described = head
            .iter()
            .find(|meta| meta_name(meta) == "description")
            .map(|meta| filled(meta, "content").is_some());
        if described != Some(true) && !filled_later {
            let message = if described.is_some() {
                "The <meta name=\"description\"> is empty"
            } else {
                "The page has no <meta name=\"description\">"
            };
            let page = self.facts.page;
            let place = page
                .named("head")
                .next()
                .unwrap_or_else(|| page.document.root_element());
            self.report("meta-description", &place, message.to_owned());
        }
        self.crawlers(&head);
        self.language_links(&head);
        self.canonical(&head);
    }

    fn crawlers(&mut self, head: &[ElementRef<'a>]) {
        let blocks = |meta: &ElementRef<'_>| {
            attr(meta, "content").is_some_and(|content| {
                content.split(',').any(|word| {
                    matches!(
                        word.trim().to_ascii_lowercase().as_str(),
                        "noindex" | "none"
                    )
                })
            })
        };
        let first = |name: &str| head.iter().find(|meta| meta_name(meta) == name);
        let Some(robots) = first("robots").filter(|meta| blocks(meta)) else {
            return;
        };
        let every_bot = ["googlebot", "bingbot", "duckduckbot", "archive.org_bot"]
            .into_iter()
            .filter_map(first)
            .all(blocks);
        if every_bot {
            self.report(
                "is-crawlable",
                robots,
                format!(
                    "content=\"{}\" keeps this page out of search engines",
                    attr(robots, "content").unwrap_or_default()
                ),
            );
        }
    }

    fn language_links(&mut self, head: &[ElementRef<'a>]) {
        for link in head {
            let Some(language) = attr(link, "hreflang").filter(|value| !value.is_empty()) else {
                continue;
            };
            if link.value().name() != "link" || !is_rel(link, "alternate") {
                continue;
            }
            let code = language
                .split('-')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let href = attr(link, "href").unwrap_or_default().to_ascii_lowercase();
            let problem = if !language.eq_ignore_ascii_case("x-default") && !known_language(&code) {
                format!("hreflang=\"{language}\" is not a known language")
            } else if !href.starts_with("http://") && !href.starts_with("https://") {
                format!("The hreflang=\"{language}\" link needs an absolute URL")
            } else {
                continue;
            };
            self.report("hreflang", link, problem);
        }
    }

    fn canonical(&mut self, head: &[ElementRef<'a>]) {
        let links: Vec<(&ElementRef<'a>, &str)> = head
            .iter()
            .filter(|link| link.value().name() == "link" && is_rel(link, "canonical"))
            .filter_map(|link| Some((link, attr(link, "href").filter(|href| !href.is_empty())?)))
            .collect();
        if let Some((link, href)) = links.iter().find(|(_, href)| Url::parse(href).is_err()) {
            self.report(
                "canonical",
                link,
                format!("The canonical URL \"{href}\" is not absolute"),
            );
        } else if let [(first, one), rest @ ..] = links.as_slice()
            && let Some((other, _)) = rest
                .iter()
                .find(|(_, other)| Url::parse(other).ok() != Url::parse(one).ok())
        {
            self.report(
                "canonical",
                first,
                format!(
                    "Another canonical URL on line {} says something else",
                    self.facts.line(other)
                ),
            );
        }
    }

    fn headings(&mut self) {
        let mut previous: Option<(i64, ElementRef<'a>)> = None;
        let mut between = 0;
        for element in &self.facts.all {
            let name = element.value().name();
            if name == "iframe" {
                previous = None;
                continue;
            }
            let native = heading_digit(name);
            let role = attr(element, "role");
            if (native.is_none() && role != Some("heading")) || in_svg(element) {
                continue;
            }
            if role_attribute(element).is_some_and(|role| role != "heading")
                || hidden_from_readers(element)
            {
                continue;
            }
            let level = filled(element, "aria-level")
                .and_then(|level| level.trim().parse::<i64>().ok())
                .filter(|level| *level > 0)
                .or(native)
                .unwrap_or(2);
            if !self.facts.rendered(element) {
                between = between.max(level);
                continue;
            }
            if let Some((before, last)) = previous
                && level - before.max(between) > 1
            {
                self.report(
                    "heading-order",
                    element,
                    format!(
                        "Heading level {level} follows level {before} on line {}, so a level is missing between them",
                        self.facts.line(&last)
                    ),
                );
            }
            previous = Some((level, *element));
            between = 0;
        }
    }

    fn landmarks(&mut self, html: &ElementRef<'a>) {
        let facts = self.facts;
        let mut main = false;
        let mut heading = false;
        let mut skip = false;
        let mut maybe = false;
        let mut link = false;
        for element in &facts.all {
            let name = element.value().name();
            let role = attr(element, "role");
            let is_main = role == Some("main") || (name == "main" && role.is_none());
            let is_heading =
                role == Some("heading") || (heading_digit(name).is_some() && role.is_none());
            maybe |= (name == "main" && role.is_some())
                || heading_digit(name).is_some_and(|_| role.is_some());
            if (is_main && !main) || (is_heading && !heading) {
                let shown = facts.shown(element);
                main |= is_main && shown;
                heading |= is_heading && shown;
                maybe |= !shown && !hidden_from_readers(element) && !facts.sheets_known;
            }
            if name == "a"
                && let Some(href) = attr(element, "href")
            {
                link = true;
                skip |= href.starts_with('#') && !matches!(href, "#") && !href.starts_with("#!");
            }
        }
        if main {
            return;
        }
        if !self.modal_open() {
            self.report(
                "landmark-one-main",
                html,
                "The page has no <main> element".to_owned(),
            );
        }
        if link && !heading && !skip && !maybe {
            self.report(
                "bypass",
                html,
                "The page has no <main>, no heading and no skip link to jump past the navigation"
                    .to_owned(),
            );
        }
    }
}

struct First<'a> {
    place: usize,
    element: ElementRef<'a>,
    certain: bool,
    message: String,
}

struct NamedLinks<'a> {
    name: String,
    links: Vec<(ElementRef<'a>, &'a str)>,
}

#[derive(Default)]
struct Children<'a> {
    fits: bool,
    text: bool,
    unclear: bool,
    wrong: Option<ElementRef<'a>>,
}

fn input_type(element: &ElementRef<'_>) -> String {
    attr(element, "type")
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn has_field_inside(element: &ElementRef<'_>) -> bool {
    element
        .descendants()
        .filter_map(ElementRef::wrap)
        .any(|inside| inside.value().name() == "input")
}

fn has_drawing_title(element: &ElementRef<'_>) -> bool {
    element
        .children()
        .filter_map(ElementRef::wrap)
        .filter(|child| child.value().name() == "title")
        .any(|title| title.text().any(|text| !text.trim().is_empty()))
}

fn built_in(element: &ElementRef<'_>, name: &str) -> bool {
    match element.value().name() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => name == "aria-level",
        "progress" | "textarea" => name == "aria-valuenow",
        "input" => match input_type(element).as_str() {
            "checkbox" | "radio" => name == "aria-checked",
            _ => name == "aria-valuenow",
        },
        _ => false,
    }
}

fn points_somewhere(element: &ElementRef<'_>, name: &str) -> bool {
    let is_false = |name: &str| attr(element, name) == Some("false");
    match name {
        "aria-controls" => {
            !is_false("aria-expanded")
                && !is_false("aria-selected")
                && attr(element, "aria-haspopup").is_none_or(|popup| popup == "false")
        }
        "aria-owns" => !is_false("aria-expanded"),
        "aria-describedby" | "aria-labelledby" | "aria-errormessage" => false,
        _ => true,
    }
}

fn accepts(kind: Value, value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    match kind {
        Value::Text | Value::Id | Value::Ids => true,
        Value::Flag => matches!(lower.as_str(), "true" | "false"),
        Value::One(words) => has_word(words, &lower),
        Value::Many(words) => value
            .split_ascii_whitespace()
            .all(|word| has_word(words, word)),
        Value::Whole(least) => value.parse::<i64>().is_ok_and(|number| number >= least),
        Value::Number => {
            let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
            digits.bytes().any(|byte| byte.is_ascii_digit())
                && digits
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
                && digits.matches('.').count() <= 1
        }
    }
}

fn base_language(tag: &str) -> String {
    tag.trim()
        .split('-')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

const TWO_LETTER_LANGUAGES: &str = "aa ab ae af ak am an ar as av ay az ba be bg bh bi bm bn bo br bs ca ce ch co cr cs cu cv cy da de dv dz ee el en eo es et eu fa ff fi fj fo fr fy ga gd gl gn gu gv ha he hi ho hr ht hu hy hz ia id ie ig ii ik in io is it iu iw ja ji jv jw ka kg ki kj kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo lt lu lv mg mh mi mk ml mn mo mr ms mt my na nb nd ne ng nl nn no nr nv ny oc oj om or os pa pi pl ps pt qu rm rn ro ru rw sa sc sd se sg sh si sk sl sm sn so sq sr ss st su sv sw ta te tg th ti tk tl tn to tr ts tt tw ty ug uk ur uz ve vi vo wa wo xh yi yo za zh zu";

const THREE_LETTER_LANGUAGES: &str = concat!(
    "vfvrf1vvuvv1rdfvv1rvqvt1v0fel1repp11vvvvv13evt00vvvvs01a8p51uvnvv1tvvvv1nrvvv1vvvvv1vvfs91",
    "vvvvv1d2fl01usrvv1vvrvv1vuvvv1vvvvt1a8vo30vetsv0i27080vervp1fisg01vvqtv1vvvvv1vvvvn1vvvvv1",
    "vvlvv1vvvvt1vrvvv1vvvvv1vjvnv1vvvvv1fvvvv1vvvvu1vvvvv1vrvvv1jvvnv1vuvvv1fvvvv1fvvvv1nvvvv0",
    "vvvvv1vvtrv1vvvnv1vvvvt1vvvff1vvvvu1vvvvv1vvvfv1vurun0tmuf00tvscg132bgg0924000521000envns1",
    "v4d5k0hctdi034uur1tsnol0lavs007ejvd0vnvjv1nbo9p0800010fvvvu1vvvvv1t6uph17unvv0028000r20g00",
    "04000030g00004pg00tvnfv1rrunn0400400pqoc40sfff21000000versd19aucf0fvvvt1vpv450123c8002d000",
    "v3vcv0pqpkn0ndrvu1000100000000vequl0icr201bctth0vvvfv1100000103cl1000000bas4h0p2a000100000",
    "42h410000cg0000000g00000h8000010m0o0000810000h20100000lan5g0gcl190jatbt1f5u6f0000g00080000",
    "0000001ehs40gevap064os91800200g4800000g000000g0010g000h00000bvflp1002000000800000000000400",
    "084000000400000000h12l500000000010201ca4g00001102a000088cc80g00000000800c0lv00g02800000000",
    "utcmj0000400h00000000000000000000000vvvvv1vvvfv1s1ak00vvvu90fv7au1001g80r2rk50l4rs00veuvt1",
    "08d410p0o110esj4l0r6e6v1vuvm51vvvvv1h08000188410fuluv1g2u940180010vfvvf1lhudg0vrckd0000080",
    "rbu4g1188000vvvfu130o0101400000088g09e40000000000040400804g0bvnkc0080000h49800r00g10vvfvv1",
    "pus810vsntm100g800000000l0lld124a80008g890uvnvv1k0902050g0000000001000c0000000088500ree4h0",
    "142400v80s10000000j150h0i2u840280140008400kgo800gcjte13an970h8qsg0mmup0100045008g000000050",
    "hcp4p0tetk30u8nsu100400020002000l80040200010g0800c4401vlvup1gotk50000o00120g00iebk10000000",
    "i0h000080800vemij0g0040010kd10g00800f8acc09q2800a20c40100480000400300k10002000000000fcvtl0",
    "808000080000000000h000g0000000vvl7u0vvvvv1vvvvv1tvvnv1vvvvv1vvvvv1vvvvv0vvrvv1vvmrv1vvvvr1",
    "vvvvv1vvvvv1vvvvv1vrvvv1tvjrv1vvvvv1vvvvv1vtvtv1vvvvv1vvvvv1uvvrv1vvvvv1vvvvv1vtvvv1vvvvv1",
    "vvvvv1vvfft1nrvuv1s56b00buv300vvvvv11080003evu111cep10vvjfv1h821c0vsush0vvvb90vvv7v1buu851",
    "nvvvv1h0o080000400lavk21veutm04eo810ttvvn1183810h6mo5000400012800004a001rrdrf1vtvvv1vvvvv1",
    "vvfvv1vvvvn1vvvvv1vvvvv1vvvvt1vvvvt1vuvvv1nvvvv1vtvff1vvvnv1vvvvv1tvlvv1vuvvv1nvvvv1vnvvv1",
    "uvvvv1vvvvv0vuvvr1rfvvv1vvvvv1vvvvv1uvvvv1vuvvv1vvvvs1vvtvv0vvvv91fvfvv1vvtuv1902410vvvvv1",
    "vftnv1vvvuv1bsusp1vvtvf1lqv6v1vvvvv1vvfvv1tvvrn13eq8p002vig0nbfl91vfvvv1oqldt1vvvvv104k000",
    "nak4s0pav690uvvvv0b85ch150142008nk1014k010101g1000000000g810m2g010000g10h08000620960vuvcb1",
    "p0lk10narnv0jqptd0828c0010lgg0000000l6osv158oh90r8vut1j8c000800000082000000000a040g0004000",
    "vfnvv1mfutj1vvf54058og10rvnbq1h020009ab8h19uvm70vvutv1000g0076ot10vnrvn1vtvut1vuvvv1sftru1",
    "h8vv10h04040vfvvt1teuvl01conn0vrlnt10000003as440004000g0c8p0g48000100000000000000000000000",
    "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    "000000ffffu1lsu9k1l44o0054qv50100100000000fvvvv1203100010000200000jqesg0000000h09c10020100",
    "j1ek100a08003c4g40000000vfvvv1b2a540v3m550008g0000000008kg0028f040444840mfhjh100000010n400",
    "800040008810040000vtnvv1vvvvv1jfrrf0nnvvb1vvvvn1i04840vuvtt1vuvvv1rvnvv1v2vt50vvtvv1tvevt1",
    "fvfvv1mvvfv1vurfv1uavvr01ktu90nfvuv1vvvvr1rvvvn0nqnuu1n05c806vvvv0m2vc50f8vcs0v2a9m0vrrfv1",
    "vvvvv1vfvrt1vvvur0vftvv108ok00vvovv1sdfvv1tvvrv11qu950r3fvf1fvvvv0vvvvn1vfvvv1uvnfv1lrvnv1",
    "20un50vvvvv1vv7vv1vvvvn1vvurv1p8vot0v7unt0nusup0hsatr11ku08000c4001824h0000000hq6010000800",
    "080000j4o0g01080000008200800001e3bn0n9f0l0fasd10pad591009000080020000000nvvlv11c1910h40510",
    "00c410g42000100000000000100000008800hvudj0201000000000000000c0m500000000000k00000000c3ao20",
    "0010001ovh11000900vv7fv1005100000k0000000000000010go0008a02000g00000cg00000000100000000000",
    "000000000000vvvvv1jt7v601800008i1gh0dest500200003ag0l0121010mvfkn0180000b024l0lencv0vesoc0",
    "uat1l0vbtck0400000000000bevdv11a1c302d5040b4ekr000000030g44010004038c4g0000000vqvvn0vqs5s0",
    "m6ukn050l2g0a26t10100000bbe450t04k3038adi0200g00vvrvv1vao9h0vnvvv1butuh1cat540vvvvv1100g00",
    "racm50vsufj0vuuvn1biul10g8o800tijk40205k003g3gg0044100vvvvv1rsv0o004a500p21800loasj0000000",
    "186d509028001vfvr10000001evkh0jau4h0vevv81r6ra102afoo036t101000000j8v8k0c2udg01021k0vrfnt1",
    "100g0012am501260h0000411021000vvnvv1l02g509400000g000016c00000000034c400a880c030f441000000",
    "b6pl31hgca50vvvvv1p2180044ke00vvvvv1g0000012o900107410g2erp014c0g00000001000000000802i8100",
    "1g0000",
);

fn letter(byte: u8) -> Option<usize> {
    byte.is_ascii_lowercase().then(|| usize::from(byte - b'a'))
}

fn known_language(code: &str) -> bool {
    match *code.as_bytes() {
        [_, _] => has_word(TWO_LETTER_LANGUAGES, code),
        [first, second, third] => (|| {
            let row = letter(first)? * 26 + letter(second)?;
            let column = letter(third)?;
            let group = THREE_LETTER_LANGUAGES
                .as_bytes()
                .get(row * 6 + column.div_euclid(5))?;
            let bits = char::from(*group).to_digit(32)?;
            Some(bits >> (column % 5) & 1 == 1)
        })()
        .unwrap_or(false),
        _ => false,
    }
}

fn has_own_text(element: &ElementRef<'_>) -> bool {
    element.children().any(|child| match child.value() {
        Node::Text(text) => !text.trim().is_empty(),
        Node::Element(_) => ElementRef::wrap(child).is_some_and(|inside| {
            !silent(&inside)
                && attr(&inside, "lang").is_none()
                && (filled(&inside, "alt").is_some() || has_own_text(&inside))
        }),
        _ => false,
    })
}

const AUTOCOMPLETE_PLAIN: &str = "name honorific-prefix given-name additional-name family-name honorific-suffix nickname username new-password current-password organization-title organization street-address address-line1 address-line2 address-line3 address-level4 address-level3 address-level2 address-level1 country country-name postal-code cc-name cc-given-name cc-additional-name cc-family-name cc-number cc-exp cc-exp-month cc-exp-year cc-csc cc-type transaction-currency transaction-amount language bday bday-day bday-month bday-year sex url photo one-time-code";
const AUTOCOMPLETE_CONTACT: &str = "tel tel-country-code tel-national tel-area-code tel-local tel-local-prefix tel-local-suffix tel-extension email impp";
const AUTOCOMPLETE_SWITCHES: &str =
    "on off none false true disabled enabled undefined null xoff xon";
const AUTOCOMPLETE_TOLERATED: &str = "text pronouns gender message content";

fn valid_autocomplete(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    let mut words: Vec<&str> = value.split_ascii_whitespace().collect();
    if words.is_empty() || (words.len() == 1 && has_word(AUTOCOMPLETE_SWITCHES, &value)) {
        return true;
    }
    if words.last() == Some(&"webauthn") {
        _ = words.pop();
    }
    let mut rest = words.into_iter().peekable();
    _ = rest.next_if(|word| word.len() > 8 && word.starts_with("section-"));
    _ = rest.next_if(|word| matches!(*word, "billing" | "shipping"));
    let contact = rest
        .next_if(|word| matches!(*word, "home" | "work" | "mobile" | "fax" | "pager"))
        .is_some();
    let Some(purpose) = rest.next() else {
        return false;
    };
    rest.next().is_none()
        && (has_word(AUTOCOMPLETE_CONTACT, purpose)
            || has_word(AUTOCOMPLETE_TOLERATED, purpose)
            || (!contact && has_word(AUTOCOMPLETE_PLAIN, purpose)))
}
const VAGUE: [(&str, &[&str]); 9] = [
    (
        "en",
        &[
            "click here",
            "click this",
            "go",
            "here",
            "information",
            "learn more",
            "more",
            "more info",
            "more information",
            "right here",
            "read more",
            "see more",
            "start",
            "this",
        ],
    ),
    (
        "ja",
        &[
            "ここをクリック",
            "こちらをクリック",
            "リンク",
            "続きを読む",
            "続く",
            "全文表示",
        ],
    ),
    (
        "es",
        &[
            "click aquí",
            "click aqui",
            "clicka aquí",
            "clicka aqui",
            "pincha aquí",
            "pincha aqui",
            "aquí",
            "aqui",
            "más",
            "mas",
            "más información",
            "más informacion",
            "mas información",
            "mas informacion",
            "este",
            "enlace",
            "este enlace",
            "empezar",
        ],
    ),
    (
        "pt",
        &[
            "clique aqui",
            "ir",
            "mais informação",
            "mais informações",
            "mais",
            "veja mais",
        ],
    ),
    (
        "ko",
        &[
            "여기",
            "여기를 클릭",
            "클릭",
            "링크",
            "자세히",
            "자세히 보기",
            "계속",
            "이동",
            "전체 보기",
        ],
    ),
    (
        "sv",
        &[
            "här",
            "klicka här",
            "läs mer",
            "mer",
            "mer info",
            "mer information",
        ],
    ),
    (
        "de",
        &[
            "klicke hier",
            "hier klicken",
            "hier",
            "mehr",
            "siehe",
            "dies",
            "das",
            "weiterlesen",
        ],
    ),
    (
        "ta",
        &[
            "அடுத்த பக்கம்",
            "மறுபக்கம்",
            "முந்தைய பக்கம்",
            "முன்பக்கம்",
            "மேலும் அறிக",
            "மேலும் தகவலுக்கு",
            "மேலும் தரவுகளுக்கு",
            "தயவுசெய்து இங்கே அழுத்தவும்",
            "இங்கே கிளிக் செய்யவும்",
        ],
    ),
    (
        "fa",
        &[
            "اطلاعات بیشتر",
            "اطلاعات",
            "این",
            "اینجا بزنید",
            "اینجا کلیک کنید",
            "اینجا",
            "برو",
            "بیشتر بخوانید",
            "بیشتر بدانید",
            "بیشتر",
            "شروع",
        ],
    ),
];

const INLINE: &str = "a abbr area audio b bdi bdo br button canvas cite code data datalist del dfn em embed i iframe ins kbd label link map math mark meter noscript object output picture progress q ruby s samp script select slot small span strong svg sub sup template textarea time u var video wbr";

fn decorative_role(element: &ElementRef<'_>) -> bool {
    matches!(role_attribute(element), Some("none" | "presentation"))
        && !focusable(element)
        && global_attribute(element).is_none()
}

fn heading_digit(name: &str) -> Option<i64> {
    match name {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    }
}

fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn plain_text(element: &ElementRef<'_>, out: &mut String) -> bool {
    element.children().all(|child| {
        if let Node::Text(text) = child.value() {
            out.push_str(text);
            return out.len() < 4000;
        }
        ElementRef::wrap(child).is_none_or(|inside| match inside.value().name() {
            "script" | "style" | "template" | "noscript" => true,
            "br" | "select" | "textarea" | "svg" | "button" => false,
            name => {
                has_word(INLINE, name)
                    && attr(&inside, "hidden").is_none()
                    && attr(&inside, "style").is_none()
                    && plain_text(&inside, out)
            }
        })
    })
}

fn nearest_language<'a>(
    element: &ElementRef<'a>,
    root: Option<ElementRef<'a>>,
    marked: &[ElementRef<'a>],
) -> Option<String> {
    if marked.is_empty() && root.is_none() {
        return None;
    }
    element
        .descendants()
        .filter_map(ElementRef::wrap)
        .filter(|inside| inside != element)
        .chain(std::iter::once(*element))
        .chain(parents(element))
        .find_map(|part| filled(&part, "lang"))
        .map(|language| language.split('-').next().unwrap_or_default().to_owned())
}

fn rows_of<'a>(table: &ElementRef<'a>) -> Vec<Vec<ElementRef<'a>>> {
    let cells = |row: ElementRef<'a>| {
        row.children()
            .filter_map(ElementRef::wrap)
            .filter(|cell| matches!(cell.value().name(), "td" | "th"))
            .collect::<Vec<_>>()
    };
    let mut rows = Vec::new();
    let mut last = Vec::new();
    for part in table.children().filter_map(ElementRef::wrap) {
        match part.value().name() {
            "tr" => rows.push(cells(part)),
            "thead" | "tbody" | "tfoot" => {
                let place = if part.value().name() == "tfoot" {
                    &mut last
                } else {
                    &mut rows
                };
                place.extend(
                    part.children()
                        .filter_map(ElementRef::wrap)
                        .filter(|row| row.value().name() == "tr")
                        .map(cells),
                );
            }
            _ => {}
        }
    }
    rows.append(&mut last);
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Heads {
    Column,
    Row,
    Both,
    Nothing,
}

fn heads(rows: &[Vec<ElementRef<'_>>], row: usize, column: usize) -> Heads {
    let is_header =
        |cell: Option<&ElementRef<'_>>| cell.is_some_and(|cell| cell.value().name() == "th");
    let Some(cells) = rows.get(row) else {
        return Heads::Nothing;
    };
    let cell = cells.get(column);
    match cell.and_then(|cell| attr(cell, "scope")) {
        Some("col" | "colgroup") => Heads::Column,
        Some("row" | "rowgroup") => Heads::Row,
        _ if !is_header(cell) => Heads::Nothing,
        _ if cells.iter().all(|cell| is_header(Some(cell))) => Heads::Column,
        _ if rows.iter().all(|cells| is_header(cells.get(column))) => Heads::Row,
        _ => Heads::Both,
    }
}

fn lonely_header<'a>(rows: &[Vec<ElementRef<'a>>], scripted: bool) -> Option<ElementRef<'a>> {
    let mut data = false;
    for cell in rows.iter().flatten() {
        data |= cell.value().name() == "td";
        let spans = ["rowspan", "colspan"]
            .iter()
            .any(|name| attr(cell, name).is_some_and(|span| span.trim() != "1"));
        if spans || attr(cell, "headers").is_some() || attr(cell, "role").is_some() {
            return None;
        }
    }
    if scripted && !data {
        return None;
    }
    for (row, cells) in rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            let own = heads(rows, row, column);
            if own == Heads::Nothing
                || cell.value().name() != "th"
                || !cell.text().any(|text| !text.trim().is_empty())
            {
                continue;
            }
            let below = own != Heads::Row
                && (row + 1..rows.len())
                    .take_while(|next| rows.get(*next).is_some_and(|cells| column < cells.len()))
                    .any(|next| !matches!(heads(rows, next, column), Heads::Column | Heads::Both));
            let beside = own != Heads::Column
                && (column + 1..cells.len())
                    .any(|next| !matches!(heads(rows, row, next), Heads::Row | Heads::Both));
            if !below && !beside {
                return Some(*cell);
            }
        }
    }
    None
}

fn misplaced_terms(list: &ElementRef<'_>) -> Option<String> {
    let mut names = list
        .children()
        .filter_map(ElementRef::wrap)
        .map(|child| child.value().name())
        .filter(|name| matches!(*name, "dt" | "dd"))
        .peekable();
    _ = names.peek()?;
    if !names.any(|name| name == "dt") {
        return Some("has a <dd> without a <dt> before it".to_owned());
    }
    (!names.any(|name| name == "dd")).then(|| "has a <dt> without a <dd> after it".to_owned())
}

fn meta_name(element: &ElementRef<'_>) -> String {
    if element.value().name() != "meta" {
        return String::new();
    }
    attr(element, "name")
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn is_rel(link: &ElementRef<'_>, kind: &str) -> bool {
    attr(link, "rel").is_some_and(|rel| rel.eq_ignore_ascii_case(kind))
}

fn names_charset(meta: &ElementRef<'_>) -> bool {
    let valid = |name: &str| {
        name.len() >= 2
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_:.()".contains(&byte))
    };
    if attr(meta, "charset").is_some_and(valid) {
        return true;
    }
    attr(meta, "http-equiv").is_some_and(|kind| kind.eq_ignore_ascii_case("content-type"))
        && attr(meta, "content").is_some_and(|content| {
            let content = content.to_ascii_lowercase();
            content
                .split_once("charset")
                .and_then(|(_, rest)| rest.trim_start().strip_prefix('='))
                .is_some_and(|name| valid(name.trim().split(';').next().unwrap_or_default().trim()))
        })
}

fn resolved(page: &Page, href: &str) -> Option<Url> {
    Url::parse("http://page.invalid/")
        .ok()?
        .join(&page.display)
        .ok()?
        .join(href)
        .ok()
}

#[derive(PartialEq, Eq)]
struct Destination {
    origin: String,
    path: String,
    query: String,
    route: String,
    rooted: bool,
}

impl Destination {
    fn of(page: &Page, href: &str) -> Self {
        let Some(url) = resolved(page, href) else {
            return Self {
                origin: String::new(),
                path: href.to_owned(),
                query: String::new(),
                route: String::new(),
                rooted: false,
            };
        };
        let scheme = match url.scheme() {
            "https" => "http",
            "ftps" => "ftp",
            other => other,
        };
        let port = url.port().filter(|port| !matches!(port, 80 | 443));
        let path = url.path();
        let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
        let place = if !file.contains('.') {
            format!("{}/", path.trim_end_matches('/'))
        } else if file.contains("index") {
            format!("{folder}/")
        } else {
            path.to_owned()
        };
        let mut query: Vec<&str> = url.query().unwrap_or_default().split('&').collect();
        query.sort_unstable();
        let route = url
            .fragment()
            .filter(|fragment| fragment.starts_with(['/', '!']))
            .unwrap_or_default();
        Self {
            origin: format!("{scheme}://{}:{port:?}", url.host_str().unwrap_or_default()),
            path: place,
            query: query.join("&"),
            route: route.to_owned(),
            rooted: href.trim_start().starts_with('/'),
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        self.origin == other.origin
            && self.query == other.query
            && self.route == other.route
            && (self.path == other.path
                || (self.rooted && other.path.ends_with(&self.path))
                || (other.rooted && self.path.ends_with(&other.path)))
    }
}

fn spoken(name: &str) -> String {
    let removed = |c: char| {
        c.is_ascii_punctuation()
            || matches!(
                c,
                '\u{a2}' | '\u{a3}' | '\u{a5}' | '\u{a7}' | '\u{a9}' | '\u{ae}' | '\u{b1}'
            )
            || matches!(c, '\u{1d00}'..='\u{1dff}' | '\u{2000}'..='\u{206f}' | '\u{20a0}'..='\u{27bf}')
            || matches!(c, '\u{2e00}'..='\u{2e7f}' | '\u{3000}'..='\u{3004}' | '\u{3008}'..='\u{3020}')
            || matches!(c, '\u{3030}' | '\u{3036}'..='\u{3037}' | '\u{303d}'..='\u{303f}' | '\u{30fb}')
            || matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{fe10}'..='\u{fe1f}' | '\u{fe30}'..='\u{fe6f}')
            || matches!(c, '\u{ff01}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}' | '\u{ff3b}'..='\u{ff40}')
            || matches!(c, '\u{ff5b}'..='\u{ff65}' | '\u{1f000}'..='\u{1faff}' | '\u{f0000}'..='\u{fffff}')
    };
    let kept: String = name.chars().filter(|c| !removed(*c)).collect();
    clean(&kept).to_lowercase()
}

const ROBOTS_WORDS: &str = "user-agent disallow allow sitemap crawl-delay clean-param host request-rate visit-time noindex content-signal license agentmap schemamap";

fn robots_problem(name: &str, value: &str, in_group: bool) -> Option<String> {
    if !has_word(ROBOTS_WORDS, name) {
        return Some(format!("\"{name}\" is not a robots.txt directive"));
    }
    match name {
        "sitemap" => match Url::parse(value) {
            Err(_) => Some(format!("The sitemap needs a full URL, not \"{value}\"")),
            Ok(url) if !matches!(url.scheme(), "http" | "https" | "ftp") => {
                Some(format!("The sitemap cannot use {}:", url.scheme()))
            }
            Ok(_) => None,
        },
        "user-agent" if value.is_empty() => Some("User-agent has no name; use *".to_owned()),
        "allow" | "disallow" => {
            if !value.is_empty() && !value.starts_with(['/', '*']) {
                Some(format!("The path \"{value}\" must start with / or *"))
            } else if value
                .find('$')
                .is_some_and(|dollar| dollar + 1 != value.len())
            {
                Some(format!("$ is only allowed at the end of \"{value}\""))
            } else if in_group {
                None
            } else {
                Some(format!("This {name} line comes before any User-agent line"))
            }
        }
        _ => None,
    }
}

pub(crate) fn check_robots(emitter: &mut Emitter<'_>, text: &str) {
    for (line, problem) in robots_problems(text) {
        emitter.emit("robots-txt", line, problem);
    }
}

fn robots_problems(text: &str) -> Vec<(usize, String)> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut in_group = false;
    let mut problems = Vec::new();
    for (index, line) in text.split(['\n', '\r']).enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let problem = line.split_once(':').map_or_else(
            || {
                Some(format!(
                    "\"{line}\" is not a directive; write \"name: value\""
                ))
            },
            |(name, value)| {
                let name = name.trim().to_ascii_lowercase();
                let problem = robots_problem(&name, value.trim(), in_group);
                in_group |= name == "user-agent" && problem.is_none();
                problem
            },
        );
        problems.extend(problem.map(|problem| (index + 1, problem)));
    }
    problems
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::page::Sheets;
    use super::super::static_audit::{Found, audit_page};
    use super::{Page, RULES};
    use crate::audit::config::StaticConfig;

    const HEAD: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Shop</title><meta name=\"description\" content=\"A shop\"></head><body>";

    const CASES: &[(&str, &str, &str)] = &[
        (
            "accesskeys",
            "<a href=\"a\" accesskey=\"s\">A</a><a href=\"b\" accesskey=\"S\">B</a>",
            "<a href=\"a\" accesskey=\"s\">A</a><a href=\"b\" accesskey=\"b\">B</a>",
        ),
        (
            "aria-allowed-attr",
            "<button aria-pressed=\"True\">x</button>",
            "<button aria-pressed=\"true\">x</button><a href=\"a\" aria-expanded=\"true\">x</a>",
        ),
        (
            "aria-allowed-role",
            "<h2 role=\"button\">x</h2>",
            "<a href=\"a\" role=\"button\">x</a><ul role=\"menu\"><li role=\"menuitem\">x</li></ul>",
        ),
        (
            "aria-command-name",
            "<div role=\"button\"></div>",
            "<div role=\"button\">Buy</div><div role=\"button\" aria-label=\"Buy\"></div>",
        ),
        (
            "aria-conditional-attr",
            "<input type=\"checkbox\" aria-label=\"x\" aria-checked=\"true\">",
            "<input type=\"checkbox\" aria-label=\"x\" checked aria-checked=\"true\">",
        ),
        (
            "aria-deprecated-role",
            "<div role=\"directory\">x</div>",
            "<div role=\"list\"><div role=\"listitem\">x</div></div>",
        ),
        (
            "aria-dialog-name",
            "<div role=\"dialog\">x</div>",
            "<div role=\"dialog\" aria-label=\"Cart\">x</div><div role=\"dialog\" hidden>x</div>",
        ),
        (
            "aria-hidden-body",
            "<!doctype html><html><body aria-hidden=\"true\">x</body></html>",
            "<!doctype html><html><body aria-hidden=\"false\">x</body></html>",
        ),
        (
            "aria-hidden-focus",
            "<div aria-hidden=\"true\"><a href=\"a\">x</a></div>",
            "<div aria-hidden=\"true\"><a href=\"a\" tabindex=\"-1\">x</a><button disabled>x</button></div>",
        ),
        (
            "aria-input-field-name",
            "<div role=\"textbox\"></div>",
            "<div role=\"textbox\" aria-label=\"Name\"></div>",
        ),
        (
            "aria-meter-name",
            "<div role=\"meter\" aria-valuenow=\"1\"></div>",
            "<div role=\"meter\" aria-valuenow=\"1\" title=\"Disk\"></div>",
        ),
        (
            "aria-progressbar-name",
            "<div role=\"progressbar\"></div>",
            "<div role=\"progressbar\" aria-label=\"Upload\"></div>",
        ),
        (
            "aria-prohibited-attr",
            "<span aria-label=\"x\"></span>",
            "<span role=\"img\" aria-label=\"x\"></span>",
        ),
        (
            "aria-required-attr",
            "<div role=\"checkbox\">x</div>",
            "<div role=\"checkbox\" aria-checked=\"false\">x</div>",
        ),
        (
            "aria-required-children",
            "<div role=\"list\"><div role=\"button\">x</div></div>",
            "<div role=\"list\"><div role=\"listitem\">x</div></div>",
        ),
        (
            "aria-required-parent",
            "<div role=\"tab\">x</div>",
            "<div role=\"tablist\"><span><b role=\"tab\">x</b></span></div>",
        ),
        (
            "aria-roles",
            "<div role=\"buttonx\">x</div>",
            "<div role=\"none\">x</div><div role=\"\">x</div>",
        ),
        (
            "aria-toggle-field-name",
            "<div role=\"switch\" aria-checked=\"true\"></div>",
            "<div role=\"switch\" aria-checked=\"true\">Dark</div>",
        ),
        (
            "aria-tooltip-name",
            "<div role=\"tooltip\"></div>",
            "<div role=\"tooltip\">Copy</div>",
        ),
        (
            "aria-treeitem-name",
            "<div role=\"tree\"><div role=\"treeitem\"></div></div>",
            "<div role=\"tree\"><div role=\"treeitem\">src</div></div>",
        ),
        (
            "aria-valid-attr",
            "<button aria-labeledby=\"x\">x</button>",
            "<button aria-describedby=\"d\">x</button><p id=\"d\">y</p>",
        ),
        (
            "aria-valid-attr-value",
            "<button aria-expanded=\"yes\">x</button>",
            "<button aria-expanded=\"false\" aria-controls=\"later\">x</button>",
        ),
        (
            "autocomplete-valid",
            "<input aria-label=\"x\" autocomplete=\"mail\">",
            "<input aria-label=\"x\" autocomplete=\"shipping email\"><input aria-label=\"x\" autocomplete=\"off\">",
        ),
        (
            "button-name",
            "<button><i class=\"icon\"></i></button>",
            "<button><img src=\"a.png\" alt=\"Buy\"></button><button title=\"Buy\"></button>",
        ),
        (
            "bypass",
            "<a href=\"a\">Shoes</a><p>x</p>",
            "<a href=\"a\">Shoes</a><h1>Shoes</h1>",
        ),
        (
            "canonical",
            "<!doctype html><html><head><link rel=\"canonical\" href=\"/shoes\"></head><body>x</body></html>",
            "<!doctype html><html><head><link rel=\"canonical\" href=\"https://a.example/shoes\"></head><body>x</body></html>",
        ),
        (
            "charset",
            "<!doctype html><html><head><title>x</title></head><body>x</body></html>",
            "<!doctype html><html><head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"></head><body>x</body></html>",
        ),
        (
            "crawlable-anchors",
            "<a href=\"javascript:void(0)\">Shoes</a>",
            "<a href=\"shoes\">Shoes</a><a href=\"#top\">Top</a><a id=\"top\"></a>",
        ),
        (
            "definition-list",
            "<dl><p>x</p><dt>a</dt><dd>b</dd></dl>",
            "<dl><div><dt>a</dt><dd>b</dd></div><template></template></dl>",
        ),
        ("dlitem", "<dt>a</dt>", "<dl><dt>a</dt><dd>b</dd></dl>"),
        (
            "doctype",
            "<html><body>x</body></html>",
            "<!DOCTYPE html SYSTEM \"about:legacy-compat\"><html><body>x</body></html>",
        ),
        (
            "duplicate-id-aria",
            "<label for=\"a\">x</label><input id=\"a\"><p id=\"a\">y</p>",
            "<p id=\"a\">x</p><p id=\"a\">y</p>",
        ),
        (
            "empty-heading",
            "<h2></h2>",
            "<h2><img src=\"a.png\" alt=\"Shop\"></h2><h2 hidden></h2>",
        ),
        (
            "form-field-multiple-labels",
            "<label for=\"a\">x</label><label for=\"a\">y</label><input id=\"a\">",
            "<label for=\"a\">x</label><input id=\"a\">",
        ),
        (
            "frame-title",
            "<iframe src=\"a.html\"></iframe>",
            "<iframe src=\"a.html\" title=\"Map\"></iframe>",
        ),
        (
            "heading-order",
            "<h1>a</h1><h3>b</h3>",
            "<h2>a</h2><h3>b</h3><h1>c</h1><h2>d</h2>",
        ),
        (
            "hreflang",
            "<!doctype html><html><head><link rel=\"alternate\" hreflang=\"xx\" href=\"https://a.example/\"></head><body>x</body></html>",
            "<!doctype html><html><head><link rel=\"alternate\" hreflang=\"x-default\" href=\"https://a.example/\"><link rel=\"alternate\" hreflang=\"de-AT\" href=\"https://a.example/de\"></head><body>x</body></html>",
        ),
        (
            "html-lang-valid",
            "<!doctype html><html lang=\"english\"><body>x</body></html>",
            "<!doctype html><html lang=\"pt-BR\"><body>x</body></html>",
        ),
        (
            "html-xml-lang-mismatch",
            "<!doctype html><html lang=\"en\" xml:lang=\"fr\"><body>x</body></html>",
            "<!doctype html><html lang=\"en-GB\" xml:lang=\"en\"><body>x</body></html>",
        ),
        (
            "identical-links-same-purpose",
            "<a href=\"a.html\">Read the guide</a><a href=\"b.html\">Read the guide</a>",
            "<a href=\"a.html\">Read the guide</a><a href=\"./a.html\">Read the guide</a>",
        ),
        (
            "image-redundant-alt",
            "<a href=\"a\"><img src=\"a.png\" alt=\"Shoes\">Shoes</a>",
            "<a href=\"a\"><img src=\"a.png\" alt=\"\">Shoes</a>",
        ),
        (
            "input-button-name",
            "<input type=\"button\">",
            "<input type=\"button\" value=\"Buy\"><input type=\"submit\">",
        ),
        (
            "input-image-alt",
            "<input type=\"image\" src=\"a.png\">",
            "<input type=\"image\" src=\"a.png\" alt=\"Buy\">",
        ),
        (
            "is-crawlable",
            "<!doctype html><html><head><meta name=\"robots\" content=\"noindex, follow\"></head><body>x</body></html>",
            "<!doctype html><html><head><meta name=\"robots\" content=\"index, nofollow\"></head><body>x</body></html>",
        ),
        (
            "label",
            "<input type=\"text\">",
            "<label>Name <input></label><input placeholder=\"Name\"><input type=\"hidden\">",
        ),
        (
            "landmark-one-main",
            "<p>x</p>",
            "<div role=\"main\">x</div>",
        ),
        (
            "link-name",
            "<a href=\"a\"><img src=\"a.png\" alt=\"\"></a>",
            "<a href=\"a\"><img src=\"a.png\" alt=\"Shop\"></a><a id=\"top\"></a>",
        ),
        (
            "link-text",
            "<a href=\"a.html\">Click here</a>",
            "<a href=\"a.html\">Click here for shoes</a><a href=\"#a\">here</a>",
        ),
        (
            "list",
            "<ul><div>x</div></ul>",
            "<ul><li>x</li><template></template></ul>",
        ),
        ("listitem", "<li>x</li>", "<menu><li>x</li></menu>"),
        (
            "meta-description",
            "<!doctype html><html><head><meta name=\"description\" content=\" \"></head><body>x</body></html>",
            "<!doctype html><html><head><meta name=\"Description\" content=\"x\"></head><body>x</body></html>",
        ),
        (
            "meta-refresh",
            "<!doctype html><html><head><meta http-equiv=\"refresh\" content=\"30\"></head><body>x</body></html>",
            "<!doctype html><html><head><meta http-equiv=\"refresh\" content=\"72001\"></head><body>x</body></html>",
        ),
        (
            "object-alt",
            "<object data=\"a.svg\"></object>",
            "<object data=\"a.svg\" title=\"Map\"></object>",
        ),
        (
            "presentation-role-conflict",
            "<ul><li role=\"none\" tabindex=\"0\">x</li></ul>",
            "<ul role=\"none\"><li>x</li></ul>",
        ),
        (
            "select-name",
            "<select><option>x</option></select>",
            "<label>Size <select><option>x</option></select></label>",
        ),
        (
            "svg-img-alt",
            "<svg role=\"img\"><path d=\"M0 0\"/></svg>",
            "<svg role=\"img\"><title>Shop</title></svg><svg><path d=\"M0 0\"/></svg>",
        ),
        (
            "tabindex",
            "<p tabindex=\"3\">x</p>",
            "<p tabindex=\"0\">x</p><p tabindex=\"-1\">x</p>",
        ),
        (
            "table-duplicate-name",
            "<table summary=\"Sizes\"><caption>Sizes</caption><tr><td>x</td></tr></table>",
            "<table summary=\"All of them\"><caption>Sizes</caption><tr><td>x</td></tr></table>",
        ),
        (
            "td-headers-attr",
            "<table><tr><th id=\"a\">x</th></tr><tr><td headers=\"b\">y</td></tr></table>",
            "<table><tr><th id=\"a\">x</th></tr><tr><td headers=\"a\">y</td></tr></table>",
        ),
        (
            "th-has-data-cells",
            "<table><tr><th>x</th></tr></table>",
            "<table><tr><th>x</th><td>y</td></tr></table>",
        ),
        (
            "valid-lang",
            "<p lang=\"xx\">x</p>",
            "<p lang=\"de\">x</p><p lang=\"xx\"></p>",
        ),
        (
            "video-caption",
            "<video src=\"a.mp4\"></video>",
            "<video src=\"a.mp4\"><track kind=\"captions\"></video>",
        ),
    ];

    fn audit(html: &str) -> Vec<Found> {
        let source = if html.starts_with("<!") || html.starts_with("<html") {
            html.to_owned()
        } else {
            format!("{HEAD}{html}</body></html>")
        };
        let page = Page::parse("page.html", source);
        let styles = Sheets::default().of(Path::new("site"), Path::new("site/page.html"), &page);
        let page = page.styled(styles);
        audit_page(&page, &StaticConfig::default(), &|_| None)
    }

    fn reported(html: &str, rule: &str) -> usize {
        audit(html)
            .iter()
            .filter(|found| found.diagnostic.rule == rule)
            .count()
    }

    #[test]
    fn every_rule_reports_its_case_and_leaves_good_pages_alone() {
        for (rule, bad, good) in CASES {
            assert!(reported(bad, rule) > 0, "{rule} misses {bad}");
            assert_eq!(reported(good, rule), 0, "{rule} reports {good}");
        }
        for (rule, _, _) in RULES {
            assert!(
                rule == "robots-txt" || CASES.iter().any(|case| case.0 == rule),
                "{rule} has no case"
            );
        }
    }

    #[test]
    fn repeated_keys_name_the_other_line() {
        let found =
            audit("\n<a href=\"a\" accesskey=\"s\">A</a>\n<a href=\"b\" accesskey=\"s\">B</a>");
        let keys: Vec<(usize, bool)> = found
            .iter()
            .filter(|found| found.diagnostic.rule == "accesskeys")
            .map(|found| {
                (
                    found.diagnostic.line,
                    found.diagnostic.message.contains("line 3"),
                )
            })
            .collect();
        assert_eq!(keys, vec![(2, true)], "first element, other line named");
    }

    #[test]
    fn hidden_elements_are_not_reported() {
        for hidden in [
            "<div hidden><button></button></div>",
            "<div style=\"display:none\"><button></button></div>",
            "<style>.gone { display: none }</style><div class=\"gone\"><button></button></div>",
            "<div aria-hidden=\"true\"><button tabindex=\"-1\"></button></div>",
            "<template><button></button></template>",
        ] {
            assert_eq!(reported(hidden, "button-name"), 0, "{hidden}");
        }
    }

    #[test]
    fn redirect_pages_are_left_alone() {
        let html = "<html><head><meta http-equiv=\"refresh\" content=\"0; url=/a\"></head><body><button></button></body></html>";
        for rule in ["doctype", "meta-description", "button-name"] {
            assert_eq!(reported(html, rule), 0, "{rule}");
        }
    }

    #[test]
    fn robots_lines() {
        let lines = |text: &str| -> Vec<usize> {
            super::robots_problems(text)
                .into_iter()
                .map(|(line, _)| line)
                .collect()
        };
        let good = "\u{feff}# all\r\nUser-agent: *\r\nDisallow: /cart\r\nCrawl-delay: 3\r\nSitemap: https://a.example/sitemap.xml\r\n";
        assert!(lines(good).is_empty(), "{:?}", lines(good));
        assert_eq!(
            lines(
                "Disallow: /x\nUser-agent: *\nDisallow: cart\nhello\nSitemap: /map.xml\nAllow: /a\n"
            ),
            vec![1, 3, 4, 5],
            "bad lines"
        );
    }
}
