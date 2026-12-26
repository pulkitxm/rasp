#[path = "../../../tests/support/growth.rs"]
mod growth;
mod terraform_inputs;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rasp_infra::hcl::format;
use rasp_infra::limit::within;
use rasp_infra::tflint::{Report, lint};

type Outcome = Result<(), Box<dyn Error>>;

const STACK: usize = 1 << 20;
const SLACK: Duration = Duration::from_millis(1500);
const TRIES: usize = 8;

fn small<T: Send>(work: impl FnOnce() -> T + Send) -> std::io::Result<T> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, work)?;
        thread
            .join()
            .or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn directory(name: &str, files: &[(&str, &str)]) -> std::io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("terraform_limits")
        .join(name);
    if root.exists() {
        std::fs::remove_dir_all(&root)?;
    }
    std::fs::create_dir_all(&root)?;
    for (path, text) in files {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)?;
    }
    Ok(root)
}

fn check(name: &str, files: &[(&str, &str)]) -> Result<Report, Box<dyn Error>> {
    let root = directory(name, files)?;
    Ok(small(|| lint(&root, &[PathBuf::new()], None))??)
}

fn errors(report: &Report) -> Vec<(usize, &str)> {
    report
        .findings
        .iter()
        .filter(|finding| finding.rule == "error")
        .map(|finding| (finding.line, finding.message.as_str()))
        .collect()
}

fn counted(value: &str) -> String {
    format!("module \"m\" {{\n  source = \"./m\"\n  count  = {value}\n}}\n")
}

fn wrapped(levels: usize, inner: &str, wrap: impl Fn(&str) -> String) -> String {
    (0..levels).fold(inner.to_owned(), |inner, _| wrap(&inner))
}

type Wrap<'w> = &'w dyn Fn(&str) -> String;

fn trees(inner: &str, width: usize) -> Vec<(&'static str, String)> {
    let sum = " + 1".repeat(width);
    let steps = ".b".repeat(width);
    let splats = "[*]".repeat(width);
    let wraps: [(&str, usize, Wrap<'_>); 13] = [
        ("sums", 60, &|inner| format!("({inner}){sum}")),
        ("every precedence", 60, &|inner| {
            format!("(true || false && 1 == 2 < 3 + 4 * {inner})")
        }),
        ("steps", 60, &|inner| format!("({inner}){steps}")),
        ("splats", 60, &|inner| format!("({inner}){splats}")),
        ("indexes", 60, &|inner| format!("a{steps}[{inner}]{steps}")),
        ("lists", 60, &|inner| format!("[{inner}]")),
        ("maps", 40, &|inner| format!("{{ a = {inner} }}")),
        ("calls", 60, &|inner| format!("max({inner})")),
        ("signs", 120, &|inner| format!("-{inner}")),
        ("loops", 40, &|inner| format!("[for x in [1] : {inner}]")),
        ("filters", 40, &|inner| {
            format!("{{ for x in [2] : x => {inner} if x == 2 }}")
        }),
        ("conditions", 120, &|inner| format!("true ? 1 : {inner}")),
        ("strings", 40, &|inner| format!("\"a${{{inner}}}\"")),
    ];
    let directives = format!(
        "\"{}${{{inner}}}{}\"",
        "%{for x in [1]}%{if true}".repeat(50),
        "%{endif}%{endfor}".repeat(50)
    );
    wraps
        .iter()
        .map(|(name, levels, wrap)| (*name, wrapped(*levels, inner, wrap)))
        .chain([("directives", directives)])
        .collect()
}

#[test]
fn deep_trees_fit_in_a_small_stack() -> Outcome {
    for (name, value) in trees("1", 990) {
        let main = counted(&format!("length([{value}])"));
        small(|| {
            let once = format(&main).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(format(&once).as_deref(), Ok(once.as_str()), "{name}");
        })?;
        let report = check(
            &format!("tree {name}"),
            &[("main.tf", &main), ("m/a.tf", "")],
        )?;
        assert!(!report.findings.is_empty(), "{name}");
    }
    Ok(())
}

#[test]
fn long_flat_code_is_accepted() -> Outcome {
    for (name, value) in [
        ("a sum", format!("1{}", " + 1".repeat(5_000))),
        ("a condition", format!("true{}", " && true".repeat(200_000))),
        (
            "mixed operators",
            format!("1{}", " * 2 + 3 - 4".repeat(50_000)),
        ),
        ("an access", format!("local.a{}", ".c".repeat(200_000))),
    ] {
        small(|| {
            let text = format!("a = {value}\n");
            assert_eq!(format(&text).as_deref(), Ok(text.as_str()), "{name}");
        })?;
    }
    let five = counted(&format!("1{} - 5001.5", " + 1".repeat(5_000)));
    let report = check("a flat sum", &[("main.tf", &five), ("m/a.tf", "")])?;
    assert_eq!(errors(&report), [(3, "`count` must be a whole number")]);
    Ok(())
}

fn chain(count: usize, next: impl Fn(&str) -> String) -> String {
    let mut text = "locals {\n  l0 = \"ab\"\n".to_owned();
    for index in 1..=count {
        let before = format!("local.l{}", index - 1);
        text.extend(["  l", &index.to_string(), " = ", &next(&before), "\n"]);
    }
    text + "}\n"
}

#[test]
fn values_that_grow_end_as_unknown() -> Outcome {
    let parens = |inner: &str| wrapped(50, inner, |inner| format!("[{inner}]"));
    for (name, locals) in [
        ("doubled lists", chain(60, |l| format!("[{l}, {l}]"))),
        ("doubled maps", chain(60, |l| format!("{{ a = {l}, b = {l} }}"))),
        ("doubled strings", chain(60, |l| format!("\"${{{l}}}${{{l}}}\""))),
        ("deep lists", chain(60, parens)),
        ("a long chain", chain(20_000, |l| format!("[{l}]"))),
        ("joined strings", chain(60, |l| format!("join({l}, [{l}, {l}, {l}])"))),
        ("replaced strings", chain(60, |l| format!("replace({l}, \"a\", {l})"))),
        ("replaced nothing", chain(60, |l| format!("replace({l}, \"\", {l})"))),
        ("printed strings", chain(60, |l| format!("format(\"%s%s\", {l}, {l})"))),
        ("joined lists", chain(60, |l| format!("concat([{l}], [{l}], [{l}])"))),
        (
            "nested loops",
            chain(4, |l| {
                format!("[for a in range(1000) : [for b in range(1000) : [for c in range(1000) : [{l}, split(\"\", \"abcdefghijklmnopqrstuvwxyz\")]]]]")
            }),
        ),
        (
            "nested loops over text",
            "locals {\n  t = split(\",\", \"1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30\")\n  l4 = [for a in local.t : [for b in local.t : [for c in local.t : [for d in local.t : [for e in local.t : [for f in local.t : a + b + c + d + e + f]]]]]]\n}\n".to_owned(),
        ),
    ] {
        let main = format!("{locals}{}", counted("length([local.l4])"));
        let start = Instant::now();
        let report = check(name, &[("main.tf", &main), ("m/a.tf", "")])?;
        assert_eq!(errors(&report), [], "{name}");
        assert!(start.elapsed().as_secs() < 60, "{name}");
    }
    Ok(())
}

#[test]
fn long_chains_of_deep_values_fit_in_a_small_stack() -> Outcome {
    let one = "local.l0";
    for (name, wrap) in trees(one, 3) {
        let main = format!(
            "{}{}",
            chain(70, |l| wrap.replace(one, l)),
            counted("local.l70")
        );
        let files = [("main.tf", main.as_str()), ("m/a.tf", "")];
        _ = check(&format!("chain {name}"), &files)?;
    }
    Ok(())
}

#[test]
fn local_values_in_a_circle_are_one_error() -> Outcome {
    let main = format!(
        "locals {{\n  a = [local.b, local.b]\n  b = [local.c, local.c]\n  c = [local.a, local.a]\n}}\n{}",
        counted("length(local.a)")
    );
    let report = check("circle", &[("main.tf", &main), ("m/a.tf", "")])?;
    assert_eq!(errors(&report), [(4, "`local.a` depends on itself"); 2]);
    Ok(())
}

#[test]
fn deep_json_fits_in_a_small_stack() -> Outcome {
    let inner = trees("1", 990).into_iter().map(|(_, value)| {
        let text = value.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"${{{text}}}\"")
    });
    for (index, value) in inner.chain(["1".to_owned()]).enumerate() {
        for (open, close) in [("[", "]"), ("{\"a\":", "}")] {
            let value = wrapped(100, &value, |inner| format!("{open}{inner}{close}"));
            let main = format!(
                "{{\"module\": {{\"m\": {{\"source\": \"./m\", \"x\": {value}, \"for_each\": {value}}}}}}}"
            );
            let files = [
                ("main.tf.json", main.as_str()),
                ("m/a.tf", "variable \"x\" {}\n"),
            ];
            _ = check(&format!("json {index}"), &files)?;
        }
    }
    for text in ["[", "{\"a\":", "{\"resource\":[", "[[{\"a\":"] {
        let report = check("open json", &[("a.tf.json", &text.repeat(100_000))])?;
        assert!(!report.unchecked.is_empty(), "{text}");
    }
    Ok(())
}

fn plugin() -> &'static str {
    "plugin \"terraform\" {\n  enabled = true\n  preset = \"all\"\n}\n"
}

#[cfg(test)]
fn in_time(name: &str, limit: Duration, slow: &[&str], work: impl Fn()) {
    let mut tries = Vec::new();
    for _ in 0..TRIES {
        let start = Instant::now();
        let over = within(Some(limit), &work).err().map(|over| over.path);
        let time = start.elapsed();
        if time < limit + SLACK && over.as_deref().is_none_or(|path| slow.contains(&path)) {
            return;
        }
        tries.push((time, over));
    }
    panic!("{name} with a limit of {limit:?}: {tries:?}");
}

#[test]
fn every_input_ends_soon_after_the_limit() -> Outcome {
    let time = Duration::from_millis(30);
    for (name, path, text) in terraform_inputs::hostile(400_000) {
        let root = directory(
            &format!("clock {name}"),
            &[(path, &text), ("m/a.tf", "variable \"x\" {}\n")],
        )?;
        in_time(name, time, &[""], || drop(format(&text)));
        let config = Some((Path::new("c.hcl"), plugin()));
        in_time(name, time, &[path, "c.hcl"], || {
            drop(lint(&root, &[PathBuf::new()], config));
        });
    }
    Ok(())
}

#[test]
fn long_files_take_linear_time() -> Outcome {
    for (at, (name, path, _)) in terraform_inputs::hostile(1).into_iter().enumerate() {
        if matches!(name, "nested loops" | "faulty module calls") {
            continue;
        }
        let input = |size| {
            let (_, _, text) = terraform_inputs::hostile(size).swap_remove(at);
            let files = [(path, text.as_str()), ("m/a.tf", "variable \"x\" {}\n")];
            directory(&format!("long {name} {size}"), &files).map(|root| (text, root))
        };
        let read = |input: &std::io::Result<(String, PathBuf)>| -> Outcome {
            let (text, root) = input.as_ref().map_err(ToString::to_string)?;
            _ = format(text);
            let config = Some((Path::new("c.hcl"), plugin()));
            _ = lint(root, &[PathBuf::new()], config)?;
            Ok(())
        };
        read(&input(400_000))?;
        growth::in_a_straight_line(name, 100_000, input, |input| {
            assert!(read(input).is_ok(), "{name}");
        });
    }
    Ok(())
}
