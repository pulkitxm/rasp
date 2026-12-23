use std::time::{Duration, Instant};

use rasp_kotlin::{Config, Limit, Limits, Loader, lint};

fn config(limits: Limits) -> Config {
    let mut config = Config::default();
    config.limits = limits;
    config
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
    grows_in_a_straight_line(|count| "// a\nfun f( ){return g(1,2)}\n".repeat(count.div_ceil(4)));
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
fn an_indent_that_would_fill_the_memory_is_refused() {
    for (size, is_used) in [
        ("8", true),
        ("100", true),
        ("101", false),
        ("2147483647", false),
    ] {
        let properties = [("indent_size".to_owned(), size.to_owned())];
        let config = Config::from_properties(properties.into_iter().collect());
        let source = "fun f(){\ng()\n}\n";
        match rasp_kotlin::format(source, "A.kt", &config) {
            Ok(text) => assert!(is_used, "{size}: {text}"),
            Err(failure) => {
                assert!(!is_used, "{size}: {failure:?}");
                assert_eq!(
                    failure.message,
                    format!(
                        "The indent_size in .editorconfig must be a whole number from 1 to 100, not `{size}`"
                    )
                );
            }
        }
    }
}
