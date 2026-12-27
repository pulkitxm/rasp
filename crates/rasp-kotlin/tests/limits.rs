use std::time::{Duration, Instant};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use rasp_kotlin::{Config, Failure, Limit, Limits, Loader, lint};

fn config(limits: Limits) -> Config {
    let mut config = Config::default();
    config.limits = limits;
    config
}

const MOST_WORK: Duration = Duration::from_secs(20);
const LONGEST_WAIT: Duration = Duration::from_secs(300);

fn work_so_far() -> Result<Duration, String> {
    let own = sysinfo::get_current_pid()?;
    let mut system = System::new();
    _ = system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[own]),
        true,
        ProcessRefreshKind::nothing().without_tasks().with_cpu(),
    );
    let own = system
        .process(own)
        .ok_or("the process does not see itself")?;
    Ok(Duration::from_millis(own.accumulated_cpu_time()))
}

fn with_little_work<T>(work: impl Fn(&Config) -> Result<T, Failure>) -> Result<T, String> {
    let config = config(Limits {
        time: Some(LONGEST_WAIT),
        memory: None,
    });
    let mut needed = Vec::new();
    for _ in 0..3 {
        let before = work_so_far()?;
        let done = work(&config).map_err(|failure| failure.message)?;
        let work = work_so_far()?.saturating_sub(before);
        if work < MOST_WORK {
            return Ok(done);
        }
        needed.push(work);
    }
    Err(format!("too much work: {needed:?}"))
}

#[test]
fn a_file_that_takes_too_long_is_stopped() {
    let source = "val a=1\n".repeat(200);
    let config = config(Limits {
        time: Some(Duration::ZERO),
        memory: None,
    });
    let refused = rasp_kotlin::format(&source, "A.kt", &config).unwrap_err();
    assert_eq!(refused.limit, Some(Limit::Time));
    let (_, failure) = lint(&source, "A.kt", &config);
    assert_eq!(failure.unwrap().limit, Some(Limit::Time));
}

#[test]
fn a_file_full_of_comments_takes_no_longer_than_one_without() {
    let between = format!("@A\n{}private val x = 1\n", "// c\n".repeat(64_000));
    with_little_work(|config| lint(&between, "A.kt", config).1.map_or(Ok(()), Err)).unwrap();
    let behind = format!(
        "fun f() {{\n{}}}\n\nval  y = 1\n",
        "    g() // c\n".repeat(16_000)
    );
    let formatted =
        with_little_work(|config| rasp_kotlin::format(&behind, "A.kt", config)).unwrap();
    assert!(formatted.ends_with("val y = 1\n"));
}

#[test]
fn a_file_that_needs_too_much_memory_is_stopped() {
    let source = "val a=1\n".repeat(2000);
    let limited = |memory| {
        config(Limits {
            time: None,
            memory: Some(memory),
        })
    };
    for memory in [1024, 1024 * 1024] {
        let config = limited(memory);
        let refused = rasp_kotlin::format(&source, "A.kt", &config).unwrap_err();
        assert_eq!(refused.limit, Some(Limit::Memory), "{memory}");
        let (_, failure) = lint(&source, "A.kt", &config);
        assert_eq!(failure.unwrap().limit, Some(Limit::Memory), "{memory}");
    }
    let config = limited(1024 * 1024 * 1024);
    assert_eq!(
        rasp_kotlin::format(&source, "A.kt", &config).unwrap(),
        "val a = 1\n".repeat(2000)
    );
}

fn many(lines: usize, line: fn(usize) -> String) -> String {
    (0..lines).map(line).collect()
}

fn large_sources(size: usize) -> Vec<(&'static str, String)> {
    let inside =
        |open: &str, line: &str, close: &str| format!("{open}{}{close}", line.repeat(size));
    vec![
        ("statements", inside("fun f() {\n", "  a=1\n", "}\n")),
        (
            "block comment",
            inside("/* ", "a b\n ".repeat(9).as_str(), "*/\nval a=1\n"),
        ),
        (
            "documentation",
            inside("/**\n", " * a [b] `c` ```\n", " */\nval a=1\n"),
        ),
        ("line comments", inside("", "//a\n", "val a=1\n")),
        (
            "trailing comments",
            inside("fun f() {\n", "    g() // c\n", "}\n\nval  y = 1\n"),
        ),
        (
            "annotation comments",
            inside("@A\n", "// c\n", "private val x = 1\n"),
        ),
        ("comments", inside("val a = f(", "/* a */ ", "1)\n")),
        (
            "directives",
            inside("", "val a=1 // ktlint-disable op-spacing\n", ""),
        ),
        (
            "suppressions",
            inside("", "@Suppress(\"a\")\nfun f()=1\n\n", ""),
        ),
        ("annotations", inside("", "@A(1) ", "\nval a=1\n")),
        (
            "imports",
            many(size, |at| format!("import a.b{at}.C{at}\n")) + "\nval a=1\n",
        ),
        (
            "templates",
            inside("val a = \"", "${b.toString()} $c", "\"\n"),
        ),
        (
            "raw string",
            inside("val a = \"\"\"\n", "    a\n", "\"\"\".trimIndent()\n"),
        ),
        (
            "nested",
            format!("val a = {}b{}\n", "\"${".repeat(400), "}\"".repeat(400)),
        ),
        (
            "calls",
            format!("val a = b{}\n", ".c()".repeat(size.min(15_000))),
        ),
        ("returns", inside("fun f() {\n", "  return  1\n", "}\n")),
        ("classes", inside("", "class A() {}\n", "")),
        ("arguments", inside("val a = f(", "1,", ")\n")),
        ("not closed", inside("", "{ a", "")),
        ("quotes", inside("", "val a = \"", "")),
    ]
}

#[test]
fn every_pass_stops_soon_after_the_time_limit() {
    let limit = Duration::from_millis(50);
    let longest = limit * 12;
    let config = config(Limits {
        time: Some(limit),
        memory: None,
    });
    for (name, source) in large_sources(20_000) {
        let quickest = |work: &dyn Fn()| {
            let mut quickest = Duration::MAX;
            for _ in 0..20 {
                let started = Instant::now();
                work();
                quickest = quickest.min(started.elapsed());
                if quickest < longest {
                    break;
                }
            }
            quickest
        };
        let took = quickest(&|| {
            drop(rasp_kotlin::format(&source, "A.kt", &config));
        });
        assert!(took < longest, "format of {name} took {took:?}");
        let took = quickest(&|| {
            drop(lint(&source, "A.kt", &config));
        });
        assert!(took < longest, "lint of {name} took {took:?}");
    }
}

#[test]
fn a_result_is_complete_or_stopped() {
    for (name, source) in large_sources(60) {
        let unlimited = config(Limits::default());
        let formatted = rasp_kotlin::format(&source, "A.kt", &unlimited);
        let linted = lint(&source, "A.kt", &unlimited);
        let most = Duration::from_millis(80);
        let times = (0..8).map(|step| Limits {
            time: Some(most * step / 8),
            memory: None,
        });
        let sizes = (0..8).map(|step| Limits {
            time: None,
            memory: Some((source.len() * 40) << (step)),
        });
        for limits in times.chain(sizes) {
            let config = config(limits);
            let expected = if limits.time.is_some() {
                Limit::Time
            } else {
                Limit::Memory
            };
            let result = rasp_kotlin::format(&source, "A.kt", &config);
            let is_stopped = matches!(&result, Err(failure) if failure.limit == Some(expected));
            assert!(is_stopped || result == formatted, "{name} {limits:?}");
            let result = lint(&source, "A.kt", &config);
            let is_stopped = matches!(&result.1, Some(failure) if failure.limit == Some(expected));
            assert!(is_stopped || result == linted, "{name} {limits:?}");
        }
    }
}

fn seconds(source: &str) -> f64 {
    let started = Instant::now();
    let config = Config::default();
    assert!(rasp_kotlin::format(source, "A.kt", &config).is_ok());
    let (_, failure) = lint(source, "A.kt", &config);
    assert_eq!(failure, None);
    started.elapsed().as_secs_f64()
}

fn grows_in_a_straight_line(shape: fn(usize) -> String) {
    let (short, long) = (shape(1000), shape(12_000));
    let growth: Vec<f64> = (0..5)
        .map(|_| seconds(&long) / seconds(&short))
        .take_while(|growth| *growth > 24.0)
        .collect();
    assert!(growth.len() < 5, "{growth:?}");
}

#[test]
fn a_long_list_takes_time_in_proportion_to_its_length() {
    grows_in_a_straight_line(|items| format!("val a = listOf({})\n", vec!["1"; items].join(",")));
}

#[test]
fn a_long_body_takes_time_in_proportion_to_its_length() {
    grows_in_a_straight_line(|lines| format!("fun f(){{\n{}}}\n", "a=1\n".repeat(lines)));
}

#[test]
fn many_functions_take_time_in_proportion_to_their_number() {
    grows_in_a_straight_line(|count| {
        "// a\nfun f( ):Int{return g(1,2)}\n".repeat(count.div_ceil(4))
    });
}

#[test]
fn many_empty_classes_take_time_in_proportion_to_their_number() {
    grows_in_a_straight_line(|count| "class A() {}\n\n".repeat(count.div_ceil(2)));
}

#[test]
fn a_long_raw_string_takes_time_in_proportion_to_its_length() {
    grows_in_a_straight_line(|lines| {
        let content = "    a\n".repeat(lines);
        format!("val a = \"\"\"\n{content}\"\"\".trimIndent()\n")
    });
}

fn is_linted_in_a_straight_line(shape: fn(usize) -> String) {
    let seconds = |source: &str| {
        let started = Instant::now();
        assert_eq!(lint(source, "A.kt", &Config::default()).1, None);
        started.elapsed().as_secs_f64()
    };
    let growth: Vec<f64> = (0..5)
        .map(|_| seconds(&shape(3000)) / seconds(&shape(250)))
        .take_while(|growth| *growth > 24.0)
        .collect();
    assert!(growth.len() < 5, "{growth:?}");
}

#[test]
fn many_parameter_lists_on_a_line_take_time_in_proportion_to_their_number() {
    is_linted_in_a_straight_line(|count| {
        format!("val a = 1\n{}\n", "fun f(a: B, c: D) = 1; ".repeat(count))
    });
}

#[test]
fn many_annotations_on_a_line_take_time_in_proportion_to_their_number() {
    is_linted_in_a_straight_line(|count| format!("{}\nfun f() = 1\n", "@A ".repeat(count * 4)));
}

#[test]
fn a_changed_config_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let write = |text: &str| std::fs::write(dir.path().join(".editorconfig"), text).unwrap();
    let file = dir.path().join("A.kt");
    let loader = Loader::new();
    let indent = || {
        let config = loader.load(&file).unwrap();
        config.property("indent_size").map(str::to_owned)
    };
    assert_eq!(indent(), None);
    write("root = true\n[*.kt]\nindent_size = 2\n");
    assert_eq!(indent().as_deref(), Some("2"));
    write("root = true\n[*.kt]\nindent_size = 10\n");
    assert_eq!(indent().as_deref(), Some("10"));
}

#[test]
fn nested_function_types_are_read_once() {
    let nested = format!("val a: {}Int{} = b\n", "(".repeat(60), ") -> A".repeat(60));
    let many = format!("val a: {}Int{} = b\n", "(".repeat(12), ") -> A".repeat(12)).repeat(100);
    for source in [nested, many] {
        let formatted =
            with_little_work(|config| rasp_kotlin::format(&source, "a.kts", config)).unwrap();
        assert_eq!(
            formatted.matches("-> A").count(),
            source.matches("-> A").count()
        );
    }
}
