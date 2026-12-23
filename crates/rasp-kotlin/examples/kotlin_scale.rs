#![expect(clippy::indexing_slicing, reason = "every measurement is a pair")]

use std::time::Instant;

use rasp_kotlin::{Config, Loader, format, lint};

type Shape = (&'static str, fn(usize) -> String);

const PATH: &str = "/nowhere/A.kt";

fn numbered(count: usize, line: impl Fn(usize) -> String, is_reversed: bool) -> String {
    let mut lines: Vec<String> = (0..count).map(line).collect();
    if is_reversed {
        lines.reverse();
    }
    lines.concat()
}

const SHAPES: &[Shape] = &[
    ("list", |n| {
        format!("val a = listOf({})\n", vec!["1"; n].join(","))
    }),
    ("spaced_list", |n| {
        format!("val a = listOf({})\n", vec!["1"; n].join(", "))
    }),
    ("lines_list", |n| {
        format!("val a = listOf(\n{})\n", "1,\n".repeat(n))
    }),
    ("sum", |n| format!("val a = {}\n", vec!["b"; n].join("+"))),
    ("sum_lines", |n| {
        format!("val a = {}\n", vec!["b"; n].join(" +\n"))
    }),
    ("and", |n| {
        format!("val a = {}\n", vec!["b"; n].join(" && "))
    }),
    ("elvis", |n| {
        format!("val a = {}\n", vec!["b"; n].join("?:"))
    }),
    ("chain", |n| format!("val a = b{}\n", ".c()".repeat(n))),
    ("chain_lines", |n| {
        format!("val a = b\n{}", ".c()\n".repeat(n))
    }),
    ("statements", |n| {
        format!("fun f(){{\n{}}}\n", "a=1\n".repeat(n))
    }),
    ("one_line", |n| {
        format!("fun f(){{ {} }}\n", "a=1;".repeat(n))
    }),
    ("functions", |n| "fun f( ){return 1}\n".repeat(n)),
    ("properties", |n| "val a=1\n".repeat(n)),
    ("classes", |n| "class A(val b:Int){}\n".repeat(n)),
    ("imports", |n| {
        numbered(n, |index| format!("import a.b{index}\n"), true)
    }),
    ("used_imports", |n| {
        let imports = numbered(n, |index| format!("import a.B{index}\n"), true);
        let uses = numbered(n, |index| format!("val b{index} = B{index}()\n"), false);
        format!("{imports}\n{uses}")
    }),
    ("when", |n| {
        format!("fun f(a: Int)=when(a){{\n{}}}\n", "1->2\n".repeat(n))
    }),
    ("when_mixed", |n| {
        format!(
            "fun f(a: Int)=when(a){{\n{}}}\n",
            "1->2\n3->{4}\n".repeat(n >> 1)
        )
    }),
    ("when_conditions", |n| {
        format!(
            "fun f(a: Int)=when(a){{\n{}->2\n}}\n",
            vec!["1"; n].join(",")
        )
    }),
    ("enum", |n| {
        format!("enum class A{{ {} }}\n", vec!["B"; n].join(","))
    }),
    ("comments", |n| "//a\n".repeat(n)),
    ("block_comments", |n| "/*a*/\n".repeat(n)),
    ("trailing_comments", |n| {
        format!("fun f() {{\n{}}}\nval  y = 1\n", "    g() // c\n".repeat(n))
    }),
    ("annotation_comments", |n| {
        format!("@A\n{}private val x = 1\n", "// c\n".repeat(n))
    }),
    ("modifier_comments", |n| {
        format!("{}val  x = 1\n", "@A /*c*/\n".repeat(n))
    }),
    ("argument_comments", |n| {
        format!("val a = f(\n{})\n", "    1, // c\n".repeat(n))
    }),
    ("block_of_comments", |n| {
        format!("fun f() {{\n{}}}\n", "if (a) {\n b() // c\n }\n".repeat(n))
    }),
    ("comments_between_code", |n| {
        "// c\n@Suppress(\"x\")\nval  a=1 /* d */\n".repeat(n)
    }),
    ("block_comment", |n| {
        format!("/*\n{}*/\n", "* a  \n".repeat(n))
    }),
    ("kdoc", |n| {
        format!("/**\n{}*/\nval a = 1\n", "a  \n".repeat(n))
    }),
    ("template", |n| {
        format!("val a = \"{}\"\n", "${b}".repeat(n))
    }),
    ("raw", |n| {
        format!(
            "val a = \"\"\"\n{}\"\"\".trimIndent()\n",
            "  ${b}\n".repeat(n)
        )
    }),
    ("string", |n| format!("val a = \"{}\"\n", "ab".repeat(n))),
    ("parameters", |n| {
        format!("fun f({})=1\n", vec!["a:Int"; n].join(","))
    }),
    ("types", |n| {
        format!("val a:B<{}> = c\n", vec!["D"; n].join(","))
    }),
    ("super_types", |n| {
        format!("class A:{}\n", vec!["B"; n].join(","))
    }),
    ("annotations", |n| format!("{}val a=1\n", "@B ".repeat(n))),
    ("annotation_lines", |n| "@B\nval a=1\n".repeat(n)),
    ("suppress", |n| {
        "@Suppress(\"FunctionName\")\nfun F( ){}\n".repeat(n)
    }),
    ("suppress_once", |n| {
        format!(
            "@Suppress(\"FunctionName\")\nfun F( ){{}}\n{}",
            "val a=1\n".repeat(n)
        )
    }),
    ("ktlint_disable", |n| {
        "val a=1 // ktlint-disable\n".repeat(n)
    }),
    ("if_else", |n| {
        format!("val a={}1\n", "if (b) 1 else ".repeat(n))
    }),
    ("ifs", |n| {
        format!("fun f(){{\n{}}}\n", "if(b)c() else d()\n".repeat(n))
    }),
    ("lambdas", |n| {
        format!("fun f(){{\n{}}}\n", "a{b->c}\n".repeat(n))
    }),
    ("blank_lines", |n| {
        format!("val a = 1{}val b = 1\n", "\n".repeat(n))
    }),
    ("spaces", |n| format!("val a ={}1\n", " ".repeat(n))),
    ("semicolons", |n| {
        format!("fun f() {{ {} }}\n", ";".repeat(n))
    }),
    ("accessors", |n| "var a: Int = 1; private set\n".repeat(n)),
    ("wide", |n| {
        format!("val a = \"{}\"\n", "\u{1F600}\u{e9}".repeat(n))
    }),
    ("nested_calls", |n| {
        let depth = n.min(2_000);
        format!("val a = {}1{}\n", "b(".repeat(depth), ")".repeat(depth))
    }),
    ("nested_lambdas", |n| {
        let depth = n.min(1_000);
        format!("val a = {}1{}\n", "b{".repeat(depth), "}".repeat(depth))
    }),
];

fn measure(text: &str, config: &Config) -> ([f64; 2], Option<String>) {
    let started = Instant::now();
    let (_, failed) = lint(text, PATH, config);
    let linted = started.elapsed().as_secs_f64() * 1e3;
    let started = Instant::now();
    let failed = format(text, PATH, config).err().or(failed);
    let formatted = started.elapsed().as_secs_f64() * 1e3;
    ([linted, formatted], failed.map(|failure| failure.message))
}

fn slow_rules(small: &str, large: &str, factor: f64, config: &Config, names: &[String]) {
    for name in names {
        let mut config = config.clone();
        config.only = Some(vec![name.clone()]);
        let (before, _) = measure(small, &config);
        let (after, _) = measure(large, &config);
        for (at, mode) in ["lint", "format"].into_iter().enumerate() {
            if after[at] > 15.0 && after[at] / before[at] > factor * 1.7 {
                println!(
                    "    {mode:<7} {name:<50} {:>8.1} {:>8.1} {:>6.1}",
                    before[at],
                    after[at],
                    after[at] / before[at]
                );
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |index: usize, default: usize| {
        args.get(index)
            .and_then(|text| text.parse().ok())
            .unwrap_or(default)
    };
    let (size, factor) = (number(0, 2_000), number(1, 4));
    let growth = u32::try_from(factor).map_or(f64::INFINITY, f64::from);
    let only: Vec<&str> = args
        .get(2)
        .map_or_default(|names| names.split(',').filter(|name| !name.is_empty()).collect());
    let rules: Vec<String> = args.get(3).map_or_else(Vec::new, |file| {
        std::fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    });
    let Ok(config) = Loader::new().load(std::path::Path::new(PATH)) else {
        return;
    };
    println!(
        "{:<18} {:>9} {:>9} {:>6}   {:>9} {:>9} {:>6}",
        "shape", "lint", "x", "ratio", "format", "x", "ratio"
    );
    for (name, make) in SHAPES {
        if !only.is_empty() && !only.contains(name) {
            continue;
        }
        let (small, large) = (make(size), make(size * factor));
        let (before, _) = measure(&small, &config);
        let (after, failed) = measure(&large, &config);
        println!(
            "{name:<18} {:>9.1} {:>9.1} {:>6.1}   {:>9.1} {:>9.1} {:>6.1} {}",
            before[0],
            after[0],
            after[0] / before[0],
            before[1],
            after[1],
            after[1] / before[1],
            failed.unwrap_or_default()
        );
        slow_rules(&small, &large, growth, &config, &rules);
    }
}
