use super::{ContextKind, Types, Variable};
use crate::ast::{Data, Id};
use crate::lint::File;

fn with(source: &str, check: impl FnOnce(&File<'_>, Types<'_, '_>)) {
    let file = File::new("T.java", source).unwrap();
    check(&file, file.types());
}

fn expression(file: &File<'_>, text: &str) -> Id {
    let types = file.types();
    file.nodes()
        .filter(|(id, node)| types.is_expression(*id) && file.text(node.start, node.end) == text)
        .map(|(id, _)| id)
        .last()
        .unwrap_or_else(|| panic!("no expression {text}"))
}

fn variable(file: &File<'_>, wanted: &str) -> Id {
    file.nodes()
        .find(|(_, node)| matches!(&node.data, Data::Variable(variable) if variable.name == wanted))
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no variable {wanted}"))
}

fn body(statements: &str) -> String {
    format!(
        "import java.util.*; import java.util.function.*; import java.util.stream.*; class T<X> {{ void run(List<String> names, Map<String, List<Integer>> map) {{ {statements} }} }}"
    )
}

#[track_caller]
fn assert_type(source: &str, text: &str, wanted: &str) {
    with(source, |file, types| {
        let ty = types.type_of(expression(file, text));
        assert_eq!(types.describe(ty), wanted, "{text} in {source}");
    });
}

#[track_caller]
fn assert_call(source: &str, text: &str, wanted: &str) {
    with(source, |file, types| {
        let call = types.call(expression(file, text));
        assert_eq!(
            types.describe_method(&call.sig),
            wanted,
            "{text} in {source}"
        );
        assert!(!call.is_failed);
    });
}

#[test]
fn counts_usages_of_fields_and_locals() {
    let source = "class A { private int f; int g; void m(int p) { int f2 = p; f = f2; this.f++; { int f = 1; g = f; } } }";
    with(source, |file, types| {
        assert_eq!(types.usages(variable(file, "f")).len(), 2);
        assert_eq!(types.usages(variable(file, "g")).len(), 1);
        assert_eq!(types.usages(variable(file, "p")).len(), 1);
        assert_eq!(types.usages(variable(file, "f2")).len(), 1);
    });
}

#[test]
fn finds_the_declaration_through_a_receiver() {
    let source = "class A { int f; A next; int m(A other) { return other.next.f; } }";
    with(source, |file, types| {
        let name = expression(file, "other.next.f");
        assert_eq!(types.declaration(name), Some(variable(file, "f")));
        let Some(Variable::Field { field, .. }) = types.reference(name) else {
            panic!("not a field");
        };
        assert_eq!(types.field(field).name, "f");
    });
}

#[test]
fn inherits_members_of_known_classes() {
    let source =
        "class A extends java.util.ArrayList<String> { int m() { return modCount + size(); } }";
    assert_type(source, "modCount", "int");
    assert_call(
        source,
        "size()",
        "java.util.ArrayList<java.lang.String>.size()->int",
    );
}

#[test]
fn infers_streams_and_collectors() {
    let source = body(
        "var r = names.stream().map(s -> s.length()).filter(n -> n > 1).collect(Collectors.toList());",
    );
    assert_type(&source, "s", "java.lang.String");
    assert_type(&source, "n", "java.lang.Integer");
    with(&source, |file, types| {
        let ty = types.type_of(variable(file, "r"));
        assert_eq!(types.describe(ty), "java.util.List<java.lang.Integer>");
    });
}

#[test]
fn keeps_an_inference_variable_that_outlives_its_call() {
    let source = r#"package a;

import static java.util.Collections.unmodifiableSortedMap;

import com.google.common.collect.Maps;
import com.google.common.collect.RowSortedTable;
import com.google.common.collect.Table;
import java.util.Collections;
import java.util.Map;
import java.util.SortedMap;

final class Grids {
  private static final class Sorted<R, C, V> implements RowSortedTable<R, C, V> {
    RowSortedTable<R, C, V> delegate;

    public SortedMap<R, Map<C, V>> rowMap() {
      return unmodifiableSortedMap(
          Maps.transformValues(delegate.rowMap(), Collections::unmodifiableMap));
    }
  }
}
"#;
    with(source, |file, types| {
        for (node, data) in file.nodes() {
            if data.data.is_expression() {
                _ = types.describe(types.type_of(node));
            }
        }
    });
}

#[test]
fn infers_diamonds_and_references() {
    let source = body(
        "Map<String, List<X>> m = new HashMap<>(); map.computeIfAbsent(\"a\", k -> new ArrayList<>()).add(1); names.forEach(System.out::println); Function<String, Integer> f = String::length;",
    );
    assert_type(
        &source,
        "new HashMap<>()",
        "java.util.HashMap<java.lang.String,java.util.List<X>>",
    );
    assert_type(
        &source,
        "new ArrayList<>()",
        "java.util.ArrayList<java.lang.Integer>",
    );
    assert_type(
        &source,
        "System.out::println",
        "java.util.function.Consumer<java.lang.String>",
    );
    assert_call(&source, "String::length", "java.lang.String.length()->int");
}

#[test]
fn chooses_overloads_by_phase() {
    let source = "class A { void m(long a) {} void m(Integer a) {} void m(Object... a) {} void t() { m(1); m('c', 2); } }";
    assert_call(source, "m(1)", "A.m(long)->void");
    assert_call(source, "m('c', 2)", "A.m(java.lang.Object[])->void");
    with(source, |file, types| {
        assert!(types.call(expression(file, "m('c', 2)")).is_varargs);
    });
}

#[test]
fn types_operators_and_conditionals() {
    let source = body(
        "char c = 'a'; byte b = 1; boolean z = true; Integer i = null; Object[] all = { c + 1, z ? b : 2, z ? 1 : 'c', \"\" + 1, b << 2L, z ? \"a\" : names };",
    );
    assert_type(&source, "c + 1", "int");
    assert_type(&source, "z ? b : 2", "byte");
    assert_type(&source, "z ? 1 : 'c'", "char");
    assert_type(&source, "\"\" + 1", "java.lang.String");
    assert_type(&source, "b << 2L", "int");
}

#[test]
fn keeps_unresolved_names_apart() {
    let source = "import a.b.Missing; class A { Missing m; void t() { m.call().other(); Unknown.X.go(); Object o = m.field; } }";
    assert_type(source, "m", "*a.b.Missing");
    assert_type(source, "m.field", "java.lang.Object");
    with(source, |file, types| {
        assert!(types.call(expression(file, "m.call()")).is_failed);
        let ty = types.type_of(expression(file, "m"));
        assert!(types.is_unresolved(ty));
        assert!(types.is_exactly(ty, "a.b.Missing"));
        assert!(!types.is_subtype_of(ty, "java.lang.Object"));
    });
}

#[test]
fn matches_signatures_as_the_rules_write_them() {
    let source = body("names.equals(null); new StringBuilder(1).append('c'); Objects.hash(1, 2);");
    with(&source, |file, types| {
        let call = expression(file, "names.equals(null)");
        assert!(types.matches(call, "java.lang.Object#equals(java.lang.Object)"));
        assert!(types.matches(call, "java.util.Collection#_(_)"));
        assert!(!types.matches(call, "java.util.Set#equals(_)"));
        let creation = expression(file, "new StringBuilder(1)");
        assert!(types.matches(creation, "java.lang.StringBuilder#new(int)"));
        assert!(!types.matches(creation, "java.lang.AbstractStringBuilder#new(int)"));
        let call = expression(file, "Objects.hash(1, 2)");
        assert!(types.matches(call, "java.util.Objects#hash(_*)"));
    });
}

#[test]
fn folds_constants() {
    let source = "class A { static final int N = 3 * 4; final String s = \"a\" + N + 1.0f + 'c'; long l = N << 33; double d = 1e10; }";
    with(source, |file, types| {
        let text = |text: &str| types.constant(expression(file, text)).unwrap().value.text();
        assert_eq!(text("\"a\" + N + 1.0f + 'c'"), "a121.0c");
        assert_eq!(text("N << 33"), "24");
        assert_eq!(text("1e10"), "1.0E10");
    });
}

#[test]
fn finds_overridden_methods() {
    let source = "interface I { void a(); } class A implements I, Comparable<A> { public void a() {} public int compareTo(A o) { return 0; } public int compareTo(String o) { return 0; } @Override public void missing() {} static void s() {} }";
    with(source, |file, types| {
        let found: Vec<bool> = file
            .nodes()
            .filter(|(_, node)| matches!(node.data, Data::Method(_)))
            .map(|(id, _)| types.overridden(id).is_some())
            .collect();
        assert_eq!(found, [false, true, true, false, true, false]);
    });
}

#[test]
fn tells_the_context_of_a_conversion() {
    let source = "class A { long l = 1; void m(double d) { m(2); int k = l > 3 ? 4 : 5; Object o = (Object) \"s\"; } }";
    with(source, |file, types| {
        let context = |text: &str| {
            let (kind, ty) = types.conversion(expression(file, text));
            (kind, ty.map(|ty| types.describe(ty)))
        };
        assert_eq!(
            context("1"),
            (ContextKind::Assignment, Some("long".to_owned()))
        );
        assert_eq!(
            context("2"),
            (ContextKind::Invocation, Some("double".to_owned()))
        );
        assert_eq!(
            context("3"),
            (ContextKind::Numeric, Some("long".to_owned()))
        );
        assert_eq!(
            context("\"s\""),
            (ContextKind::Cast, Some("java.lang.Object".to_owned()))
        );
    });
}

#[test]
fn survives_long_chains() {
    let calls = ".append(1)".repeat(20_000);
    let sums = " + x".repeat(50_000);
    let source = format!(
        "class A {{ int m(int x) {{ new StringBuilder(){calls}.length(); return x{sums}; }} }}"
    );
    with(&source, |file, types| {
        assert_eq!(types.usages(variable(file, "x")).len(), 50_001);
        for (id, _) in file.nodes() {
            if types.is_expression(id) {
                types.type_of(id);
                types.constant(id);
                types.conversion(id);
            }
        }
    });
}

#[test]
fn creates_inner_classes_of_a_receiver() {
    let source =
        "class A { class In { int f; } static int m(A outer) { return outer.new In().f; } }";
    assert_type(source, "outer.new In()", "A$In");
}

#[test]
fn types_lambda_parameters_from_nested_calls() {
    let source = "import java.util.*; import java.util.function.*; class H { Supplier<Optional<String>> a() { return () -> id(k -> k); } <U> Optional<U> id(Function<String, U> value) { return null; } }";
    assert_type(source, "k", "java.lang.String");
}

#[test]
fn looks_up_the_wanted_supertype_outside_the_file() {
    let source = "package p; class A { B b; A a; java.util.Date d; } class B extends A { }";
    with(source, |file, types| {
        let ty = |name: &str| types.type_of(variable(file, name));
        assert!(types.is_subtype_of(ty("a"), "p.A"));
        assert!(!types.is_subtype_of(ty("b"), "p.A"));
        assert!(types.is_subtype_of(ty("d"), "java.io.Serializable"));
    });
}

#[test]
fn keeps_contexts_of_nested_inference() {
    let source = "package com.google.common.collect; import static java.util.Collections.unmodifiableSortedMap; import java.util.*; class T { static class U<R, C, V> extends UnmodifiableTable<R, C, V> implements RowSortedTable<R, C, V> { public SortedMap<R, Map<C, V>> rowMap() { return unmodifiableSortedMap(Maps.transformValues(delegate().rowMap(), Collections::unmodifiableMap)); } } void m(Object table) { if (obj == table) { } } }";
    with(source, |file, types| {
        assert_eq!(types.usages(variable(file, "table")).len(), 1);
    });
}

#[test]
fn compares_variables_whose_bounds_form_a_cycle() {
    let source = "class A { interface E<K, V> { } static <K, V> E<K, V> pair(K k, V v) { return null; } static <K extends Comparable<? super K>, V> String all(E<K, V>... pairs) { return null; } Object m() { return all(pair(k, v), pair(l, w)); } }";
    assert_type(source, "all(pair(k, v), pair(l, w))", "java.lang.String");
}

#[test]
fn gives_up_on_deeply_nested_calls() {
    for depth in [15, 30] {
        let calls = "f(() -> ".repeat(depth);
        let ends = ", x -> x.trim())".repeat(depth);
        let source = format!(
            "import java.util.function.*; class A {{ static <T> T f(Supplier<T> a, Function<String, String> b) {{ return null; }} Object o = {calls}String.valueOf(1){ends}; }}"
        );
        with(&source, |file, types| {
            for (id, _) in file.nodes() {
                if types.is_expression(id) {
                    types.type_of(id);
                }
            }
        });
    }
}

#[test]
fn survives_long_names() {
    let names = ".a".repeat(50_000);
    let source = format!("class A {{ Object o = a{names}; }}");
    with(&source, |file, types| {
        for (id, _) in file.nodes() {
            if types.is_expression(id) {
                types.type_of(id);
            }
        }
    });
}

fn findings(source: &str) -> Vec<String> {
    let started = std::time::Instant::now();
    let found = crate::lint::pmd::check("T.java", source).unwrap();
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
    found.iter().map(|found| found.rule.to_owned()).collect()
}

#[test]
fn a_type_variable_that_is_its_own_bound_is_an_object() {
    for source in [
        "class A<T extends T> { T a; void m() { a.toString(); T b = a; m(b); } void m(T t) {} }",
        "class A { <T extends U, U extends T> void m(T t, U u) { t.toString(); m(u, t); u.x(); } }",
        "class A { <T extends U, U extends V, V extends U> void m(T t) { t.toString(); m(t); } }",
        "class A { <T extends Comparable<T> & U, U extends T> void m(T t) { t.x(); m(t); } }",
        "interface N<Z> {} class C implements N<N<? super C>> { void m(N<? super C> n) {} void r() { m(new C()); } }",
    ] {
        findings(source);
    }
}

#[test]
fn types_that_grow_with_every_step_are_given_up() {
    use std::fmt::Write as _;

    let mut diamond = String::from("interface A0 {} interface B0 {} ");
    for at in 1..60 {
        let before = at - 1;
        for name in ["A", "B"] {
            _ = write!(
                diamond,
                "interface {name}{at} extends A{before}, B{before} {{}} "
            );
        }
    }
    diamond
        .push_str("class T { void m(A59 a) { n(a); } void n(String s) {} void n(Integer i) {} }");
    findings(&diamond);
    let overloads: String = (0..400)
        .map(|at| format!("private void m(int a{at}, T{at} b) {{ m(1, null); }}\n"))
        .collect();
    findings(&format!("class A {{ {overloads} }}"));
    let list: Vec<String> = (0..2000).map(|at| format!("T{at}")).collect();
    let list = list.join(", ");
    findings(&format!(
        "class A {{ <{list}> void m({}) {{ m(null); }} }}",
        "T0 a"
    ));
    let mut nested = String::new();
    for at in 0..40 {
        _ = write!(
            nested,
            "class C{at} implements Comparable<C{at}>, java.util.List<C{}> {{}} ",
            (at + 1) % 40
        );
    }
    findings(&format!(
        "{nested} class T {{ Object m(boolean b) {{ return java.util.Arrays.asList(new C0(), new C1(), new C2(), new C3()); }} }}"
    ));
}
