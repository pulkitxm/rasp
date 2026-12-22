use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rasp_ruby::config::{Config, ConfigStore, Environment, Options};
use rasp_ruby::runner::{Request, run};

type Case = (
    &'static str,
    fn(usize) -> String,
    &'static str,
    &'static str,
);

fn config() -> Arc<Config> {
    let options = Options {
        force_default_config: true,
        ..Options::default()
    };
    ConfigStore::new(Path::new("."), options, Environment::from_process())
        .for_pwd()
        .unwrap()
}

fn fastest(config: &Config, cop: &str, text: &str) -> Duration {
    (0..3)
        .map(|_| {
            let request = Request {
                only: &[cop],
                ..Request::default()
            };
            let start = Instant::now();
            run("a.rb", text, config, request).unwrap();
            start.elapsed()
        })
        .min()
        .unwrap()
}

#[test]
fn eight_times_the_code_takes_far_less_than_sixty_four_times_as_long() {
    let config = config();
    let unit = |count: usize, unit: fn(usize) -> String| (0..count).map(unit).collect::<String>();
    let cases: [Case; 5] = [
        (
            "Lint/DuplicateHashKey",
            |i| format!("  {i} => a,\n"),
            "x = {\n",
            "}\n",
        ),
        (
            "Layout/LineContinuationLeadingSpace",
            |_| "  \"a\" \\\n".to_owned(),
            "x =\\\n",
            "  \"b\"\n",
        ),
        (
            "Lint/UselessAssignment",
            |i| format!("  value{i} = 1\n"),
            "def a\n",
            "end\n",
        ),
        (
            "Style/RequireOrder",
            |i| format!("require \"a{}\"\n", 9999 - i),
            "",
            "",
        ),
        ("Style/For", |i| format!("x{i} = ->(a) {{ a }}\n"), "", ""),
    ];
    for (cop, repeated, before, after) in cases {
        let time = |count| {
            let text = format!("{before}{}{after}", unit(count, repeated));
            fastest(&config, cop, &text)
        };
        let (few, many) = (time(500), time(4000));
        assert!(
            many < few * 30,
            "{cop} takes {few:?} for 500 and {many:?} for 4000"
        );
    }
}
