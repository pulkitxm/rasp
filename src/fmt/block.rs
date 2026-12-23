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

pub(super) fn tag_of(ext: &str) -> &'static str {
    if matches!(ext, "css" | "scss" | "less") {
        "style"
    } else {
        "script"
    }
}

pub(super) fn holding(text: &str, tag: &str, code: &str) -> Vec<Range<usize>> {
    let (mut with, without): (Vec<_>, Vec<_>) = bodies(text, tag).into_iter().partition(|body| {
        text.get(body.clone())
            .is_some_and(|body| body.contains(code.trim()))
    });
    with.extend(without);
    with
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
        if blocks.iter().any(|body| body.contains(&at)) {
            return Place::At(at);
        }
        found = Place::Elsewhere;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Place, holding, place};

    #[test]
    fn a_block_is_found_behind_a_comment_that_names_its_tag() {
        let text = "<!-- a <style> tag -->\n<style>\na {\n</style>\n";
        let bodies = holding(text, "style", "a {");
        assert_eq!(
            bodies
                .iter()
                .map(|body| text.get(body.clone()).unwrap())
                .collect::<Vec<_>>(),
            ["\na {\n"]
        );
        assert!(matches!(place(text, "\na {\n"), Place::At(30)));
    }

    #[test]
    fn code_in_a_block_of_another_name_is_elsewhere() {
        let text = "<custom lang=\"js\">\nconst = ;\n</custom>\n<script>\nlet a\n</script>\n";
        assert!(matches!(place(text, "\nconst = ;\n"), Place::Elsewhere));
        assert!(matches!(place(text, "\nlet a\n"), Place::At(_)));
        assert!(matches!(place(text, "other"), Place::Unknown));
        let astro = "---\nconst b = ;\n---\n<p>a</p>\n";
        assert!(matches!(place(astro, "const b = ;"), Place::At(4)));
    }
}
