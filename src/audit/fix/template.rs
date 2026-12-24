use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::{Captures, Regex};

use super::page::{Page, attributes};
use super::sources::SIZE_LIMIT;
use super::tags::{self, Dialect, Tag, Value};
use crate::audit::discover::{Folder, relative};

const PLACES: [&str; 5] = ["{{", "{%", "<%", "<?php", "<?="];
const COMMON: [&str; 5] = ["html", "head", "body", "meta", "title"];
const HEAD: [&str; 3] = ["link", "script", "style"];
const ENOUGH: usize = 3;
const DEEPEST: usize = 4;
const SAYING: [&str; 11] = [
    "a", "button", "h1", "h2", "h3", "h4", "h5", "h6", "label", "p", "summary",
];

fn fixed(tag: &Tag) -> impl Iterator<Item = (&str, &str)> {
    tag.attrs.iter().filter_map(|attr| match &attr.value {
        Value::Static(value) => Some((attr.name.as_str(), value.as_str())),
        Value::Empty => Some((attr.name.as_str(), "")),
        Value::Dynamic => None,
    })
}

struct Part {
    tag: Tag,
    words: Vec<String>,
    of_head: bool,
    of_its_own: bool,
}

fn flat(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn is_of_its_own(tag: &Tag) -> bool {
    says(tag).is_some()
        || fixed(tag).any(|(name, value)| {
            name.eq_ignore_ascii_case("id")
                || (["href", "src"]
                    .iter()
                    .any(|known| name.eq_ignore_ascii_case(known))
                    && value.trim_matches(['/', '#', '.']).len() > 1
                    && !value.contains("//"))
        })
}

fn says(tag: &Tag) -> Option<String> {
    let text = flat(&tag.text.fixed);
    (SAYING.contains(&tag.name.as_str()) && !tag.text.dynamic && !text.is_empty()).then_some(text)
}

fn word(tag: &str, name: &str, value: &str) -> String {
    format!(
        "{}\0{}\0{}",
        tag.to_ascii_lowercase(),
        name.to_ascii_lowercase(),
        value.trim()
    )
}

struct Known {
    words: HashSet<String>,
    elements: Vec<(String, Vec<(String, String)>)>,
}

impl Known {
    fn of(page: &Page) -> Self {
        let mut words = HashSet::new();
        let mut elements = Vec::new();
        for element in page.elements() {
            let tag = element.value().name().to_ascii_lowercase();
            let attrs: Vec<(String, String)> = attributes(&element)
                .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
                .collect();
            words.extend(attrs.iter().map(|(name, value)| word(&tag, name, value)));
            if SAYING.contains(&tag.as_str()) {
                let text = flat(&element.text().collect::<String>());
                _ = words.insert(word(&tag, "", &text));
            }
            if !attrs.is_empty() && !COMMON.contains(&tag.as_str()) {
                elements.push((tag, attrs));
            }
        }
        Self { words, elements }
    }

    fn has(&self, part: &Part) -> bool {
        part.words.iter().all(|word| self.words.contains(word))
    }

    fn is_explained_by(&self, parts: &[Part]) -> bool {
        self.elements.iter().all(|(name, attrs)| {
            parts.iter().any(|Part { tag, .. }| {
                tag.name.eq_ignore_ascii_case(name)
                    && attrs.iter().all(|(name, value)| {
                        tag.attrs.iter().any(|attr| {
                            attr.name.eq_ignore_ascii_case(name)
                                && match &attr.value {
                                    Value::Static(written) => written.trim() == value,
                                    Value::Empty => value.is_empty(),
                                    Value::Dynamic => true,
                                }
                        })
                    })
            })
        })
    }
}

fn telling(source: &str) -> Vec<Part> {
    let whole = source.to_ascii_lowercase().contains("<html");
    if !whole || !PLACES.iter().any(|place| source.contains(place)) {
        return Vec::new();
    }
    tags::scan(&without_optional(source), Dialect::Template)
        .into_iter()
        .filter(|tag| !tag.conditional && !COMMON.contains(&tag.name.as_str()))
        .filter(|tag| fixed(tag).next().is_some() || says(tag).is_some())
        .map(|tag| Part {
            words: fixed(&tag)
                .map(|(name, value)| word(&tag.name, name, value))
                .chain(says(&tag).map(|text| word(&tag.name, "", &text)))
                .collect(),
            of_head: HEAD.contains(&tag.name.as_str()),
            of_its_own: is_of_its_own(&tag),
            tag,
        })
        .collect()
}

fn without_optional(source: &str) -> String {
    static STEPS: OnceLock<Option<Regex>> = OnceLock::new();
    static OPENS: OnceLock<Option<Regex>> = OnceLock::new();
    static CLOSES: OnceLock<Option<Regex>> = OnceLock::new();
    let known = |known: &'static OnceLock<Option<Regex>>, shape: &str| {
        known.get_or_init(|| Regex::new(shape).ok()).as_ref()
    };
    let (Some(steps), Some(opens), Some(closes)) = (
        known(
            &STEPS,
            r"(?s)(?:\{%|\{\{|<%|<\?(?:php)?)[-~\s]*(.*?)[-~\s]*(?:%\}|\}\}|%>|\?>)|@(\w+)",
        ),
        known(
            &OPENS,
            concat!(
                r"(?s)^(?:[#^]|(?:auth|block|call|can|case|define|each|empty|error|filter|for|foreach|forelse|guest",
                r"|if|ifchanged|isset|macro|once|production|push|range|section|switch|unless|while|with)\b)",
                r"|\{$|\bdo(?:\s*\|[^|]*\|)?$",
            ),
        ),
        known(
            &CLOSES,
            r"(?s)^(?:/|\}|end(?:auth|block|call|can|case|each|empty|error|filter|for|foreach|forelse|guest|if|ifchanged|isset|macro|once|production|push|section|switch|unless|while|with)?\b|show\b|stop\b)",
        ),
    ) else {
        return source.to_owned();
    };
    let mut open = Vec::new();
    let mut found = Vec::new();
    for step in steps.captures_iter(source) {
        let whole = step.get_match();
        let said = step
            .get(1)
            .or_else(|| step.get(2))
            .map_or("", |said| said.as_str());
        match (closes.is_match(said), opens.is_match(said)) {
            (true, false) => found.extend(open.pop().map(|start| (start, whole.end()))),
            (false, true) => open.push(whole.start()),
            _ => {}
        }
    }
    found.sort_unstable();
    let mut out = String::with_capacity(source.len());
    let mut from = 0;
    for (start, end) in found {
        if start >= from {
            out.push_str(source.get(from..start).unwrap_or_default());
            out.push_str("{{ x }}");
            from = end;
        }
    }
    out.push_str(source.get(from..).unwrap_or_default());
    out
}

fn makes(parts: &[Part], page: &Known) -> bool {
    let body = parts.iter().filter(|part| !part.of_head).count();
    body > 0
        && parts.iter().all(|part| page.has(part))
        && ((body >= ENOUGH && parts.iter().any(|part| part.of_its_own))
            || page.is_explained_by(parts))
}

fn filled(source: &str, texts: &BTreeMap<String, String>, depth: usize) -> String {
    static CALLS: OnceLock<Option<Regex>> = OnceLock::new();
    let calls = CALLS.get_or_init(|| {
        Regex::new(concat!(
            r"(?:\{\{|\{%|<%|<\?(?:php|=)?|@)[-=~\s]*",
            r"(?:(?:include|partial|partialCached|render|require|template)(?:_once)?\b[\s(]*|>\s*)",
            r#"["']?([\w./-]+)[^\n]*?(?:\}\}|%\}|%>|\?>|\))"#,
        ))
        .ok()
    });
    let Some(calls) = calls.as_ref().filter(|_| depth < DEEPEST) else {
        return source.to_owned();
    };
    let mut left = usize::try_from(SIZE_LIMIT).unwrap_or(usize::MAX);
    calls
        .replace_all(source, |found: &Captures<'_>| {
            let name = found.get(1).map_or("", |name| name.as_str());
            let Some(text) = named(texts, name).filter(|text| text.len() <= left) else {
                return found.get(0).map_or("", |all| all.as_str()).to_owned();
            };
            let text = filled(text, texts, depth + 1);
            left = left.saturating_sub(text.len());
            text
        })
        .into_owned()
}

fn plain(path: &str) -> String {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let name = name.trim_start_matches('_');
    let name = name.split('.').next().unwrap_or_default();
    format!("{folder}/{name}")
}

fn named<'a>(texts: &'a BTreeMap<String, String>, name: &str) -> Option<&'a String> {
    let name = name.trim_start_matches(['.', '/']);
    let shape = if texts.keys().any(|path| path.ends_with(name)) {
        plain(name)
    } else {
        plain(&name.replace('.', "/"))
    };
    let shape = shape.trim_start_matches('/');
    let mut found = texts.iter().filter(|(path, _)| {
        plain(path)
            .strip_suffix(shape)
            .is_some_and(|before| before.is_empty() || before.ends_with('/'))
    });
    let (_, text) = found.next()?;
    found.next().is_none().then_some(text)
}

fn like(template: &str) -> String {
    format!("it has every tag and text of {template}, which seems to write the file")
}

pub(crate) struct Templates(Vec<(String, Vec<Part>)>);

impl Templates {
    pub(crate) fn of(root: &Path, folders: &[Folder]) -> Self {
        let mut paths: Vec<PathBuf> = crate::engine::walk(&[root.to_path_buf()], false)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .filter(|path| !folders.iter().any(|folder| path.starts_with(&folder.dir)))
            .filter(|path| {
                let shown = relative(path, root);
                let php = Path::new(&shown)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("php"));
                php || Dialect::detect(&shown) == Some(Dialect::Template)
            })
            .collect();
        paths.sort();
        let texts: BTreeMap<String, String> = paths
            .into_iter()
            .filter(|path| std::fs::metadata(path).is_ok_and(|about| about.len() <= SIZE_LIMIT))
            .filter_map(|path| {
                let text = String::from_utf8_lossy(&std::fs::read(&path).ok()?).into_owned();
                Some((relative(&path, root), text))
            })
            .collect();
        let found = texts
            .iter()
            .map(|(path, text)| (path.clone(), telling(&filled(text, &texts, 0))))
            .filter(|(_, parts)| !parts.is_empty())
            .collect();
        Self(found)
    }

    pub(crate) fn name(
        &self,
        pages: &[(&PathBuf, &Page)],
        parts: &mut BTreeMap<PathBuf, String>,
    ) -> Option<String> {
        let made: Vec<(&PathBuf, &String)> = pages
            .iter()
            .filter_map(|(path, page)| Some((*path, self.maker_of(page)?)))
            .collect();
        for (path, template) in &made {
            _ = parts
                .entry((*path).clone())
                .or_insert_with(|| like(template));
        }
        made.first()
            .filter(|_| made.len() == pages.len())
            .map(|(_, template)| {
                format!(
                    "its pages have every tag and text of {template}, which seems to write them"
                )
            })
    }

    fn maker_of(&self, page: &Page) -> Option<&String> {
        if self.0.is_empty() {
            return None;
        }
        let known = Known::of(page);
        let (template, _) = self.0.iter().find(|(_, parts)| makes(parts, &known))?;
        Some(template)
    }
}

#[cfg(test)]
mod tests {
    use super::{Known, telling};
    use crate::audit::fix::page::Page;

    fn makes(source: &str, page: &str) -> bool {
        let page = format!("<html lang=en><head><title>a</title></head><body>{page}</body></html>");
        super::makes(&telling(source), &Known::of(&Page::parse("a.html", page)))
    }

    fn template(body: &str) -> String {
        format!("<html lang=\"en\"><title>{{{{ t }}}}</title>{body}</html>")
    }

    #[test]
    fn a_template_makes_the_pages_that_it_explains() {
        let nav = "<nav class=\"top\"><a href=\"/\">Home</a></nav>{{ b }}";
        let page = "<nav class=top><a href=/>Home</a></nav><p>One</p>";
        assert!(makes(&template(nav), page));
        assert!(!makes(&template(nav), "<p>Else</p>"));
        assert!(!makes(&template(nav), &page.replace("<p>", "<p class=x>")));
        assert!(!makes(&template(nav), &page.replace("<a ", "<a id=x ")));
        assert!(!makes(&template("<a href=\"/\">Home</a>"), page));
        assert!(!makes(&template("<p>x</p>"), page));
        assert!(!makes(nav, page));
        let plain = template(nav).replace("{{ t }}", "x").replace("{{ b }}", "");
        assert!(!makes(&plain, page));
    }

    #[test]
    fn a_bare_layout_makes_nothing_by_its_head() {
        let bare = template(
            "<link rel=\"stylesheet\" href=\"{{ url }}\"><script src=\"{{ js }}\" defer></script>{% block c %}{% endblock %}",
        );
        for page in [
            "<link rel=stylesheet href=style.css><p>x</p>",
            "<link rel=stylesheet href=style.css><script src=a.js defer></script><a href=/ target=_blank>x</a>",
        ] {
            assert!(!makes(&bare, page), "{page}");
        }
    }

    #[test]
    fn a_layout_with_optional_parts_still_makes_its_pages() {
        let layout =
            "<header id=\"h\"><svg viewBox=\"0 0 1 1\"><linearGradient id=\"g\"/></svg></header>";
        let foot = "<footer class=\"f\"><a href=\"/about\">About</a></footer>";
        let page = format!("{layout}<p class=x>One</p>{foot}");
        for part in [
            "{{if .X}}<i class=\"i\">a</i>{{end}}",
            "{% for a in b %}<li class=\"i\">a</li>{% endfor %}",
            "{{#if x}}<i class=\"i\">a</i>{{/if}}",
            "<% if (x) { %><i class=\"i\">a</i><% } %>",
            "<?php if ($x): ?><i class=\"i\">a</i><?php endif ?>",
            "{% block c %}<i class=\"i\">a</i>{% endblock %}",
            "{{ range .A }}{{ if .B }}<i class=\"i\">a</i>{{ end }}<b id=\"b\">b</b>{{ end }}",
            "<% a.forEach(b => { %><i class=\"i\">a</i><% }) %>",
            "<% if (x) { %>a<% } else { %><i class=\"i\">a</i><% } %>",
            "<% @a.each do |b| %><i class=\"i\">a</i><% end %>",
            "@if($x)<i class=\"i\">a</i>@endif",
            "@section('x', 'y'){% if x %}<i class=\"i\">a</i>{% endif %}",
        ] {
            let source = template(&format!("{layout}{part}{{{{ body }}}}{foot}"));
            assert!(makes(&source, &page), "{part}");
        }
        let told = page.replace("About", "About us");
        assert!(!makes(
            &template(&format!("{layout}{{{{ body }}}}{foot}")),
            &told
        ));
        let some = foot.replace("About", "About{% if x %} us{% endif %}");
        assert!(makes(
            &template(&format!("{layout}{{{{ body }}}}{some}")),
            &told
        ));
        let app = "<p class=\"1\"><p class=\"2\"><p class=\"3\"><p class=\"4\"><p class=\"5\">";
        let app = template(&format!("<header id=\"h\">{app}{foot}"));
        assert!(!makes(&app, &page));
    }
}
