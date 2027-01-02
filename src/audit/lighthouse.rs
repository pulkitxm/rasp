use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use anyhow::{Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::config::{CATEGORIES, FormFactor};
use super::live::{Headers, another_page, another_query, sent_to};
use super::problem::{Audits, Problem, minor, problems, unscored};
use super::runtime::Runtime;
use super::static_audit::printable;
use super::worker::Worker;

pub(crate) const LEFT_FOR_NOWHERE: &str = "it leaves for an address that Chrome could not open";

pub(crate) const METRIC_AUDITS: [(&str, &str); 6] = [
    ("lcp", "largest-contentful-paint"),
    ("cls", "cumulative-layout-shift"),
    ("inp", "interaction-to-next-paint"),
    ("tbt", "total-blocking-time"),
    ("fcp", "first-contentful-paint"),
    ("si", "speed-index"),
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Resource {
    pub(crate) size: f64,
    pub(crate) count: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Measurement {
    pub(crate) scores: BTreeMap<String, f64>,
    pub(crate) metrics: BTreeMap<String, f64>,
    pub(crate) resources: BTreeMap<String, Resource>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Origin {
    pub(crate) url: String,
    pub(crate) crossorigin: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Hints {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) preconnect: Vec<Origin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) unminified: Vec<String>,
}

impl Hints {
    pub(crate) const fn is_empty(&self) -> bool {
        self.preconnect.is_empty() && self.unminified.is_empty()
    }

    fn of(report: &Value) -> Self {
        Self {
            preconnect: preconnect(report),
            unminified: unminified(report),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Run {
    pub(crate) measurement: Measurement,
    pub(crate) lighthouse_version: Option<String>,
    pub(crate) moved: Option<String>,
    pub(crate) warnings: Vec<String>,
    pub(crate) problems: Vec<Problem>,
    pub(crate) minor: Vec<Problem>,
    pub(crate) unscored: BTreeMap<String, String>,
    pub(crate) audits: Audits,
    pub(crate) requested: BTreeSet<String>,
    pub(crate) served: BTreeSet<String>,
    pub(crate) elsewhere: BTreeSet<String>,
    pub(crate) hints: Hints,
}

#[derive(Debug)]
pub(crate) struct Refused(pub(crate) String);

impl std::fmt::Display for Refused {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

fn number(value: &Value) -> Option<f64> {
    value.as_f64()
}

fn resource_kind(network_type: &str) -> &'static str {
    match network_type {
        "Document" => "document",
        "Script" => "script",
        "Stylesheet" => "stylesheet",
        "Image" => "image",
        "Media" => "media",
        "Font" => "font",
        _ => "other",
    }
}

fn host(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
}

fn resources_from_network(report: &Value) -> BTreeMap<String, Resource> {
    let mut resources: BTreeMap<String, Resource> = BTreeMap::new();
    let Some(items) = report
        .pointer("/audits/network-requests/details/items")
        .and_then(Value::as_array)
    else {
        return resources;
    };
    let main = report
        .get("finalDisplayedUrl")
        .or_else(|| report.get("finalUrl"))
        .and_then(Value::as_str)
        .and_then(host);
    for item in items {
        let size = item.get("transferSize").and_then(number).unwrap_or(0.0);
        let kind = item
            .get("resourceType")
            .and_then(Value::as_str)
            .map_or("other", resource_kind);
        let third_party = item
            .get("url")
            .and_then(Value::as_str)
            .and_then(host)
            .is_some_and(|h| main.as_deref().is_some_and(|m| m != h));
        let mut kinds = vec!["total", kind];
        if third_party {
            kinds.push("third-party");
        }
        for key in kinds {
            let entry = resources.entry(key.to_owned()).or_default();
            entry.size += size;
            entry.count += 1.0;
        }
    }
    resources
}

fn served(item: &Value) -> bool {
    item.get("statusCode")
        .and_then(Value::as_u64)
        .is_some_and(|status| (200..300).contains(&status))
}

fn requested(report: &Value, origin: &str, counts: fn(&Value) -> bool) -> BTreeSet<String> {
    report
        .pointer("/audits/network-requests/details/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| counts(item))
        .filter_map(|item| item.get("url")?.as_str()?.strip_prefix(origin))
        .filter_map(|path| path.split(['?', '#']).next())
        .filter(|path| path.starts_with('/'))
        .map(str::to_owned)
        .collect()
}

fn elsewhere(report: &Value, origin: &str) -> BTreeSet<String> {
    report
        .pointer("/audits/network-requests/details/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|item| {
            !matches!(
                item.get("resourceType").and_then(Value::as_str),
                Some("Ping" | "Preflight" | "WebSocket" | "CSPViolationReport")
            )
        })
        .filter_map(|item| url::Url::parse(item.get("url")?.as_str()?).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .filter(|url| url.origin().ascii_serialization() != origin)
        .map(String::from)
        .collect()
}

fn preconnect(report: &Value) -> Vec<Origin> {
    let loads_fonts = |origin: &str| {
        report
            .pointer("/audits/network-requests/details/items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|item| item.get("resourceType").and_then(Value::as_str) == Some("Font"))
            .filter_map(|item| item.get("url")?.as_str())
            .any(|url| url.starts_with(&format!("{origin}/")))
    };
    let mut found: Vec<Origin> = Vec::new();
    for item in report
        .pointer("/audits/network-dependency-tree-insight/details/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|section| section.pointer("/value/items")?.as_array())
        .flatten()
        .filter(|item| item.get("wastedMs").is_some())
    {
        let Some(url) = item.get("origin").and_then(Value::as_str) else {
            continue;
        };
        let url = url.trim_end_matches('/');
        if found.iter().all(|known| known.url != url) {
            found.push(Origin {
                crossorigin: loads_fonts(url),
                url: url.to_owned(),
            });
        }
    }
    found
}

fn unminified(report: &Value) -> Vec<String> {
    ["unminified-css", "unminified-javascript"]
        .iter()
        .filter_map(|audit| {
            report
                .pointer(&format!("/audits/{audit}/details/items"))?
                .as_array()
        })
        .flatten()
        .filter_map(|item| Some(item.get("url")?.as_str()?.to_owned()))
        .collect()
}

fn moved(report: &Value) -> Option<String> {
    let address = |name: &str| url::Url::parse(report.get(name)?.as_str()?).ok();
    let asked = address("requestedUrl")?;
    let shown = address("finalDisplayedUrl")?;
    if another_page(&asked, &shown) {
        return Some(shown.to_string());
    }
    address("loadedUrl")
        .filter(|loaded| another_page(&asked, loaded) || another_query(&asked, loaded))
        .map(String::from)
}

fn clean(value: &mut Value) {
    match value {
        Value::String(text) if text.contains(char::is_control) => {
            *text = printable(std::mem::take(text));
        }
        Value::Array(items) => items.iter_mut().for_each(clean),
        Value::Object(entries) => entries.values_mut().for_each(clean),
        _ => {}
    }
}

fn network_error(report: &Value) -> Option<&str> {
    let said = [
        report.pointer("/unreached/error"),
        report.pointer("/runtimeError/message"),
    ];
    said.into_iter().flatten().find_map(|text| {
        let (_, name) = text.as_str()?.split_once("net::")?;
        name.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .next()
    })
}

fn unreached(report: &Value) -> Option<(String, bool)> {
    let found = |key: &str| report.pointer(&format!("/unreached/{key}"));
    let host = report
        .get("requestedUrl")
        .and_then(Value::as_str)
        .and_then(|url| url::Url::parse(url).ok())
        .map_or_else(String::new, |url| super::live::origin(&url));
    if let Some(seconds) = found("silent").and_then(Value::as_u64) {
        return Some((
            format!("the server did not answer within {seconds} seconds"),
            false,
        ));
    }
    if found("download").and_then(Value::as_bool) == Some(true) {
        let kind = found("type")
            .and_then(Value::as_str)
            .map_or_else(String::new, |kind| format!(" ({kind})"));
        return Some((
            format!("the server sends it as a download{kind} and not as a page"),
            true,
        ));
    }
    if let Some(status @ (204 | 205)) = found("status").and_then(Value::as_u64) {
        return Some((
            format!("the server answers with status {status}, which comes without a page"),
            true,
        ));
    }
    let name = network_error(report)?;
    Some(match name {
        "ERR_TOO_MANY_REDIRECTS" => (
            "it redirects again and again and never ends on a page".to_owned(),
            true,
        ),
        "ERR_CONTENT_DECODING_FAILED" => (
            "the answer is not compressed in the way its Content-Encoding header says".to_owned(),
            true,
        ),
        "ERR_CONTENT_LENGTH_MISMATCH" | "ERR_INCOMPLETE_CHUNKED_ENCODING" => (
            "the connection ended before the whole page had arrived".to_owned(),
            false,
        ),
        "ERR_CONNECTION_REFUSED" => (format!("nothing listens at {host}"), false),
        "ERR_NAME_NOT_RESOLVED" => (format!("the name of {host} leads to no server"), false),
        "ERR_EMPTY_RESPONSE" | "ERR_CONNECTION_RESET" | "ERR_CONNECTION_CLOSED" => (
            "the server closed the connection without an answer".to_owned(),
            false,
        ),
        _ if name.starts_with("ERR_CERT") => (
            format!("Chrome does not trust the certificate of {host} ({name})"),
            true,
        ),
        _ => (format!("Chrome cannot open it ({name})"), false),
    })
}

fn fled(report: &Value) -> bool {
    report
        .get("finalDisplayedUrl")
        .and_then(Value::as_str)
        .is_some_and(|url| url.starts_with("chrome-error:"))
}

fn load_error(report: &Value) -> Option<anyhow::Error> {
    let said = report.pointer("/runtimeError/message")?.as_str()?;
    let code = report.pointer("/runtimeError/code").and_then(Value::as_str);
    let (reason, stays) = unreached(report).unwrap_or_else(|| match code {
        Some("NO_FCP") if fled(report) => (LEFT_FOR_NOWHERE.to_owned(), false),
        Some("NO_FCP") => (
            "it did not paint anything, so there is nothing to measure".to_owned(),
            false,
        ),
        _ => (
            said.to_owned(),
            matches!(code, Some("ERRORED_DOCUMENT_REQUEST" | "NOT_HTML")),
        ),
    });
    let text = format!("Lighthouse could not load the page: {reason}");
    Some(if stays {
        Refused(text).into()
    } else {
        anyhow!(text)
    })
}

pub(crate) fn parse_report(report: &Value) -> Result<Run> {
    if let Some(error) = load_error(report) {
        return Err(error);
    }
    let mut measurement = Measurement::default();
    for category in CATEGORIES {
        if let Some(score) = report
            .pointer(&format!("/categories/{category}/score"))
            .and_then(number)
        {
            _ = measurement.scores.insert(category.to_owned(), score);
        }
    }
    if measurement.scores.is_empty() {
        bail!("the Lighthouse report has no category scores");
    }
    for (key, audit) in METRIC_AUDITS {
        if let Some(value) = report
            .pointer(&format!("/audits/{audit}/numericValue"))
            .and_then(number)
        {
            _ = measurement.metrics.insert(key.to_owned(), value);
        }
    }
    match report
        .pointer("/audits/resource-summary/details/items")
        .and_then(Value::as_array)
    {
        Some(items) if !items.is_empty() => {
            for item in items {
                let Some(kind) = item.get("resourceType").and_then(Value::as_str) else {
                    continue;
                };
                _ = measurement.resources.insert(
                    kind.to_owned(),
                    Resource {
                        size: item.get("transferSize").and_then(number).unwrap_or(0.0),
                        count: item.get("requestCount").and_then(number).unwrap_or(0.0),
                    },
                );
            }
        }
        _ => measurement.resources = resources_from_network(report),
    }
    let origin = |names: [&str; 2]| {
        names
            .iter()
            .find_map(|name| url::Url::parse(report.get(name)?.as_str()?).ok())
            .map_or_else(String::new, |url| url.origin().ascii_serialization())
    };
    let asked = origin(["requestedUrl", "finalDisplayedUrl"]);
    let origin = origin(["finalDisplayedUrl", "finalUrl"]);
    let (problems, mut audits) = problems(report, &origin);
    Ok(Run {
        minor: minor(report, &origin, &problems, &mut audits),
        unscored: unscored(report),
        problems,
        audits,
        requested: requested(report, &asked, |_| true),
        served: requested(report, &asked, served),
        elsewhere: elsewhere(report, &asked),
        moved: moved(report),
        hints: Hints::of(report),
        measurement,
        lighthouse_version: report
            .get("lighthouseVersion")
            .and_then(Value::as_str)
            .map(str::to_owned),
        warnings: report
            .get("runWarnings")
            .and_then(Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            }),
    })
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Options<'a> {
    pub(crate) runtime: &'a Runtime,
    pub(crate) headers: &'a Headers,
    pub(crate) timeout: Duration,
}

fn request(url: &str, form_factor: FormFactor, options: &Options<'_>) -> Result<Value> {
    let headers = options.headers;
    let mut request = serde_json::json!({
        "url": url,
        "desktop": form_factor == FormFactor::Desktop,
        "within": options.timeout.as_secs(),
    });
    let address = url::Url::parse(url)?;
    if headers.go_to(&address)
        && let Some(fields) = request.as_object_mut()
    {
        drop(fields.insert("headers".to_owned(), headers.json()));
        drop(fields.insert("origins".to_owned(), sent_to(&address).into()));
    }
    Ok(request)
}

impl Run {
    fn redact(&mut self, headers: &Headers) {
        if headers.is_empty() {
            return;
        }
        let hide = |text: &mut String| *text = headers.redact(text);
        self.warnings.iter_mut().for_each(hide);
        self.moved.iter_mut().for_each(hide);
        self.unscored.values_mut().for_each(hide);
        let problems = self.problems.iter_mut().chain(&mut self.minor);
        for place in problems.flat_map(|p| &mut p.places) {
            [
                &mut place.element,
                &mut place.selector,
                &mut place.resource,
                &mut place.message,
            ]
            .into_iter()
            .flatten()
            .for_each(hide);
        }
    }
}

pub(crate) fn run_once(
    worker: &mut Option<Worker>,
    options: &Options<'_>,
    url: &str,
    form_factor: FormFactor,
) -> Result<Run> {
    let mut current = match worker.take().filter(|worker| !worker.worn_out()) {
        Some(worker) => worker,
        None => Worker::start(options.runtime)?,
    };
    let request = request(url, form_factor, options)?;
    let run = current
        .ask(&request, options.timeout)
        .and_then(|mut report| {
            clean(&mut report);
            parse_report(&report)
        });
    match run {
        Ok(mut run) => {
            *worker = Some(current);
            run.redact(options.headers);
            Ok(run)
        }
        Err(error) if error.downcast_ref::<Refused>().is_some() => {
            *worker = Some(current);
            Err(Refused(options.headers.redact(&error.to_string())).into())
        }
        Err(error) => Err(anyhow!(
            "{url} ({}): {}",
            form_factor.name(),
            options.headers.redact(&format!("{error:#}"))
        )),
    }
}

pub(crate) fn median_of(values: &mut [f64]) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len().div_euclid(2);
    let upper = *values.get(middle)?;
    if values.len().is_multiple_of(2) {
        values
            .get(middle.wrapping_sub(1))
            .map(|lower| f64::midpoint(*lower, upper))
    } else {
        Some(upper)
    }
}

fn median_map<T>(
    runs: &[Measurement],
    pick: impl Fn(&Measurement) -> &BTreeMap<String, T>,
    value: impl Fn(&T) -> f64,
) -> BTreeMap<String, f64> {
    let mut keys: Vec<&String> = runs.iter().flat_map(|r| pick(r).keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter_map(|key| {
            let mut values: Vec<f64> = runs
                .iter()
                .filter_map(|run| pick(run).get(key).map(&value))
                .collect();
            median_of(&mut values).map(|median| (key.clone(), median))
        })
        .collect()
}

pub(crate) fn median(runs: &[Measurement]) -> Measurement {
    let sizes = median_map(runs, |r| &r.resources, |r| r.size);
    let counts = median_map(runs, |r| &r.resources, |r| r.count);
    Measurement {
        scores: median_map(runs, |r| &r.scores, |v| *v),
        metrics: median_map(runs, |r| &r.metrics, |v| *v),
        resources: sizes
            .into_iter()
            .map(|(key, size)| {
                let count = counts.get(&key).copied().unwrap_or(0.0);
                (key, Resource { size, count })
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{LEFT_FOR_NOWHERE, Measurement, Resource, median, median_of, parse_report};

    #[test]
    fn parses_scores_metrics_and_resource_summary() {
        let report = json!({
            "lighthouseVersion": "13.9.0",
            "categories": { "performance": { "score": 0.91 }, "seo": { "score": 1 }, "accessibility": { "score": null } },
            "audits": {
                "largest-contentful-paint": { "numericValue": 1800.5 },
                "cumulative-layout-shift": { "numericValue": 0.02 },
                "resource-summary": { "details": { "items": [
                    { "resourceType": "script", "requestCount": 3, "transferSize": 12000 },
                    { "resourceType": "total", "requestCount": 9, "transferSize": 50000 }
                ] } }
            }
        });
        let run = parse_report(&report).unwrap();
        assert_eq!(run.lighthouse_version.as_deref(), Some("13.9.0"), "version");
        assert_eq!(run.measurement.scores["performance"], 0.91, "score");
        assert!(
            !run.measurement.scores.contains_key("accessibility"),
            "null"
        );
        assert_eq!(run.measurement.metrics["lcp"], 1800.5, "lcp");
        assert!(!run.measurement.metrics.contains_key("inp"), "inp");
        assert_eq!(
            run.measurement.resources["script"],
            Resource {
                size: 12000.0,
                count: 3.0
            },
            "script"
        );
    }

    #[test]
    fn a_report_of_another_page_says_so() {
        let moved = |asked: &str, shown: &str| {
            let report = json!({
                "requestedUrl": asked,
                "finalDisplayedUrl": shown,
                "categories": { "seo": { "score": 1 } }
            });
            parse_report(&report).unwrap().moved
        };
        for same in [
            "https://a.test/b",
            "https://www.a.test/b/",
            "https://a.test/b/?x=1#y",
        ] {
            assert_eq!(moved("http://a.test/b/", same), None, "{same}");
        }
        for other in ["https://a.test/login", "https://b.test/b/"] {
            assert_eq!(moved("https://a.test/b/", other).as_deref(), Some(other));
        }
        let loaded = |loaded: &str| {
            let report = json!({
                "requestedUrl": "https://a.test/b/?tab=1",
                "finalDisplayedUrl": "https://a.test/b/?tab=2",
                "loadedUrl": loaded,
                "categories": { "seo": { "score": 1 } }
            });
            parse_report(&report).unwrap().moved
        };
        assert_eq!(loaded("https://a.test/b/?tab=1"), None);
        let other = "https://a.test/b/?tab=2";
        assert_eq!(loaded(other).as_deref(), Some(other));
    }

    #[test]
    fn falls_back_to_network_requests() {
        let report = json!({
            "finalDisplayedUrl": "https://site.test/",
            "categories": { "performance": { "score": 0.5 } },
            "audits": { "network-requests": { "details": { "items": [
                { "url": "https://site.test/", "resourceType": "Document", "transferSize": 1000 },
                { "url": "https://site.test/a.js", "resourceType": "Script", "transferSize": 300 },
                { "url": "https://cdn.other/b.js", "resourceType": "Script", "transferSize": 700 }
            ] } } }
        });
        let resources = parse_report(&report).unwrap().measurement.resources;
        assert_eq!(
            resources["total"],
            Resource {
                size: 2000.0,
                count: 3.0
            },
            "total"
        );
        assert_eq!(
            resources["script"],
            Resource {
                size: 1000.0,
                count: 2.0
            },
            "script"
        );
        assert_eq!(
            resources["third-party"],
            Resource {
                size: 700.0,
                count: 1.0
            },
            "3p"
        );
    }

    #[test]
    fn a_page_that_is_not_there_is_refused_and_not_flaky() {
        let report = json!({ "runtimeError": { "code": "ERRORED_DOCUMENT_REQUEST", "message": "Status code: 404" } });
        let error = parse_report(&report).unwrap_err();
        assert!(error.downcast_ref::<super::Refused>().is_some(), "{error}");
        let report = json!({ "runtimeError": { "code": "NO_FCP", "message": "no paint" } });
        let error = parse_report(&report).unwrap_err();
        assert!(error.downcast_ref::<super::Refused>().is_none(), "{error}");
    }

    #[test]
    fn a_page_that_chrome_cannot_open_gets_its_own_reason() {
        for (found, reason, stays) in [
            (
                json!({ "error": "net::ERR_CERT_DATE_INVALID" }),
                "Chrome does not trust the certificate of https://a.test (ERR_CERT_DATE_INVALID)",
                true,
            ),
            (
                json!({ "error": "net::ERR_ABORTED", "download": true, "type": "application/pdf" }),
                "the server sends it as a download (application/pdf) and not as a page",
                true,
            ),
            (
                json!({ "error": "net::ERR_CONNECTION_REFUSED", "download": false }),
                "nothing listens at https://a.test",
                false,
            ),
            (
                json!({ "silent": 10 }),
                "the server did not answer within 10 seconds",
                false,
            ),
            (
                json!({ "error": "net::ERR_ABORTED", "status": 204 }),
                "the server answers with status 204, which comes without a page",
                true,
            ),
            (
                json!({ "error": "net::ERR_FAILED" }),
                "Chrome cannot open it (ERR_FAILED)",
                false,
            ),
        ] {
            let error = parse_report(&json!({
                "requestedUrl": "https://a.test/x",
                "runtimeError": { "code": "NO_FCP", "message": "no paint" },
                "unreached": found,
            }))
            .unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("Lighthouse could not load the page: {reason}")
            );
            assert_eq!(
                error.downcast_ref::<super::Refused>().is_some(),
                stays,
                "{reason}"
            );
        }
    }

    #[test]
    fn a_reason_that_lighthouse_names_is_told_in_plain_words() {
        let error = parse_report(&json!({
            "requestedUrl": "https://a.test/x",
            "runtimeError": {
                "code": "FAILED_DOCUMENT_REQUEST",
                "message": "Cannot load it. (Details: net::ERR_CONTENT_DECODING_FAILED)",
            },
            "unreached": {},
        }))
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Lighthouse could not load the page: the answer is not compressed in the way its Content-Encoding header says"
        );
    }

    #[test]
    fn runtime_errors_fail() {
        let report =
            json!({ "runtimeError": { "code": "NO_FCP", "message": "The page did not paint" } });
        assert!(
            parse_report(&report)
                .unwrap_err()
                .to_string()
                .contains("did not paint"),
            "error"
        );
        let report = json!({
            "runtimeError": { "code": "NO_FCP", "message": "The page did not paint" },
            "finalDisplayedUrl": "chrome-error://chromewebdata/"
        });
        let error = parse_report(&report).unwrap_err().to_string();
        assert!(error.ends_with(LEFT_FOR_NOWHERE), "{error}");
    }

    #[test]
    fn medians_per_key() {
        assert_eq!(median_of(&mut [3.0, 1.0, 2.0]), Some(2.0), "odd");
        assert_eq!(median_of(&mut [4.0, 1.0, 2.0, 3.0]), Some(2.5), "even");
        let runs: Vec<Measurement> = [0.7, 0.9, 0.8]
            .into_iter()
            .map(|score| {
                let mut m = Measurement::default();
                _ = m.scores.insert("performance".to_owned(), score);
                _ = m.metrics.insert("lcp".to_owned(), score * 1000.0);
                m
            })
            .collect();
        let middle = median(&runs);
        assert_eq!(middle.scores["performance"], 0.8, "score");
        assert_eq!(middle.metrics["lcp"], 800.0, "metric");
    }
}
