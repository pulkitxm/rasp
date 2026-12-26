use super::{Error, Options, count_reads};

pub(super) const MOST_READS: u64 = 2_000_000;

const MOST_WASTED_READS_PER_BYTE: u64 = 400;

const CONTEXTS: [(&str, &str); 7] = [
    ("f() { ", "; }"),
    ("", " x;"),
    ("f() { if (a case ", ") {} }"),
    ("f() { x = ", "; }"),
    ("f(", " x) {}"),
    ("f() { var ", " = a; }"),
    ("class A { ", " b = c; }"),
];

const NESTS: [(&str, &str); 44] = [
    ("(", ")"),
    ("[", "]"),
    ("{", "}"),
    ("{a: ", "}"),
    ("(", ",)"),
    ("({", " a})"),
    ("(a: ", ")"),
    ("A<", ">"),
    ("A<B, ", ">"),
    ("A<", ">?"),
    ("<", ">[]"),
    ("<A, ", ">{}"),
    ("A Function(", ")"),
    ("A Function<T extends ", ">()"),
    ("a<", ">(b)"),
    ("a<", ">.b()"),
    ("a.b<", ">.c"),
    ("a < ", ""),
    ("a..b(", ")"),
    ("a..b = ", ""),
    ("a?..[", "]"),
    ("'${", "}'"),
    ("() { ", "; }"),
    ("() { A? b = ", "; }"),
    ("() => ", ""),
    ("(", ") => a"),
    ("a ? [", "] : b"),
    ("a ? ", " : b"),
    ("a ? b : ", ""),
    ("a?[", "]"),
    ("a?[b] + ", ""),
    ("a is A<", ">"),
    ("a as A? ? ", " : b"),
    ("a = ", ""),
    ("a[", "]"),
    ("-", ""),
    ("await ", ""),
    ("const A<", ">()"),
    ("switch (a) { ", " => b }"),
    ("switch (a) { A(b: ", ") => c }"),
    ("() { switch (a) { case ", ": b; } }"),
    ("[for (var a in ", ") b]"),
    ("@A<", ">() "),
    ("throw ", ""),
];

fn reads(context: (&str, &str), nest: &[(&str, &str)], core: &str, depth: usize) -> Option<u64> {
    let open: String = nest.iter().map(|(open, _)| *open).collect();
    let close: String = nest.iter().rev().map(|(_, close)| *close).collect();
    let source = format!(
        "{}{}{}{}{}",
        context.0,
        open.repeat(depth),
        core,
        close.repeat(depth),
        context.1
    );
    match count_reads(&source, &Options::default()) {
        (_, _, Err(Error::TimedOut)) => None,
        (_, wasted, _) if wasted > MOST_WASTED_READS_PER_BYTE * source.len() as u64 => None,
        (reads, _, _) => Some(reads),
    }
}

fn growth(
    contexts: &[(&str, &str)],
    nest: &[(&str, &str)],
    depth: usize,
    most: f64,
) -> Vec<String> {
    let mut slow = Vec::new();
    for &context in contexts {
        let growth = reads(context, nest, "int", depth)
            .zip(reads(context, nest, "int", depth * 2))
            .map(|(small, large)| large as f64 / small as f64);
        if growth.is_none_or(|growth| growth > most) {
            slow.push(format!("{growth:?} for {nest:?} in {context:?}"));
        }
    }
    slow
}

fn on_all_cores(check: impl Fn(usize) -> Vec<String> + Sync) {
    let check = &check;
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let slow: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..cores)
            .map(|core| {
                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn_scoped(scope, move || {
                        (core..NESTS.len()).step_by(cores).flat_map(check).collect()
                    })
                    .unwrap()
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|thread: std::thread::ScopedJoinHandle<'_, Vec<String>>| {
                thread.join().unwrap()
            })
            .collect()
    });
    assert!(
        slow.is_empty(),
        "{} inputs:\n{}",
        slow.len(),
        slow[..slow.len().min(40)].join("\n")
    );
}

#[test]
fn reading_a_pair_of_nested_brackets_takes_linear_time() {
    on_all_cores(|first| {
        NESTS
            .iter()
            .flat_map(|&second| growth(&CONTEXTS, &[NESTS[first], second], 40, 2.3))
            .collect()
    });
}

#[test]
fn reading_a_triple_of_nested_brackets_takes_linear_time() {
    on_all_cores(|first| {
        let mut slow = Vec::new();
        for second in NESTS {
            for third in NESTS {
                slow.extend(growth(
                    &CONTEXTS[..3],
                    &[NESTS[first], second, third],
                    6,
                    2.6,
                ));
            }
        }
        slow
    });
}

const ROWS: [(&str, &str, &str); 34] = [
    ("f() { ", "a?[b]; ", "}"),
    ("f() { ", "A? b = c ? d : e; ", "}"),
    ("f() { ", "a<b>(c); ", "}"),
    ("f() { ", "a < b; ", "}"),
    ("f() { ", "final (a, b) = c; ", "}"),
    ("f() { ", "(A, B) c = d; ", "}"),
    ("f() { ", "A c() => d; ", "}"),
    ("f() { ", "a: ", "b; }"),
    ("f() { ", "if (a) b; else ", "c; }"),
    ("f() { switch (a) { ", "case b: ", "c; } }"),
    ("f() { switch (a) { ", "b: case c: d; ", "} }"),
    ("var x = [", "a?[b], ", "];"),
    ("var x = [", "a ? [b] : c, ", "];"),
    ("var x = [", "a < b, ", "];"),
    ("var x = {", "a?[b]: c, ", "};"),
    ("var x = f(", "a: b, ", ");"),
    ("var x = f(", "a < b, c > (d), ", ");"),
    ("var x = a", ".b?.c", ";"),
    ("var x = a", "..b()", ";"),
    ("var x = a", "?[b]", ";"),
    ("var x = a", " + a?[b]", ";"),
    ("var x = a", " < b", ";"),
    ("var x = a", "<b>()", ";"),
    ("var x = ", "'a$b${c}' ", ";"),
    ("", "@a ", "var b;"),
    ("", "@a<b>(c) var d; ", ""),
    ("", "A<B<C>> d; ", ""),
    ("", "typedef A = B Function(C); ", ""),
    ("", "abstract class A<B extends C> {} ", ""),
    ("A", " Function()", " x;"),
    ("A", "<B>", " x;"),
    ("var x = <A", ", A", ">[];"),
    ("class A { ", "A get b => c; ", "}"),
    ("class A { ", "A(this.b) : c = d; ", "}"),
];

#[test]
fn reading_a_long_row_takes_linear_time() {
    let slow: Vec<_> = ROWS
        .iter()
        .filter_map(|(start, part, end)| {
            let nest = [(*part, "")];
            let context = (*start, *end);
            let growth = reads(context, &nest, "", 500)
                .zip(reads(context, &nest, "", 1000))
                .map(|(small, large)| large as f64 / small as f64);
            growth
                .is_none_or(|growth| growth > 2.2)
                .then(|| format!("{growth:?} for {part:?}"))
        })
        .collect();
    assert!(slow.is_empty(), "{}", slow.join("\n"));
}
