use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rasp_java::ast::{Data, Id};
use rasp_java::lint::File;
use rasp_java::lint::pmd::dataflow::Dataflow;
use rasp_java::lint::pmd::resolved::{self, Bindings};

const RULES: [&str; 7] = [
    "DoubleCheckedLocking",
    "ImplicitSwitchFallThrough",
    "NonThreadSafeSingleton",
    "ReturnEmptyCollectionRatherThanNull",
    "SimplifyConditional",
    "SingletonClassReturningNewInstance",
    "SingularField",
];

struct UniqueNames<'f, 's> {
    file: &'f File<'s>,
    variables: BTreeMap<&'s str, Id>,
    methods: BTreeSet<&'s str>,
}

impl<'f, 's> UniqueNames<'f, 's> {
    fn new(file: &'f File<'s>) -> Self {
        let mut variables = BTreeMap::new();
        let mut methods = BTreeSet::new();
        for (id, node) in file.nodes() {
            match &node.data {
                Data::Variable(variable) => _ = variables.insert(variable.name, id),
                Data::Method(method) => _ = methods.insert(method.name),
                _ => {}
            }
        }
        Self {
            file,
            variables,
            methods,
        }
    }
}

impl Bindings for UniqueNames<'_, '_> {
    fn declaration(&self, reference: Id) -> Option<Id> {
        match self.file.data(reference) {
            Data::Identifier { name } => self.variables.get(name).copied(),
            Data::MemberSelect { expr, name }
                if matches!(
                    self.file.data(*expr),
                    Data::Identifier {
                        name: "this" | "Locks"
                    }
                ) =>
            {
                self.variables.get(name).copied()
            }
            _ => None,
        }
    }

    fn is_collection(&self, ty: Id) -> bool {
        matches!(self.file.data(ty), Data::ParameterizedType { ty, .. }
            if matches!(self.file.data(*ty), Data::Identifier { name: "Collection" | "List" | "Map" }))
    }

    fn is_exhaustive(&self, _: Id) -> bool {
        false
    }

    fn is_on_this(&self, call: Id) -> bool {
        matches!(self.file.data(call), Data::MethodInvocation { select, .. }
            if matches!(self.file.data(*select), Data::Identifier { name } if self.methods.contains(name)))
    }

    fn condition(&self, expression: Id) -> Option<bool> {
        let node = &self.file.ast[expression];
        self.file.text(node.start, node.end).parse().ok()
    }
}

#[test]
fn findings_are_those_of_the_official_tool() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pmd/resolved");
    for name in ["Fields", "Flow", "Locks"] {
        let path = folder.join(name).with_extension("java");
        let source = std::fs::read_to_string(&path).expect("the source of the case");
        let expected = std::fs::read_to_string(path.with_extension("txt")).expect("the findings");
        let is_done = |line: &&str| {
            line.split(' ')
                .nth(4)
                .is_some_and(|rule| RULES.contains(&rule))
        };
        let expected: Vec<&str> = expected.lines().filter(is_done).collect();
        let file = File::new(name, &source).expect("the case parses");
        let mut found = Vec::new();
        resolved::check(&file, &UniqueNames::new(&file), &mut found);
        found.sort();
        let found: Vec<String> = found
            .iter()
            .map(|found| {
                let ((line, column), (end_line, end_column)) = (found.start, found.end);
                format!(
                    "{line} {column} {end_line} {end_column} {} {} {}",
                    found.rule, found.priority, found.message
                )
            })
            .collect();
        assert_eq!(expected, found, "{name}");
    }
}

#[test]
fn assignments_that_nothing_reads_are_unused() {
    let source = "class A { int f; int m(int p) { int a = 1; a = 2; int b = 3; b = b + a; p = 4; \
                  for (int i = 0; i < 9; i++) { b = i; } f = 5; f = 6; return a; } }";
    let file = File::new("A", source).expect("the case parses");
    let flow = Dataflow::new(&file, &UniqueNames::new(&file));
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
        let file = File::new("A", &source).expect("the case parses");
        let mut found = Vec::new();
        resolved::check(&file, &UniqueNames::new(&file), &mut found);
        assert!(found.is_empty());
    }
}
