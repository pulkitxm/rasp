use rasp_java::lint::File;
use rasp_java::lint::pmd;
use rasp_java::lint::pmd::dataflow::Dataflow;

#[test]
fn assignments_that_nothing_reads_are_unused() {
    let source = "class A { int f; int m(int p) { int a = 1; a = 2; int b = 3; b = b + a; p = 4; \
                  for (int i = 0; i < 9; i++) { b = i; } f = 5; f = 6; return a; } }";
    let file = File::new("A", source).expect("the case parses");
    let flow = Dataflow::new(&file);
    let unused: Vec<&str> = flow
        .unused(&file)
        .map(|entry| file.text(file.ast[entry.value].start, file.ast[entry.value].end))
        .collect();
    assert_eq!(unused, ["int p", "1", "b + a", "4", "i", "5", "6"]);
}

#[test]
fn long_and_deep_code_is_followed_without_a_stack_overflow() {
    let links = 50_000;
    let bodies = [
        format!("if (b) c++; {}", "else if (b) c++; ".repeat(links)),
        format!("c = {}c;", "b ? c : ".repeat(links)),
        format!("if (b{}) c++;", " && b".repeat(links)),
        format!("Object o = this{};", ".m(b)".repeat(links)),
        format!(
            "{}c++;{}",
            "try { c++; } finally { ".repeat(60),
            "}".repeat(60)
        ),
        format!("{}c++;{}", "while (b) { ".repeat(60), "}".repeat(60)),
    ];
    for body in bodies {
        let source = format!("class A {{ A m(boolean b) {{ int c = 0; {body} return this; }} }}");
        drop(pmd::check("A.java", &source).expect("the case parses"));
    }
}
