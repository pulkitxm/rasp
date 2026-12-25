use super::page::Page;

const FOLDERS: [&str; 4] = ["_next/static/", "_astro/", "_app/immutable/", "_nuxt/"];

pub(crate) fn bundle_of(page: &Page) -> Option<String> {
    page.elements().find_map(|element| {
        let tag = element.value();
        let url = match tag.name() {
            "script" => tag.attr("src")?,
            "link" => tag.attr("href").filter(|_| {
                tag.attr("rel")
                    .is_some_and(|rel| matches!(rel.trim(), "stylesheet" | "modulepreload"))
            })?,
            _ => return None,
        };
        let path = url.split(['?', '#']).next().unwrap_or_default().trim();
        if path.contains("://") || path.starts_with("//") {
            return None;
        }
        let as_vite_writes =
            tag.attr("type") == Some("module") && tag.attr("crossorigin").is_some();
        let name = path.rsplit('/').next().unwrap_or_default();
        (as_vite_writes || FOLDERS.iter().any(|folder| path.contains(folder)) || is_hashed(name))
            .then(|| path.to_owned())
    })
}

fn is_hashed(name: &str) -> bool {
    let Some((stem, "js" | "mjs" | "css")) = name.rsplit_once('.') else {
        return false;
    };
    let stem = stem.strip_suffix(".min").unwrap_or(stem);
    let end = stem.rsplit(['.', '-']).next().unwrap_or_default();
    if end.len() == stem.len() {
        return false;
    }
    let digits = end.bytes().filter(u8::is_ascii_digit).count();
    let hex = end.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if hex {
        return (8..=64).contains(&end.len()) && digits > 0 && digits < end.len();
    }
    let rises = end
        .as_bytes()
        .windows(2)
        .filter(|pair| matches!(pair, [b'a'..=b'z' | b'0'..=b'9', b'A'..=b'Z']))
        .count();
    let mixed =
        end.bytes().any(|b| b.is_ascii_lowercase()) && end.bytes().any(|b| b.is_ascii_uppercase());
    end.len() == 8
        && end.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && mixed
        && (digits > 0 || rises > 1)
}

#[cfg(test)]
mod tests {
    use super::{Page, bundle_of, is_hashed};

    #[test]
    fn names_with_a_hash_are_told_from_names_with_a_version() {
        for name in [
            "index-DuzSrAbW.js",
            "index-CxwbCcSc.css",
            "main.3f2a91bc.js",
            "app.0f1e2d3c4b5a69788796.min.css",
        ] {
            assert!(is_hashed(name), "{name}");
        }
        for name in [
            "main.js",
            "jquery-3.7.1.min.js",
            "jquery.DataTables.js",
            "jquery.dataTables.min.js",
            "main-20240131.css",
            "three-examples.js",
            "0f1e2d3c.js",
            "font-awesome.css",
            "app.facade.js",
            "photo-DuzSrAbW.png",
        ] {
            assert!(!is_hashed(name), "{name}");
        }
    }

    #[test]
    fn a_page_of_a_bundler_is_known_by_what_it_loads() {
        let of = |html: &str| bundle_of(&Page::parse("a.html", html.to_owned()));
        for html in [
            "<script type=module crossorigin src=/assets/index.js></script>",
            "<link rel=stylesheet href=/_astro/a.css>",
            "<link rel=stylesheet href=main.3f2a91bc.css?v=1>",
        ] {
            assert!(of(html).is_some(), "{html}");
        }
        for html in [
            "<script type=module src=/main.js></script>",
            "<script crossorigin src=https://cdn.example/a.3f2a91bc.js></script>",
            "<link rel=icon href=a.3f2a91bc.css>",
            "<p>x</p>",
        ] {
            assert!(of(html).is_none(), "{html}");
        }
    }
}
