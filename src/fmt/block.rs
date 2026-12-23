use std::ops::Range;

const TAGS: [&str; 2] = ["script", "style"];

fn bodies(text: &str, tag: &str) -> Vec<Range<usize>> {
    let opens = format!("<{tag}");
    text.match_indices(&format!("</{tag}"))
        .filter_map(|(end, _)| {
            let tag = text.get(..end)?.rfind(&opens)?;
            let start = tag + text.get(tag..end)?.find('>')? + 1;
            Some(start..end)
        })
        .collect()
}

fn front_matter(text: &str) -> Option<Range<usize>> {
    let start = text.find("---")? + 3;
    let end = start + text.get(start..)?.find("\n---")?;
    text.get(..start - 3)?
        .trim()
        .is_empty()
        .then_some(start..end)
}

fn header(code: &str) -> &str {
    let mut rest = code.trim_start();
    loop {
        let comment = if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |end| end + 2)
        } else {
            return code.get(..code.len() - rest.len()).unwrap_or_default();
        };
        rest = rest.get(comment..).unwrap_or_default().trim_start();
    }
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, value) = tag.split_once(&format!(" {name}="))?;
    let value = value.trim_start_matches(['"', '\'']);
    value.split(['"', '\'', ' ', '>', '\n']).next()
}

pub(super) fn is_foreign(text: &str, body: &Range<usize>) -> bool {
    let before = text.get(..body.start).unwrap_or_default();
    let tag = before
        .rfind('<')
        .and_then(|start| before.get(start..))
        .unwrap_or_default();
    let tag = tag.replace(" =", "=").replace("= ", "=");
    let tag = tag.as_str();
    let is_flow = header(text.get(body.clone()).unwrap_or_default()).contains("@flow");
    let is_postcss = matches!(attribute(tag, "lang"), Some("postcss" | "pcss"));
    let is_other_style = tag.starts_with("<style")
        && attribute(tag, "type").is_some_and(|kind| !matches!(kind, "" | "text/css"));
    is_flow || is_postcss || is_other_style
}

pub(super) fn tag_of(ext: &str) -> &'static str {
    if matches!(ext, "css" | "scss" | "less" | "pcss" | "postcss") {
        "style"
    } else {
        "script"
    }
}

pub(super) fn of(text: &str, tag: &str) -> Vec<Range<usize>> {
    bodies(text, tag)
        .into_iter()
        .filter(|body| !is_foreign(text, body))
        .collect()
}

pub(super) fn is_whole(text: &str, tag: &str, code: &str) -> bool {
    let bare = |text: &str| text.replace('\r', "").trim().to_owned();
    let code = bare(code);
    of(text, tag)
        .into_iter()
        .filter_map(|body| text.get(body))
        .any(|body| bare(body) == code)
}

pub(super) enum Place {
    At(usize),
    Elsewhere,
    Unknown,
}

pub(super) fn place(text: &str, code: &str) -> Place {
    let blocks: Vec<Range<usize>> = TAGS
        .iter()
        .flat_map(|tag| bodies(text, tag))
        .chain(front_matter(text))
        .collect();
    let mut found = Place::Unknown;
    for (at, _) in text.match_indices(code) {
        let block = blocks.iter().find(|body| body.contains(&at));
        if block.is_some_and(|body| !is_foreign(text, body)) {
            return Place::At(at);
        }
        found = Place::Elsewhere;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Place, is_whole, place};

    #[test]
    fn a_block_is_found_behind_a_comment_that_names_its_tag() {
        let text = "<!-- a <style> tag -->\n<style>\na {\n</style>\n";
        assert!(is_whole(text, "style", "a {"));
        assert!(!is_whole(text, "style", "a"));
        assert!(matches!(place(text, "\na {\n"), Place::At(30)));
    }

    #[test]
    fn code_in_a_block_of_another_name_is_elsewhere() {
        let text = "<custom lang=\"js\">\nconst = ;\n</custom>\n<script>\nlet a\n</script>\n";
        assert!(matches!(place(text, "\nconst = ;\n"), Place::Elsewhere));
        assert!(matches!(place(text, "\nlet a\n"), Place::At(_)));
        assert!(matches!(place(text, "other"), Place::Unknown));
        for tag in [
            "<style lang=\"postcss\">",
            "<style scoped lang='pcss'>",
            "<style lang = \"postcss\">",
            "<style type=\"text/scss\">",
        ] {
            let text = format!("{tag}\na {{\n</style>\n");
            assert!(matches!(place(&text, "\na {\n"), Place::Elsewhere), "{tag}");
        }
        let plain = "<style type=\"text/css\" lang=\"scss\">\na {\n</style>\n";
        assert!(matches!(place(plain, "\na {\n"), Place::At(_)));
        let doc = "<script>\n/**\n  Text\n  @flow\n*/\ntype = 1\n</script>\n";
        let code = "\n/**\n  Text\n  @flow\n*/\ntype = 1\n";
        assert!(matches!(place(doc, code), Place::Elsewhere));
        let flow = "<script>\n// @flow\ntype = 1\n</script>\n";
        assert!(matches!(
            place(flow, "\n// @flow\ntype = 1\n"),
            Place::Elsewhere
        ));
        let astro = "---\nconst b = ;\n---\n<p>a</p>\n";
        assert!(matches!(place(astro, "const b = ;"), Place::At(4)));
    }
}
