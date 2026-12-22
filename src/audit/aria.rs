use scraper::ElementRef;

use super::static_audit::in_svg;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Value {
    Text,
    Flag,
    One(&'static str),
    Many(&'static str),
    Id,
    Ids,
    Whole(i64),
    Number,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Attribute {
    pub(crate) name: &'static str,
    pub(crate) value: Value,
    pub(crate) global: bool,
}

const fn global(name: &'static str, value: Value) -> Attribute {
    Attribute {
        name,
        value,
        global: true,
    }
}

const fn local(name: &'static str, value: Value) -> Attribute {
    Attribute {
        name,
        value,
        global: false,
    }
}

pub(crate) static ATTRIBUTES: [Attribute; 52] = [
    global("aria-actions", Value::Ids),
    local("aria-activedescendant", Value::Id),
    global("aria-atomic", Value::Flag),
    local("aria-autocomplete", Value::One("inline list both none")),
    global("aria-braillelabel", Value::Text),
    global("aria-brailleroledescription", Value::Text),
    global("aria-busy", Value::Flag),
    local("aria-checked", Value::One("true false mixed undefined")),
    local("aria-colcount", Value::Whole(-1)),
    local("aria-colindex", Value::Whole(1)),
    local("aria-colspan", Value::Whole(1)),
    global("aria-controls", Value::Ids),
    global(
        "aria-current",
        Value::One("page step location date time true false"),
    ),
    global("aria-describedby", Value::Ids),
    global("aria-description", Value::Text),
    global("aria-details", Value::Ids),
    global("aria-disabled", Value::Flag),
    global(
        "aria-dropeffect",
        Value::Many("copy execute link move none popup"),
    ),
    global("aria-errormessage", Value::Ids),
    local("aria-expanded", Value::One("true false undefined")),
    global("aria-flowto", Value::Ids),
    global("aria-grabbed", Value::One("true false undefined")),
    global(
        "aria-haspopup",
        Value::One("true false menu listbox tree grid dialog"),
    ),
    global("aria-hidden", Value::One("true false undefined")),
    global("aria-invalid", Value::One("true false grammar spelling")),
    global("aria-keyshortcuts", Value::Text),
    global("aria-label", Value::Text),
    global("aria-labelledby", Value::Ids),
    local("aria-level", Value::Whole(1)),
    global("aria-live", Value::One("off polite assertive")),
    local("aria-modal", Value::Flag),
    local("aria-multiline", Value::Flag),
    local("aria-multiselectable", Value::Flag),
    local(
        "aria-orientation",
        Value::One("horizontal vertical undefined"),
    ),
    global("aria-owns", Value::Ids),
    local("aria-placeholder", Value::Text),
    local("aria-posinset", Value::Whole(1)),
    local("aria-pressed", Value::One("true false mixed undefined")),
    local("aria-readonly", Value::Flag),
    global("aria-relevant", Value::Many("additions removals text all")),
    local("aria-required", Value::Flag),
    global("aria-roledescription", Value::Text),
    local("aria-rowcount", Value::Whole(-1)),
    local("aria-rowindex", Value::Whole(1)),
    local("aria-rowspan", Value::Whole(0)),
    local("aria-selected", Value::One("true false undefined")),
    local("aria-setsize", Value::Whole(-1)),
    local("aria-sort", Value::One("ascending descending none other")),
    local("aria-valuemax", Value::Number),
    local("aria-valuemin", Value::Number),
    local("aria-valuenow", Value::Number),
    local("aria-valuetext", Value::Text),
];

#[derive(Debug, Clone, Copy)]
pub(crate) struct Role {
    pub(crate) name: &'static str,
    pub(crate) widget: bool,
    pub(crate) may: &'static str,
    pub(crate) must: &'static str,
    pub(crate) inside: &'static str,
    pub(crate) owns: &'static str,
    pub(crate) nameless: bool,
}

const fn role(name: &'static str) -> Role {
    Role {
        name,
        widget: false,
        may: "",
        must: "",
        inside: "",
        owns: "",
        nameless: false,
    }
}

const fn widget(name: &'static str) -> Role {
    Role {
        widget: true,
        ..role(name)
    }
}

impl Role {
    const fn may(self, may: &'static str) -> Self {
        Self { may, ..self }
    }

    const fn must(self, must: &'static str) -> Self {
        Self { must, ..self }
    }

    const fn inside(self, inside: &'static str) -> Self {
        Self { inside, ..self }
    }

    const fn owns(self, owns: &'static str) -> Self {
        Self { owns, ..self }
    }

    const fn nameless(self) -> Self {
        Self {
            nameless: true,
            ..self
        }
    }

    pub(crate) fn takes(&self, attribute: &str) -> bool {
        has_word(self.may, attribute) || has_word(self.must, attribute)
    }
}

const ABSTRACT: &str = "command composite input landmark range roletype section sectionhead select structure widget window";

pub(crate) static ROLES: [Role; 91] = [
    role("alert").may("expanded"),
    role("alertdialog").may("expanded modal"),
    role("application").may("activedescendant expanded"),
    role("article").may("expanded posinset setsize"),
    role("banner").may("expanded"),
    role("blockquote"),
    widget("button").may("expanded pressed"),
    role("caption").inside("figure grid table treegrid").nameless(),
    role("cell").may("colindex colspan expanded rowindex rowspan").inside("row"),
    widget("checkbox").may("expanded readonly required").must("checked"),
    role("code").nameless(),
    role("columnheader").may("colindex colspan expanded readonly required rowindex rowspan selected sort").inside("row"),
    widget("combobox").may("activedescendant autocomplete orientation owns readonly required").must("controls expanded"),
    role("comment").may("level posinset setsize"),
    role("complementary").may("expanded"),
    role("contentinfo").may("expanded"),
    role("definition").may("expanded"),
    role("deletion").nameless(),
    role("dialog").may("expanded modal"),
    role("directory").may("expanded"),
    role("document").may("expanded"),
    role("emphasis").nameless(),
    role("feed").may("expanded").owns("article"),
    role("figure").may("expanded"),
    role("form").may("expanded"),
    role("graphics-document"),
    role("graphics-object"),
    role("graphics-symbol"),
    role("grid").may("activedescendant colcount expanded level multiselectable readonly rowcount").owns("row rowgroup"),
    widget("gridcell").may("colindex colspan expanded readonly required rowindex rowspan selected").inside("row"),
    role("group").may("activedescendant expanded"),
    role("heading").may("expanded").must("level"),
    role("image").may("expanded"),
    role("img").may("expanded"),
    role("insertion").nameless(),
    widget("link").may("expanded"),
    role("list").may("expanded").owns("listitem"),
    widget("listbox").may("activedescendant expanded multiselectable orientation readonly required").owns("group option"),
    role("listitem").may("expanded level posinset setsize").inside("list"),
    role("log").may("expanded"),
    role("main").may("expanded"),
    role("mark").nameless(),
    role("marquee").may("expanded"),
    role("math").may("expanded"),
    role("menu").may("activedescendant expanded orientation").owns("group menu menuitem menuitemcheckbox menuitemradio separator"),
    role("menubar").may("activedescendant expanded orientation").owns("group menu menuitem menuitemcheckbox menuitemradio separator"),
    widget("menuitem").may("expanded posinset setsize").inside("group menu menubar"),
    widget("menuitemcheckbox").may("expanded posinset readonly setsize").must("checked").inside("group menu menubar"),
    widget("menuitemradio").may("expanded posinset readonly setsize").must("checked").inside("group menu menubar"),
    role("meter").may("valuemax valuemin valuetext").must("valuenow"),
    role("navigation").may("expanded"),
    role("none").nameless(),
    role("note").may("expanded"),
    widget("option").may("checked posinset selected setsize").inside("group listbox"),
    role("paragraph").nameless(),
    role("presentation").nameless(),
    widget("progressbar").may("expanded valuemax valuemin valuenow valuetext"),
    widget("radio").may("posinset required setsize").must("checked"),
    role("radiogroup").may("activedescendant expanded orientation readonly required"),
    role("region").may("expanded"),
    role("row").may("activedescendant colindex expanded level posinset rowindex selected setsize").inside("grid rowgroup table treegrid").owns("cell columnheader gridcell rowheader"),
    role("rowgroup").inside("grid table treegrid").owns("row"),
    role("rowheader").may("colindex colspan expanded readonly required rowindex rowspan selected sort").inside("row"),
    widget("scrollbar").may("controls orientation valuemax valuemin valuetext").must("valuenow"),
    role("search").may("expanded"),
    widget("searchbox").may("activedescendant autocomplete multiline placeholder readonly required"),
    role("sectionfooter"),
    role("sectionheader"),
    role("separator").may("orientation valuemax valuemin valuetext").must("valuenow"),
    widget("slider").may("orientation readonly required valuemax valuemin valuetext").must("valuenow"),
    widget("spinbutton").may("activedescendant readonly required valuemax valuemin valuenow valuetext"),
    role("status").may("expanded"),
    role("strong").nameless(),
    role("subscript").nameless(),
    role("suggestion").owns("deletion insertion").nameless(),
    role("superscript").nameless(),
    widget("switch").may("expanded readonly required").must("checked"),
    widget("tab").may("expanded posinset selected setsize").inside("tablist"),
    role("table").may("colcount expanded rowcount").owns("row rowgroup"),
    role("tablist").may("activedescendant expanded level multiselectable orientation").owns("tab"),
    role("tabpanel").may("expanded"),
    role("term").may("expanded"),
    role("text"),
    widget("textbox").may("activedescendant autocomplete multiline placeholder readonly required"),
    role("time"),
    role("timer").may("expanded"),
    role("toolbar").may("activedescendant expanded orientation"),
    role("tooltip").may("expanded"),
    role("tree").may("activedescendant expanded multiselectable orientation required").owns("group treeitem"),
    role("treegrid").may("activedescendant colcount expanded level multiselectable orientation readonly required rowcount").owns("row rowgroup"),
    widget("treeitem").may("checked expanded level posinset selected setsize").inside("group tree"),
];

const PUBLISHING: &str = "abstract acknowledgments afterword appendix backlink biblioentry bibliography biblioref chapter colophon conclusion cover credit credits dedication endnote endnotes epigraph epilogue errata example footnote foreword glossary glossref index introduction noteref notice pagebreak pagelist part preface prologue pullquote qna subtitle tip toc";

const DEPRECATED: &str = "directory doc-biblioentry doc-endnote";

pub(crate) fn has_word(list: &str, word: &str) -> bool {
    !word.is_empty() && list.split(' ').any(|known| known == word)
}

pub(crate) fn attribute(name: &str) -> Option<&'static Attribute> {
    ATTRIBUTES.iter().find(|known| known.name == name)
}

pub(crate) fn role_named(name: &str) -> Option<&'static Role> {
    ROLES.iter().find(|known| known.name == name)
}

pub(crate) fn known_attribute(name: &str) -> bool {
    attribute(name).is_some()
}

pub(crate) fn known_role(role: &str) -> bool {
    role_named(role).is_some()
        || role
            .strip_prefix("doc-")
            .is_some_and(|name| has_word(PUBLISHING, name))
}

pub(crate) fn abstract_role(role: &str) -> bool {
    has_word(ABSTRACT, role)
}

pub(crate) fn deprecated_role(role: &str) -> bool {
    has_word(DEPRECATED, role)
}

fn closest(name: &str, known: impl Iterator<Item = &'static str>) -> Option<&'static str> {
    let reach = match name.chars().count() {
        0..5 => return None,
        5..9 => 1,
        _ => 2,
    };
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

pub(crate) fn closest_attribute(name: &str) -> Option<&'static str> {
    closest(
        &name.to_ascii_lowercase(),
        ATTRIBUTES.iter().map(|known| known.name),
    )
}

pub(crate) fn closest_role(role: &str) -> Option<&'static str> {
    closest(
        &role.trim().to_ascii_lowercase(),
        ROLES.iter().map(|known| known.name),
    )
}

pub(crate) fn attr<'a>(element: &ElementRef<'a>, name: &str) -> Option<&'a str> {
    element
        .value()
        .attrs()
        .find(|(known, _)| *known == name)
        .map(|(_, value)| value)
}

pub(crate) fn filled<'a>(element: &ElementRef<'a>, name: &str) -> Option<&'a str> {
    attr(element, name).filter(|value| !value.trim().is_empty())
}

pub(crate) fn parents<'a>(element: &ElementRef<'a>) -> impl Iterator<Item = ElementRef<'a>> {
    element.ancestors().filter_map(ElementRef::wrap)
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Meaning {
    Role(&'static Role),
    Nothing,
    Unclear,
}

pub(crate) fn explicit_role(element: &ElementRef<'_>) -> Option<&'static Role> {
    let given = attr(element, "role")?.trim();
    ROLES
        .iter()
        .find(|known| known.name.eq_ignore_ascii_case(given))
}

pub(crate) fn natively_focusable(element: &ElementRef<'_>) -> bool {
    match element.value().name() {
        "a" | "area" => attr(element, "href").is_some(),
        "input" => !attr(element, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("hidden")),
        "textarea" | "select" | "button" => true,
        "summary" => parents(element)
            .next()
            .is_some_and(|parent| parent.value().name() == "details"),
        _ => false,
    }
}

fn disabled(element: &ElementRef<'_>) -> bool {
    let control = matches!(
        element.value().name(),
        "button" | "fieldset" | "optgroup" | "option" | "select" | "textarea" | "input"
    );
    (control && attr(element, "disabled").is_some())
        || attr(element, "inert").is_some()
        || parents(element).any(|parent| {
            attr(&parent, "inert").is_some()
                || (control
                    && parent.value().name() == "fieldset"
                    && attr(&parent, "disabled").is_some())
        })
}

pub(crate) fn tab_index(element: &ElementRef<'_>) -> Option<i64> {
    let text = attr(element, "tabindex")?.trim_start();
    let (sign, digits) = text.strip_prefix('-').map_or_else(
        || (1, text.strip_prefix('+').unwrap_or(text)),
        |rest| (-1, rest),
    );
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    digits.get(..end)?.parse::<i64>().ok().map(|n| n * sign)
}

pub(crate) fn focusable(element: &ElementRef<'_>) -> bool {
    (natively_focusable(element) || tab_index(element).is_some()) && !disabled(element)
}

pub(crate) fn tabbable(element: &ElementRef<'_>) -> bool {
    focusable(element) && tab_index(element).is_none_or(|index| index >= 0)
}

pub(crate) fn global_attribute<'a>(element: &ElementRef<'a>) -> Option<&'a str> {
    element
        .value()
        .attrs()
        .map(|(name, _)| name)
        .find(|name| name.starts_with("aria-") && attribute(name).is_some_and(|known| known.global))
}

fn may_be_labelled(element: &ElementRef<'_>) -> bool {
    ["aria-label", "aria-labelledby", "title"]
        .iter()
        .any(|name| filled(element, name).is_some())
}

fn in_section(element: &ElementRef<'_>, with_main: bool) -> bool {
    parents(element).any(|parent| {
        let name = parent.value().name();
        let role = attr(&parent, "role").unwrap_or(match name {
            "article" => "article",
            "aside" => "complementary",
            "nav" => "navigation",
            "section" => "region",
            "main" => "main",
            _ => "",
        });
        matches!(role, "article" | "complementary" | "navigation" | "region")
            || (with_main
                && (role == "main" || matches!(name, "article" | "aside" | "nav" | "main")))
    })
}

fn image_role(element: &ElementRef<'_>) -> &'static str {
    let decorative = attr(element, "alt").is_some_and(str::is_empty)
        && global_attribute(element).is_none()
        && !focusable(element);
    if decorative { "presentation" } else { "img" }
}

fn input_role(element: &ElementRef<'_>) -> &'static str {
    let kind = attr(element, "type")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let listed = attr(element, "list").is_some();
    match kind.as_str() {
        "checkbox" => "checkbox",
        "number" => "spinbutton",
        "radio" => "radio",
        "range" => "slider",
        "button" | "image" | "reset" | "submit" => "button",
        "hidden" | "color" | "date" | "datetime-local" | "file" | "month" | "password" | "time"
        | "week" => "?",
        _ if listed => "combobox",
        "search" => "searchbox",
        _ => "textbox",
    }
}

fn select_role(element: &ElementRef<'_>) -> &'static str {
    let rows = attr(element, "size").and_then(|size| size.trim().parse::<u32>().ok());
    if attr(element, "multiple").is_some() || rows.is_some_and(|rows| rows > 1) {
        "listbox"
    } else {
        "combobox"
    }
}

fn table_of<'a>(cell: &ElementRef<'a>) -> Option<ElementRef<'a>> {
    parents(cell).find(|parent| parent.value().name() == "table")
}

fn cell_role(cell: &ElementRef<'_>) -> &'static str {
    let grid = table_of(cell)
        .and_then(|table| explicit_role(&table))
        .is_some_and(|role| matches!(role.name, "grid" | "treegrid"));
    if grid { "gridcell" } else { "cell" }
}

fn header_role(cell: &ElementRef<'_>) -> &'static str {
    match attr(cell, "scope") {
        Some("col" | "colgroup") => "columnheader",
        Some("row" | "rowgroup") => "rowheader",
        _ => "?",
    }
}

fn stripped_by_parent(element: &ElementRef<'_>) -> bool {
    let reach = match element.value().name() {
        "li" => ["ul", "ol", "menu"].as_slice(),
        "td" | "th" | "tr" | "thead" | "tbody" | "tfoot" => &["table", "tr", "tbody", "thead"],
        "dt" | "dd" => &["dl", "div"],
        _ => return false,
    };
    parents(element)
        .take(3)
        .filter(|parent| reach.contains(&parent.value().name()))
        .filter_map(|parent| explicit_role(&parent))
        .any(|role| matches!(role.name, "none" | "presentation"))
}

fn simple_role(name: &str) -> &'static str {
    match name {
        "article" => "article",
        "body" => "document",
        "button" | "summary" => "button",
        "datalist" => "listbox",
        "dd" => "definition",
        "dfn" | "dt" => "term",
        "details" | "fieldset" | "optgroup" => "group",
        "dialog" => "dialog",
        "figure" => "figure",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "hr" => "separator",
        "li" => "listitem",
        "main" => "main",
        "math" => "math",
        "menu" | "ol" | "ul" => "list",
        "meter" => "meter",
        "nav" => "navigation",
        "option" => "option",
        "output" => "status",
        "progress" => "progressbar",
        "search" => "search",
        "table" => "table",
        "tbody" | "tfoot" | "thead" => "rowgroup",
        "textarea" => "textbox",
        "tr" => "row",
        _ => "",
    }
}

fn native_role(element: &ElementRef<'_>) -> &'static str {
    let name = element.value().name();
    match name {
        "a" | "area" if attr(element, "href").is_some() => "link",
        "aside" if in_section(element, false) && !may_be_labelled(element) => "",
        "aside" => "complementary",
        "footer" if !in_section(element, true) => "contentinfo",
        "header" if !in_section(element, true) => "banner",
        "form" if may_be_labelled(element) => "form",
        "section" if may_be_labelled(element) => "region",
        "img" => image_role(element),
        "input" => input_role(element),
        "select" => select_role(element),
        "td" => cell_role(element),
        "th" => header_role(element),
        _ if stripped_by_parent(element) => "?",
        _ => simple_role(name),
    }
}

pub(crate) fn native_meaning(element: &ElementRef<'_>) -> Meaning {
    if in_svg(element) {
        return Meaning::Nothing;
    }
    match native_role(element) {
        "" => Meaning::Nothing,
        "?" => Meaning::Unclear,
        name => role_named(name).map_or(Meaning::Unclear, Meaning::Role),
    }
}

pub(crate) fn meaning(element: &ElementRef<'_>) -> Meaning {
    match explicit_role(element) {
        Some(role) if matches!(role.name, "none" | "presentation") => {
            if global_attribute(element).is_some() || focusable(element) {
                Meaning::Unclear
            } else {
                Meaning::Role(role)
            }
        }
        Some(role) => Meaning::Role(role),
        None => native_meaning(element),
    }
}

pub(crate) fn implied_role(element: &ElementRef<'_>) -> Option<&'static str> {
    match native_meaning(element) {
        Meaning::Role(role) => Some(role.name),
        Meaning::Nothing | Meaning::Unclear => None,
    }
}

const ANYTHING: &str = "*";
const NOTHING: &str = "";
const COMMANDS: &str =
    "checkbox combobox link menuitem menuitemcheckbox menuitemradio option radio switch tab";

fn input_fits(element: &ElementRef<'_>) -> &'static str {
    let kind = attr(element, "type")
        .unwrap_or_default()
        .to_ascii_lowercase();
    match kind.as_str() {
        "button" => COMMANDS,
        "checkbox" if attr(element, "aria-pressed").is_some() => {
            "button menuitemcheckbox option switch"
        }
        "checkbox" => "menuitemcheckbox option switch",
        "image" => "link menuitem menuitemcheckbox menuitemradio radio switch",
        "radio" => "menuitemradio",
        "color" | "date" | "datetime-local" | "file" | "month" | "number" | "password"
        | "range" | "reset" | "submit" | "time" | "week" | "hidden" => NOTHING,
        _ if attr(element, "list").is_some() => ANYTHING,
        _ => "combobox searchbox spinbutton",
    }
}

fn section_fits(name: &str) -> &'static str {
    match name {
        "article" => "feed presentation none document application main region",
        "aside" => {
            "feed note presentation none region search doc-dedication doc-example doc-footnote doc-glossary doc-pullquote doc-tip"
        }
        "dl" => "group list presentation none",
        "dt" => "listitem",
        "fieldset" => "none presentation radiogroup",
        "figcaption" => "group none presentation",
        "footer" | "header" => "group none presentation doc-footnote",
        "form" => "form search none presentation",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "none presentation tab doc-subtitle",
        "hr" => "none presentation doc-pagebreak",
        "li" => {
            "menuitem menuitemcheckbox menuitemradio option none presentation radio separator tab treeitem doc-biblioentry doc-endnote"
        }
        "menu" | "ol" | "ul" => {
            "directory group listbox menu menubar none presentation radiogroup tablist toolbar tree"
        }
        "nav" => "doc-index doc-pagelist doc-toc menu menubar none presentation tablist",
        "search" => "form group none presentation region search",
        "section" => {
            "alert alertdialog application banner complementary contentinfo dialog document feed group log main marquee navigation none note presentation search status tabpanel doc-abstract doc-acknowledgments doc-afterword doc-appendix doc-bibliography doc-chapter doc-colophon doc-conclusion doc-credit doc-credits doc-dedication doc-endnotes doc-epigraph doc-epilogue doc-errata doc-example doc-foreword doc-glossary doc-index doc-introduction doc-notice doc-pagelist doc-part doc-preface doc-prologue doc-pullquote doc-qna doc-toc"
        }
        "body" | "caption" | "datalist" | "dd" | "details" | "label" | "legend" | "main"
        | "math" | "meter" | "optgroup" | "option" | "picture" | "progress" | "textarea" => NOTHING,
        _ => ANYTHING,
    }
}

fn fitting_roles(element: &ElementRef<'_>) -> &'static str {
    let name = element.value().name();
    match name {
        "a" if attr(element, "href").is_some() => {
            "button checkbox menuitem menuitemcheckbox menuitemradio option radio switch tab treeitem doc-backlink doc-biblioref doc-glossref doc-noteref"
        }
        "area" if attr(element, "href").is_some() => NOTHING,
        "area" => "button link",
        "audio" | "video" => "application",
        "button" => {
            "checkbox combobox gridcell link menuitem menuitemcheckbox menuitemradio option radio separator slider switch tab treeitem"
        }
        "dialog" => "alertdialog",
        "embed" | "iframe" => "application document img image none presentation",
        "img" if filled(element, "alt").is_some() => {
            "button checkbox link math menuitem menuitemcheckbox menuitemradio meter option progressbar radio scrollbar separator slider switch tab treeitem doc-cover"
        }
        "img" if may_be_labelled(element) || attr(element, "usemap").is_some() => ANYTHING,
        "br" | "wbr" | "img" => "presentation none",
        "input" => input_fits(element),
        "object" => "application document img image",
        "select" if select_role(element) == "combobox" => "menu",
        "select" => NOTHING,
        "summary" if natively_focusable(element) => NOTHING,
        _ => section_fits(name),
    }
}

pub(crate) fn role_fits(element: &ElementRef<'_>, role: &str) -> bool {
    if in_svg(element) || element.value().name().contains('-') {
        return true;
    }
    let native = match native_meaning(element) {
        Meaning::Unclear => return true,
        Meaning::Role(native) => native.name,
        Meaning::Nothing => match element.value().name() {
            "header" => "banner",
            "footer" => "contentinfo",
            _ => "",
        },
    };
    if native == role {
        return true;
    }
    let book_role = match role {
        "doc-backlink" | "doc-biblioref" | "doc-glossref" | "doc-noteref" => Some("link"),
        "doc-biblioentry" | "doc-endnote" => Some("listitem"),
        "doc-cover" => Some("img"),
        _ => None,
    };
    if book_role.is_some_and(|needed| needed != native) {
        return false;
    }
    match fitting_roles(element) {
        ANYTHING => true,
        fitting => has_word(fitting, role),
    }
}

const UNNAMED: &str = "abbr b bdi bdo body caption cite code data dd del div em figcaption i ins kbd label legend mark p pre q rp rt s samp small span strong sub sup time u var";
const NAMEABLE: &str = "a address area article aside audio base blockquote br button canvas col colgroup datalist details dfn dialog dl dt embed fieldset figure footer form h1 h2 h3 h4 h5 h6 head header hgroup hr html iframe img input li link main map math menu meta meter nav noscript object ol optgroup option output param picture progress ruby script search section select slot source style summary svg table tbody td template textarea tfoot th thead title tr track ul video wbr";

pub(crate) fn takes_no_name(element: &ElementRef<'_>) -> bool {
    let name = element.value().name();
    has_word(UNNAMED, name) || !(known_element(element) || name.contains('-'))
}

pub(crate) fn known_element(element: &ElementRef<'_>) -> bool {
    let name = element.value().name();
    has_word(UNNAMED, name) || has_word(NAMEABLE, name)
}

pub(crate) fn has_own_naming(element: &ElementRef<'_>) -> bool {
    let name = element.value().name();
    (matches!(name, "a") && attr(element, "href").is_some())
        || matches!(
            name,
            "area"
                | "br"
                | "button"
                | "fieldset"
                | "figure"
                | "hr"
                | "img"
                | "input"
                | "output"
                | "select"
                | "summary"
                | "svg"
                | "table"
                | "textarea"
        )
}

#[cfg(test)]
mod tests {
    use super::{
        ElementRef, closest_attribute, closest_role, implied_role, known_attribute, known_role,
        role_fits,
    };
    use scraper::Html;

    fn last(page: &Html) -> Option<ElementRef<'_>> {
        page.root_element()
            .descendants()
            .filter_map(ElementRef::wrap)
            .last()
    }

    #[test]
    fn names() {
        assert!(known_attribute("aria-label"), "attribute");
        assert!(!known_attribute("aria-labeledby"), "misspelled attribute");
        assert!(known_role("button") && known_role("doc-toc"), "roles");
        assert!(!known_role("widget"), "abstract role");
        for (given, expected) in [
            ("aria-labeledby", Some("aria-labelledby")),
            ("aria-labxl", Some("aria-label")),
            ("aria-xyz", None),
        ] {
            assert_eq!(closest_attribute(given), expected, "{given}");
        }
        for (given, expected) in [
            ("butxon", Some("button")),
            ("tabs", None),
            ("slide", None),
            ("mainly", None),
            ("x", None),
        ] {
            assert_eq!(closest_role(given), expected, "{given}");
        }
    }

    #[test]
    fn implied_roles() {
        for (html, expected) in [
            ("<a href=\"a\">x</a>", Some("link")),
            ("<nav>x</nav>", Some("navigation")),
            ("<button>x</button>", Some("button")),
            ("<input type=\"checkbox\">", Some("checkbox")),
            ("<main><header>x</header></main>", None),
            ("<header>x</header>", Some("banner")),
            ("<ul></ul>", Some("list")),
            ("<div>x</div>", None),
        ] {
            let page = Html::parse_document(html);
            let found = last(&page).and_then(|element| implied_role(&element));
            assert_eq!(found, expected, "{html}");
        }
    }

    #[test]
    fn fitting_roles() {
        for (html, role, fits) in [
            ("<h2>x</h2>", "button", false),
            ("<h2>x</h2>", "tab", true),
            ("<a href=\"a\">x</a>", "button", true),
            ("<a href=\"a\">x</a>", "heading", false),
            ("<p>x</p>", "doc-noteref", false),
            ("<div>x</div>", "button", true),
        ] {
            let page = Html::parse_document(html);
            let found = last(&page).is_some_and(|element| role_fits(&element, role));
            assert_eq!(found, fits, "{html} {role}");
        }
    }
}
