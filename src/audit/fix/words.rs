use std::sync::OnceLock;

use regex::Regex;

use super::edit::Words;
use super::remedies::HEADING;
use super::sources::{SourceFile, squeeze};
use super::tags::{Attr, Dialect, Tag, Value, front_matter_end};

fn within(file: &SourceFile, tag: &Tag, above: usize) -> bool {
    let mut parent = tag.parent;
    while let Some(at) = parent {
        if at == above {
            return true;
        }
        parent = file.tags.get(at).and_then(|tag| tag.parent);
    }
    false
}

pub(crate) fn says_caption(file: &SourceFile, image: usize, text: &str) -> bool {
    let mut above = file.tags.get(image).and_then(|tag| tag.parent);
    while let Some(at) = above {
        let Some(tag) = file.tags.get(at) else {
            return false;
        };
        if tag.name == "figure" {
            break;
        }
        above = tag.parent;
    }
    let Some(figure) = above else {
        return false;
    };
    let mut captions = file
        .tags
        .iter()
        .filter(|tag| tag.name == "figcaption" && within(file, tag, figure));
    let (Some(caption), None) = (captions.next(), captions.next()) else {
        return false;
    };
    !caption.text.dynamic && squeeze(&caption.text.fixed) == text
}

fn named(tag: &Tag, name: &str) -> bool {
    ["property", "name"].iter().any(|key| {
        tag.attr(key)
            .and_then(|attr| attr.value.text())
            .is_some_and(|value| value.eq_ignore_ascii_case(name))
    })
}

const fn has_braces(dialect: Dialect) -> bool {
    matches!(dialect, Dialect::Astro | Dialect::Svelte | Dialect::Jsx)
}

fn literal(file: &SourceFile, words: &Words) -> Result<String, String> {
    if has_braces(file.dialect) && words.text.contains(['{', '}']) {
        return Err("its text has braces, which the source would run as code".to_owned());
    }
    Ok(words.tag())
}

fn computed(file: &SourceFile, content: &Attr, words: &Words) -> Option<String> {
    let whole = file.text.get(content.span.clone())?;
    if !words.title {
        return Some(format!("<meta name=\"description\" {whole}>"));
    }
    let raw = file.text.get(content.value_span.clone()?)?;
    let braced = raw.starts_with('{') && raw.ends_with('}') && !raw.starts_with("{{");
    if has_braces(file.dialect) && braced {
        return Some(format!("<title>{raw}</title>"));
    }
    let inner = raw
        .strip_prefix(['"', '\''])
        .and_then(|raw| raw.strip_suffix(['"', '\'']))?;
    matches!(
        file.dialect,
        Dialect::Template | Dialect::Markdown | Dialect::Svelte
    )
    .then(|| format!("<title>{inner}</title>"))
}

fn stands_alone(file: &SourceFile, head: usize, meta: &Tag) -> bool {
    let start = file.tags.get(head).map_or(0, |head| head.span.end);
    let before = file.text.get(start..meta.span.start).unwrap_or_default();
    let count = |mark: &str| before.matches(mark).count();
    let nested = has_braces(file.dialect) && count("{") > count("}");
    let blocks = [
        ("{#", "{/"),
        ("{% for", "{% endfor"),
        ("{%- for", "{%- endfor"),
        ("{% if", "{% endif"),
        ("{%- if", "{%- endif"),
        ("{{#", "{{/"),
        ("{{ range", "{{ end"),
        ("{{- range", "{{- end"),
        ("{{ if", "{{ end"),
        ("{{- if", "{{- end"),
        ("{{ with", "{{ end"),
        ("{{- with", "{{- end"),
    ];
    let repeated = |tag: &Tag| {
        file.text.get(tag.span.clone()).is_some_and(|written| {
            ["v-for", "v-if", "*ngFor", "*ngIf"]
                .iter()
                .any(|mark| written.contains(mark))
        })
    };
    let mut around = Some(meta);
    while let Some(tag) = around {
        if repeated(tag) {
            return false;
        }
        around = tag.parent.and_then(|parent| file.tags.get(parent));
    }
    !nested
        && blocks
            .iter()
            .all(|(open, close)| count(open) <= count(close))
}

fn from_props(text: &str, prop: &str) -> Option<String> {
    static TAKEN: OnceLock<Option<Regex>> = OnceLock::new();
    let front = text.get(..front_matter_end(text))?;
    let pattern = TAKEN
        .get_or_init(|| {
            Regex::new(r"(?:const|let)\s*\{([^{}]*)\}\s*(?::[^=]*)?=\s*Astro\.props\b").ok()
        })
        .as_ref()?;
    let mut found = pattern
        .captures_iter(front)
        .filter_map(|taken| taken.get(1))
        .flat_map(|names| names.as_str().split(','))
        .filter_map(|part| {
            let name = part.split('=').next()?.trim();
            let (from, to) = name.split_once(':').unwrap_or((name, name));
            (from.trim() == prop).then(|| to.trim().to_owned())
        });
    found.next().filter(|_| found.next().is_none())
}

pub(crate) fn in_head(file: &SourceFile, head: usize, words: &Words) -> Result<String, String> {
    if let Some(from) = words.from.filter(|from| *from != HEADING) {
        let mut metas = file
            .tags
            .iter()
            .filter(|tag| tag.name == "meta" && named(tag, from));
        if let (Some(meta), None) = (metas.next(), metas.next())
            && !meta.conditional
            && stands_alone(file, head, meta)
            && (meta.parent == Some(head) || !has_braces(file.dialect))
            && let Some(content) = meta.attr("content")
        {
            if content.value == Value::Static(words.text.clone()) {
                return literal(file, words);
            }
            if content.value == Value::Dynamic
                && let Some(tag) = computed(file, content, words)
            {
                return Ok(tag);
            }
        }
    }
    let prop = if words.title { "title" } else { "description" };
    if file.dialect == Dialect::Astro
        && let Some(name) = from_props(&file.text, prop)
    {
        return Ok(if words.title {
            format!("<title>{{{name}}}</title>")
        } else {
            format!("<meta name=\"description\" content={{{name}}}>")
        });
    }
    if words.from == Some(HEADING) {
        let mut headings = file.tags.iter().filter(|tag| tag.name == HEADING);
        if let (Some(heading), None) = (headings.next(), headings.next())
            && !heading.text.dynamic
            && squeeze(&heading.text.fixed) == words.text
        {
            return literal(file, words);
        }
    }
    Err(format!("nothing in its layout holds the {prop} of a page"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{from_props, in_head, says_caption};
    use crate::audit::fix::edit::Words;
    use crate::audit::fix::sources::SourceFile;
    use crate::audit::fix::tags::Dialect;

    fn file(name: &str, text: &str) -> SourceFile {
        SourceFile::new(
            PathBuf::from(name),
            name.to_owned(),
            text.to_owned(),
            Dialect::detect(name).unwrap(),
        )
    }

    fn head(name: &str, text: &str, from: Option<&'static str>, said: &str) -> Option<String> {
        let file = file(name, text);
        let head = file.tags.iter().position(|tag| tag.name == "head")?;
        in_head(
            &file,
            head,
            &Words {
                title: true,
                from,
                text: said.to_owned(),
            },
        )
        .ok()
    }

    #[test]
    fn a_bound_description_stays_bound_and_a_loop_is_not_copied() {
        let description = |name: &str, meta: &str| {
            let file = file(name, &format!("<html><head>{meta}</head></html>"));
            let head = file.tags.iter().position(|tag| tag.name == "head").unwrap();
            in_head(
                &file,
                head,
                &Words {
                    title: false,
                    from: Some("og:description"),
                    text: "All about foxes".to_owned(),
                },
            )
            .ok()
        };
        for (name, content) in [
            ("a.vue", ":content=\"desc\""),
            ("a.component.html", "[content]=\"desc\""),
            ("a.svelte", "content={desc}"),
            ("a.njk", "content=\"{{ desc }}\""),
        ] {
            assert_eq!(
                description(
                    name,
                    &format!("<meta property=\"og:description\" {content}>")
                ),
                Some(format!("<meta name=\"description\" {content}>")),
                "{name}"
            );
        }
        for (name, meta) in [
            (
                "a.astro",
                "{all.map((m) => <meta property=\"og:description\" content={m.c}>)}",
            ),
            (
                "a.njk",
                "{% for m in all %}<meta property=\"og:description\" content=\"{{ m.c }}\">{% endfor %}",
            ),
            (
                "a.vue",
                "<meta v-for=\"m in all\" property=\"og:description\" :content=\"m.c\">",
            ),
        ] {
            assert_eq!(description(name, meta), None, "{name}");
        }
    }

    #[test]
    fn a_title_comes_from_where_the_layout_has_it() {
        let og = Some("og:title");
        let layout = |content: &str| {
            format!("<html><head><meta property=\"og:title\" content={content}></head></html>")
        };
        for (name, content, title) in [
            ("a.astro", "{page.title}", "<title>{page.title}</title>"),
            (
                "a.astro",
                "\"Fixed & more\"",
                "<title>Fixed &amp; more</title>",
            ),
            (
                "a.njk",
                "\"{{ page.title }}\"",
                "<title>{{ page.title }}</title>",
            ),
        ] {
            assert_eq!(
                head(name, &layout(content), og, "Fixed & more").as_deref(),
                Some(title),
                "{name} {content}"
            );
        }
        let props = "---\nconst { title: page_title, x = 1 } = Astro.props;\n---\n<html><head></head></html>";
        assert_eq!(
            head("a.astro", props, Some("h1"), "x").as_deref(),
            Some(["<title>{", "page_title", "}</title>"].concat().as_str()),
            "props"
        );
        assert_eq!(from_props(props, "description"), None, "another prop");
        let page = "<html><head></head><body><h1>Hello</h1></body></html>";
        assert_eq!(
            head("a.html", page, Some("h1"), "Hello").as_deref(),
            Some("<title>Hello</title>"),
            "the heading of the same file"
        );
        assert_eq!(
            head("a.html", page, Some("h1"), "Other"),
            None,
            "the heading of another page"
        );
    }

    #[test]
    fn captions_that_are_computed_are_not_copied() {
        let says = |text: &str| {
            let file = file("a.astro", text);
            let image = file.tags.iter().position(|tag| tag.name == "img").unwrap();
            says_caption(&file, image, "A red fox")
        };
        assert!(says(
            "<figure><a><img></a><figcaption>A red <b>fox</b></figcaption></figure>"
        ));
        assert!(!says("<figure><img><figcaption>{x}</figcaption></figure>"));
        assert!(!says(
            "<img><figure><figcaption>A red fox</figcaption></figure>"
        ));
    }
}
