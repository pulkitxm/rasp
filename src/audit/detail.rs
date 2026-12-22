use serde_json::Value;

use super::page::shorten;

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Detail {
    pub(crate) failures: Vec<Failure>,
    pub(crate) images: Vec<SeenImage>,
    pub(crate) screen_height: f64,
    pub(crate) pixel_ratio: f64,
    pub(crate) largest: Option<Largest>,
    pub(crate) origins: Vec<String>,
    pub(crate) fonts: Vec<String>,
    pub(crate) font_origins: Vec<String>,
    pub(crate) complete: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) audit: String,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) spots: Vec<Spot>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Spot {
    pub(crate) path: Option<String>,
    pub(crate) selector: Option<String>,
    pub(crate) snippet: Option<String>,
    pub(crate) url: Option<String>,
    pub(crate) explanation: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct SeenImage {
    pub(crate) url: String,
    pub(crate) path: String,
    pub(crate) selector: String,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) css: bool,
    pub(crate) lazy: bool,
    pub(crate) cropped: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Largest {
    pub(crate) path: String,
    pub(crate) selector: String,
    pub(crate) hinted: bool,
    pub(crate) eager: bool,
}

fn text(value: &Value, pointer: &str) -> Option<String> {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn number(value: &Value, pointer: &str) -> f64 {
    value
        .pointer(pointer)
        .and_then(Value::as_f64)
        .unwrap_or_default()
}

fn plain(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        let link = after
            .split_once("](")
            .and_then(|(label, tail)| tail.split_once(')').map(|(_, tail)| (label, tail)));
        match link {
            Some((label, tail)) if !label.contains(']') => {
                if !label.starts_with("Learn") {
                    out.push_str(label);
                }
                rest = tail
                    .strip_prefix('.')
                    .filter(|_| label.starts_with("Learn"))
                    .unwrap_or(tail);
            }
            _ => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn spot(item: &Value) -> Option<Spot> {
    let node = [item.get("node"), item.get("source"), Some(item)]
        .into_iter()
        .flatten()
        .find(|node| node.get("type").and_then(Value::as_str) == Some("node"));
    let url = ["url", "href", "origin"]
        .iter()
        .find_map(|key| item.get(*key).and_then(Value::as_str))
        .map(str::to_owned)
        .or_else(|| text(item, "/source/url"));
    if node.is_none() && url.is_none() {
        return None;
    }
    Some(Spot {
        path: node.and_then(|node| text(node, "/path")),
        selector: node.and_then(|node| text(node, "/selector")),
        snippet: node
            .and_then(|node| text(node, "/snippet"))
            .map(|snippet| shorten(&snippet)),
        explanation: node
            .and_then(|node| text(node, "/explanation"))
            .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" ")),
        url,
    })
}

fn collect(details: &Value, out: &mut Vec<Spot>) {
    let Some(items) = details.get("items").and_then(Value::as_array) else {
        return;
    };
    for item in items {
        if let Some(inner) = item.get("value").filter(|value| value.is_object()) {
            collect(inner, out);
        } else if item.get("items").is_some_and(Value::is_array) {
            collect(item, out);
        } else if let Some(spot) = spot(item)
            && !out.contains(&spot)
        {
            out.push(spot);
        }
    }
}

fn failure(report: &Value, id: &str) -> Option<Failure> {
    let audit = report.get("audits")?.get(id)?;
    let score = audit.get("score")?.as_f64()?;
    let mode = audit.get("scoreDisplayMode").and_then(Value::as_str);
    let limit = match mode {
        Some("binary") => 1.0,
        Some("numeric" | "metricSavings") => 0.9,
        _ => return None,
    };
    if score >= limit {
        return None;
    }
    let mut spots = Vec::new();
    if id != "network-dependency-tree-insight"
        && let Some(details) = audit.get("details")
    {
        collect(details, &mut spots);
    }
    Some(Failure {
        audit: id.to_owned(),
        title: plain(&text(audit, "/title").unwrap_or_default()),
        description: plain(&text(audit, "/description").unwrap_or_default()),
        spots,
    })
}

fn failures(report: &Value) -> Vec<Failure> {
    let mut found: Vec<Failure> = Vec::new();
    let categories = report.get("categories").and_then(Value::as_object);
    for reference in categories
        .into_iter()
        .flat_map(|categories| categories.values())
        .filter_map(|category| category.get("auditRefs").and_then(Value::as_array))
        .flatten()
    {
        let group = reference.get("group").and_then(Value::as_str);
        if matches!(group, Some("metrics" | "hidden")) {
            continue;
        }
        let Some(id) = reference.get("id").and_then(Value::as_str) else {
            continue;
        };
        if found.iter().any(|failure| failure.audit == id) {
            continue;
        }
        found.extend(failure(report, id));
    }
    found
}

fn largest(report: &Value) -> Option<Largest> {
    let items = report
        .pointer("/audits/lcp-discovery-insight/details/items")?
        .as_array()?;
    let says = |name: &str| {
        items.iter().any(|item| {
            item.pointer(&format!("/items/{name}/value"))
                .and_then(Value::as_bool)
                == Some(true)
        })
    };
    let node = items
        .iter()
        .find(|item| item.get("type").and_then(Value::as_str) == Some("node"))?;
    Some(Largest {
        path: text(node, "/path")?,
        selector: text(node, "/selector").unwrap_or_default(),
        hinted: says("priorityHinted"),
        eager: says("eagerlyLoaded"),
    })
}

fn origins(report: &Value) -> Vec<String> {
    let sections = report
        .pointer("/audits/network-dependency-tree-insight/details/items")
        .and_then(Value::as_array);
    sections
        .into_iter()
        .flatten()
        .filter_map(|section| section.pointer("/value/items").and_then(Value::as_array))
        .flatten()
        .filter(|item| item.get("wastedMs").is_some())
        .filter_map(|item| text(item, "/origin"))
        .collect()
}

fn fonts(report: &Value) -> Vec<(String, f64)> {
    report
        .pointer("/audits/network-requests/details/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| item.get("resourceType").and_then(Value::as_str) == Some("Font"))
        .filter_map(|item| Some((text(item, "/url")?, number(item, "/networkRequestTime"))))
        .collect()
}

pub(crate) fn origin_of(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .filter(url::Url::has_host)
        .map(|url| url.origin().ascii_serialization())
}

pub(crate) fn read(report: &Value) -> Detail {
    let fonts = fonts(report);
    let paint = number(
        report,
        "/audits/metrics/details/items/0/observedLargestContentfulPaint",
    );
    let mut font_origins: Vec<String> =
        fonts.iter().filter_map(|(url, _)| origin_of(url)).collect();
    font_origins.sort();
    font_origins.dedup();
    let mut early: Vec<String> = fonts
        .into_iter()
        .filter(|(_, at)| *at < paint)
        .map(|(url, _)| url)
        .collect();
    early.sort();
    early.dedup();
    Detail {
        failures: failures(report),
        largest: largest(report),
        origins: origins(report),
        fonts: early,
        font_origins,
        ..Detail::default()
    }
}

pub(crate) fn add_artifacts(detail: &mut Detail, artifacts: &Value) {
    detail.screen_height = number(artifacts, "/ViewportDimensions/innerHeight");
    detail.pixel_ratio = number(artifacts, "/ViewportDimensions/devicePixelRatio");
    let Some(images) = artifacts.get("ImageElements").and_then(Value::as_array) else {
        return;
    };
    detail.complete = detail.screen_height > 0.0;
    detail.images = images
        .iter()
        .filter_map(|image| {
            Some(SeenImage {
                url: text(image, "/src")?,
                path: text(image, "/node/devtoolsNodePath")?,
                selector: text(image, "/node/selector").unwrap_or_default(),
                top: number(image, "/clientRect/top"),
                width: number(image, "/displayedWidth"),
                height: number(image, "/displayedHeight"),
                css: image.get("isCss").and_then(Value::as_bool) == Some(true),
                lazy: text(image, "/loading").as_deref() == Some("lazy"),
                cropped: text(image, "/computedStyles/objectFit").as_deref() == Some("cover"),
            })
        })
        .collect();
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{add_artifacts, plain, read};

    #[test]
    fn markdown_links_become_text() {
        assert_eq!(
            plain("Use `x`. [Learn more about x](https://a.test/x)."),
            "Use `x`.",
            "learn more"
        );
        assert_eq!(
            plain("[preconnect](https://a.test/) hints [a] help"),
            "preconnect hints [a] help",
            "links"
        );
    }

    #[test]
    fn failing_audits_carry_their_elements() {
        let report = json!({
            "categories": { "accessibility": { "auditRefs": [
                { "id": "image-alt", "weight": 10, "group": "a11y" },
                { "id": "fine", "weight": 1 },
                { "id": "manual", "weight": 0 },
                { "id": "largest-contentful-paint", "group": "metrics" }
            ] } },
            "audits": {
                "image-alt": { "score": 0, "scoreDisplayMode": "binary", "title": "No alt", "description": "Add it. [Learn](https://x.test).",
                    "details": { "type": "table", "items": [ { "node": { "type": "node", "path": "1,HTML", "selector": "img", "snippet": "<img>", "explanation": "Fix any:\n  a\n  b" } } ] } },
                "fine": { "score": 1, "scoreDisplayMode": "binary" },
                "manual": { "score": null, "scoreDisplayMode": "manual" },
                "largest-contentful-paint": { "score": 0, "scoreDisplayMode": "numeric" },
                "lcp-discovery-insight": { "score": 0, "details": { "items": [
                    { "type": "checklist", "items": { "priorityHinted": { "value": false }, "eagerlyLoaded": { "value": true } } },
                    { "type": "node", "path": "1,HTML,1,BODY,0,IMG", "selector": "body > img" }
                ] } },
                "network-dependency-tree-insight": { "score": 0, "details": { "items": [
                    { "type": "list-section", "value": { "type": "network-tree", "chains": {} } },
                    { "type": "list-section", "value": { "type": "table", "items": [ { "origin": "https://cdn.test", "wastedMs": 300 } ] } }
                ] } },
                "metrics": { "details": { "items": [ { "observedLargestContentfulPaint": 500 } ] } },
                "network-requests": { "details": { "items": [
                    { "url": "https://a.test/a.woff2", "resourceType": "Font", "networkRequestTime": 100 },
                    { "url": "https://a.test/b.woff2", "resourceType": "Font", "networkRequestTime": 900 }
                ] } }
            }
        });
        let mut detail = read(&report);
        assert_eq!(detail.failures.len(), 1, "{detail:?}");
        assert_eq!(detail.failures[0].description, "Add it.", "description");
        assert_eq!(
            detail.failures[0].spots[0].explanation.as_deref(),
            Some("Fix any: a b"),
            "explanation"
        );
        let largest = detail.largest.clone().unwrap();
        assert!(!largest.hinted && largest.eager, "largest");
        assert_eq!(detail.origins, ["https://cdn.test"], "origins");
        assert_eq!(detail.fonts, ["https://a.test/a.woff2"], "early fonts");
        add_artifacts(
            &mut detail,
            &json!({
                "ViewportDimensions": { "innerHeight": 800, "devicePixelRatio": 2 },
                "ImageElements": [ { "src": "http://x/a.png", "displayedWidth": 10, "displayedHeight": 5, "clientRect": { "top": 900 }, "loading": "auto", "isCss": false, "node": { "devtoolsNodePath": "1,HTML,1,BODY,0,IMG", "selector": "img" } } ]
            }),
        );
        assert!(detail.complete, "artifacts");
        assert_eq!(detail.images[0].top, 900.0, "top");
    }
}
