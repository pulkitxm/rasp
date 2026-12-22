use std::path::Path;

use super::parse;

fn attribute<'t>(tag: &'t str, name: &str) -> Option<&'t str> {
    let mut rest = tag;
    loop {
        let at = rest.find(name)?;
        let before = rest.get(..at).and_then(|s| s.chars().next_back());
        let after = rest.get(at + name.len()..)?;
        rest = after;
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.trim_start().strip_prefix('=').map(str::trim_start) else {
            continue;
        };
        return match value.chars().next() {
            Some(quote @ ('"' | '\'')) => value.get(1..).and_then(|v| v.split(quote).next()),
            _ => value.split([' ', '\t', '\n', '\r', '>']).next(),
        };
    }
}

fn without_comments(source: &str) -> String {
    let mut out = String::new();
    let mut rest = source;
    while let Some((head, tail)) = rest.split_once("<!--") {
        out.push_str(head);
        rest = tail.split_once("-->").map_or("", |(_, after)| after);
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) scripts: Vec<String>,
    pub(crate) globs: Vec<Vec<String>>,
}

pub(crate) fn page(source: &str) -> Page {
    let source = without_comments(source);
    let mut page = Page::default();
    for block in parse::script_blocks(&source) {
        let head = source.get(..block.0).unwrap_or("");
        let tag = head
            .to_ascii_lowercase()
            .rfind("<script")
            .and_then(|at| head.get(at + "<script".len()..))
            .unwrap_or("");
        if let Some(src) = attribute(tag, "src") {
            page.scripts.push(src.to_owned());
        } else if attribute(tag, "type") == Some("module") {
            let body = source.get(block.0..block.1).unwrap_or("");
            let module = parse::parse(Path::new("inline.tsx"), body, false);
            page.scripts
                .extend(module.imports.into_iter().map(|import| import.specifier));
            page.globs
                .extend(module.globs.into_iter().map(|glob| glob.patterns));
        }
    }
    page.scripts
        .retain(|src| !src.is_empty() && !src.starts_with("//") && !src.contains("://"));
    page
}

#[cfg(test)]
mod tests {
    use super::page;

    #[test]
    fn finds_module_scripts() {
        let html = "<!-- <script src=\"/old.js\"></script> -->\n<script type=\"module\" data-src=x src='/src/app.tsx'></script>\n<script type=module>import './boot.js'; import('./lazy.js'); import.meta.glob(['./t/*.ts'])</script>\n<script src=https://cdn.example.com/x.js></script>\n<script src=/src/plain.js defer></script><script>var a</script>";
        let page = page(html);
        assert_eq!(
            page.scripts,
            ["/src/app.tsx", "./boot.js", "./lazy.js", "/src/plain.js"]
        );
        assert_eq!(page.globs, [["./t/*.ts"]]);
    }
}
