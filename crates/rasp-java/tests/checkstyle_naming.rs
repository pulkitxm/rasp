use rasp_java::lint::checkstyle;
use std::collections::BTreeMap;
use std::fmt::Write as _;

const GROUP: &[&str] = &[
    "AbbreviationAsWordInName",
    "AnnotationLocationMethodsAndCtors",
    "AnnotationLocationTypeAndPackageAndMembers",
    "AnnotationLocationVariables",
    "ArrayTypeStyle",
    "AvoidModuleImport",
    "AvoidStarImport",
    "CatchParameterName",
    "ClassTypeParameterName",
    "CompactSourceFileNotAllowed",
    "ConstructorsDeclarationGrouping",
    "CustomImportOrder",
    "GoogleMethodName",
    "GoogleNonConstantFieldName",
    "InterfaceTypeParameterName",
    "LambdaParameterName",
    "LocalFinalVariableName",
    "LocalVariableName",
    "MethodTypeParameterName",
    "MissingOverrideOnRecordAccessor",
    "ModifierOrder",
    "ModuleDirectiveOrder",
    "MultipleVariableDeclarations",
    "NoFinalizer",
    "OneTopLevelClass",
    "OuterTypeFilename",
    "OverloadMethodsDeclarationOrder",
    "PackageDeclaration",
    "PackageName",
    "ParameterName",
    "PatternVariableName",
    "RecordComponentName",
    "RecordTypeParameterName",
    "TypeName",
    "VariableDeclarationUsageDistance",
];

fn findings(name: &str, source: &str) -> String {
    let mut rules: BTreeMap<&str, String> = BTreeMap::new();
    for finding in checkstyle::check(name, source).expect(name) {
        if GROUP.contains(&finding.rule) {
            let places = rules.entry(finding.rule).or_default();
            let column = finding.column.unwrap_or_default();
            _ = write!(places, " {}:{column}", finding.line);
        }
    }
    rules
        .iter()
        .fold(String::new(), |mut text, (rule, places)| {
            _ = writeln!(text, "{rule}{places}");
            text
        })
}

#[test]
fn fields() {
    let source = r#"package a;

class Fields<t, T, T1, TT, T12, FooT, FooBarT, Foo, F1T, FOoT> {
  int a, aB, abC, fooURL, iOS, foo1_2, foo1_2b, foo12_3_4, foo_1, _x, mFoo, fooAb1C, fooÄb;
  static int Foo, fooURL;
  static final int FOO_BAR = 1;
  final int CONST = 1;
  private static final long serialVersionUID = 1;
  long serialVersionUID2 = 1;
}
interface Constants<q> { int FOO = 1, foo_x = 2; }
@interface Marker { int BAR = 1; int fooURL(); int Foo(); }
enum Level { A, bB { int C; }; int D; static int E; }
record Pair<R, r>(int A, int fooURL, @X int... b_c) { static int URL; }
class Version1_2 {}
class Version1_a {}
class fooURL {}
interface Version1_2X {}
"#;
    let expected = "\
AbbreviationAsWordInName 4:19 4:27 7:13 9:8 12:38 14:30 17:7
ClassTypeParameterName 3:14 3:28 3:48 3:58
GoogleNonConstantFieldName 4:7 4:10 4:27 4:40 4:60 4:67 4:71 4:86 7:13 13:26 13:36
InterfaceTypeParameterName 11:21
MultipleVariableDeclarations 4:3 5:3 11:26 13:32
OneTopLevelClass 11:1 12:1 13:1 14:1 15:1 16:1 17:1 18:1
RecordComponentName 14:23 14:48
RecordTypeParameterName 14:16
TypeName 16:7 17:7 18:11
";
    assert_eq!(findings("fields/a/Fields.java", source), expected);
}

#[test]
fn methods() {
    let source = r#"package a;

class Methods {
  <a, B2, ABC> void Foo_bar(int A, final int bC, int x_y, int... Rest) {}
  <REF> Methods(int URLx) {}
  void f() {}
  void aB() {}
  void fooURL() {}
  void foo1_2() {}
  void foo_bar() {}
  static void fooB() {}
  @Override public void Over_ride(int AAA) {}
  @java.lang.Override public void Over_ride(int AAA) {}
  @x.Override public void Over_ride() {}
  @java.lang.Override public void overRIDE() {}
  @Override() public void overRIDE() {}
  @Test void foo_barBaz() {}
  @Test void foo_BarBaz() {}
  @Test void foo_b() {}
  @Test void foo_bar1_2() {}
  @Test void foo1_2_bar() {}
  @Test void fooURL(Methods this) {}
  @org.junit.Test void foo_bar_baz() {}
  @Nope(Test.class) void foo_bar_baz() {}
  @Nope("Test") void foo_bar_baz() {}
}
"#;
    let expected = "\
AbbreviationAsWordInName 5:21 8:8 12:39 13:49 15:35 22:14
AnnotationLocationMethodsAndCtors 24:3 25:3
GoogleMethodName 4:21 6:8 7:8 8:8 10:8 14:27 18:14 19:14 21:14 25:22
MethodTypeParameterName 4:4 4:11
OverloadMethodsDeclarationOrder 22:3
ParameterName 4:33 4:46 4:54 4:66 5:21 12:39 13:49
";
    assert_eq!(findings("methods/a/Methods.java", source), expected);
}

#[test]
fn locals() {
    let source = r#"package a;

class Locals {
  void run(Object o) {
    int Q, qQ, foo_bar, foo1_2b, foo1_b, abCD;
    final int R = 1, foo1_2f = 1, fooID = 1;
    for (int I = 0; I < 1; I++) {}
    for (final int J : new int[0]) {}
    try (Closeable CC = null; final Closeable DD = null) {
    } catch (final Exception EX) {
    } catch (Error eX) {
    } catch (IllegalStateException _) {
    }
    run((P, pP) -> 1);
    run((final var P, final var pP2) -> 1);
    run((_, _) -> aURL -> (aURL) -> 1);
    if (o instanceof String S && o instanceof Pt(int XX, var _, Pt(var yY, _))) {}
    switch (o) { case Pt(int uU, final int V) -> {} default -> {} }
    class local_X<q> { int A; }
    record local_R<q>(int A) { void A() {} }
  }
}
"#;
    let expected = "\
AbbreviationAsWordInName 5:42 6:35 10:30 16:28 17:54
CatchParameterName 10:30 11:20
ClassTypeParameterName 19:19
GoogleMethodName 20:37
GoogleNonConstantFieldName 19:28
LambdaParameterName 14:10 14:13 15:20 15:33 16:19 16:28
LocalFinalVariableName 6:15 8:20 9:20 9:47 10:30
LocalVariableName 5:9 5:12 5:16 5:34 7:14
MissingOverrideOnRecordAccessor 20:32
MultipleVariableDeclarations 5:5 6:5
PatternVariableName 17:29 17:54 17:72 18:30 18:44
RecordComponentName 20:27
RecordTypeParameterName 20:20
TypeName 19:11 20:12
";
    assert_eq!(findings("locals/a/Locals.java", source), expected);
}

#[test]
fn imports() {
    let source = r#"package a;

import static z.Z.z;
import a.A;

import b.B;
// note

import c.C;
import d.*;
import c.D;
import c.a;
import d.D;
import static y.Y.*;

import static z.Z.z;
import d.a;
import d.a.B;
import d.a$B;
import module java.base;
import d.b;
import e.E; import e.é;
class Imports {}
"#;
    let expected = "\
AvoidModuleImport 20:1
AvoidStarImport 10:9 14:18
CustomImportOrder 4:1 6:1 9:1 11:1 12:1 14:1 16:1
";
    assert_eq!(findings("imports/a/Imports.java", source), expected);
}

#[test]
fn spaced() {
    let source = r#"package a;

import static a.A.b;

import static a.A.a;


import a.
  A;
import a.B;
/*

*/
import a.C;
class Imports {}
"#;
    let expected = "\
CustomImportOrder 5:1 5:1 8:1 14:1
";
    assert_eq!(findings("spaced/a/Imports.java", source), expected);
}

#[test]
fn grouped() {
    let source = r#"package a;


import static a.A.b;
// one

// two
import module java.base;
import a.b.C;
import a.b_c.D;
import a.b.D;
class Imports {}
"#;
    let expected = "\
AvoidModuleImport 8:1
CustomImportOrder 11:1
";
    assert_eq!(findings("grouped/a/Imports.java", source), expected);
}

#[test]
fn module_directives() {
    let source = r#"@Deprecated module Foo.b {
  exports b;

  requires c;
  requires d;

  requires e;

  opens a;

  requires d;
  opens f;
  uses u;

  provides p with q;
}
"#;
    let expected = "\
AnnotationLocationTypeAndPackageAndMembers 1:1
ModuleDirectiveOrder 4:3 7:3 11:3 12:3 13:3
";
    assert_eq!(findings("module/module-info.java", source), expected);
}

#[test]
fn types() {
    let source = r#"package a;

@X class First {}
class Second {}
private interface Third {}
;
"#;
    let expected = "\
AnnotationLocationTypeAndPackageAndMembers 3:1
OneTopLevelClass 4:1 5:1
OuterTypeFilename 3:1
";
    assert_eq!(findings("types/a/Types.java", source), expected);
}

#[test]
fn public_type() {
    let source = r#"package a;

class Second {}
public class Third {}
enum Fourth {}
"#;
    let expected = "\
OneTopLevelClass 3:1 5:1
";
    assert_eq!(findings("public/a/First.java", source), expected);
}

#[test]
fn nopackage() {
    let source = r#"import a.B;
class Foo {}
"#;
    let expected = "\
OuterTypeFilename 2:1
PackageDeclaration 1:1
";
    assert_eq!(findings("nopackage/Foo.x.java", source), expected);
}

#[test]
fn folder() {
    let source = r#"/* */ @X
package a._b.
  C;

class Folder {}
"#;
    let expected = "\
PackageDeclaration 2:1
PackageName 2:9
";
    assert_eq!(findings("folder/a/Folder.java", source), expected);
}

#[test]
fn compact() {
    let source = r#"// note
import a.B;

int a;
int B;
void main() {}
void Run() {}
void main(int x) {}
class Q {}
"#;
    let expected = "\
CompactSourceFileNotAllowed 2:1
GoogleMethodName 7:6
GoogleNonConstantFieldName 4:5 5:5
OverloadMethodsDeclarationOrder 8:1
";
    assert_eq!(findings("compact/Main.java", source), expected);
}

#[test]
fn members() {
    let source = r#"package a;

class Members {
  void a() {}
  void b() {}
  void a(int x) {}
  void a(int x, int y) {}
  ;
  void a(char x) {}
  Members() {}
  java
      .util.List b(int x) { return new Object() { void a() {} int x; void a(int x) {} }; }
  Members(int x) {}
  Members(char x) {}
  protected void finalize() throws Throwable {}
  void finalize(int x) {}
}
@interface Marker { int a(); int b(); int a(); int finalize(); }
enum Level { A { void a() {} int b; void a(int x) {} }; Level() {} void a() {} Level(int x) {} }
record Pair(int a, int b, int... c) {
  Pair {}
  Pair(int x) {}
  int a() { return 1; }
  @Override public int b() { return 1; }
  int[] c(int x) { return c; }
  static class Inner { int a() { return 1; } }
}
"#;
    let expected = "\
ConstructorsDeclarationGrouping 13:3 14:3 19:80
GoogleMethodName 4:8 5:8 6:8 7:8 9:8 12:18 12:56 12:75 19:23 19:42 19:73 23:7 25:9 26:28
GoogleNonConstantFieldName 12:67 19:34
MissingOverrideOnRecordAccessor 23:3
NoFinalizer 15:3
OneTopLevelClass 18:1 19:1 20:1
OverloadMethodsDeclarationOrder 6:3 9:3 12:12 12:70
";
    assert_eq!(findings("members/a/Members.java", source), expected);
}

#[test]
fn variables() {
    let source = r#"package a;

class Variables {
  int x, y; int z;
  int w; ; int q; ; ; int r; int
      s;
  int t =
      1; int a[], b @X [] @Y(")") [];
  int c
      [];
  int d
                [] [];
  int f(int g[], int... h) [] { return new int[1][]; }
  int g(@X("(") F f)
   [] [] {}
  void f() {
    int a, b; for (int c = 1, d = 2;;) { int e; e(); int f; int g; }
    int h
        = i
        ++; int j; ; int k; {} int l;
    switch (h) { case 1: int m; int n; }
  }
}
"#;
    let expected = "\
ArrayTypeStyle 8:15 8:24 8:35 12:17 12:20 13:14 13:28
GoogleMethodName 13:7 14:7 16:8
GoogleNonConstantFieldName 4:7 4:10 4:17 5:7 5:16 5:27 6:7 7:7 8:14 8:19 9:7 11:7
MultipleVariableDeclarations 4:3 4:3 5:3 5:23 7:3 8:10 17:5 17:54 21:26
OverloadMethodsDeclarationOrder 16:3
";
    assert_eq!(findings("variables/a/Variables.java", source), expected);
}

#[test]
fn modifiers() {
    let source = r#"package a;

public final class Modifiers {
  final public static int a = 1;
  public @A static int b;
  static public @A int c;
  strictfp synchronized native void d() {}
  native strictfp void d() {}
  public @A void d() {}
  public @A int d() { return 1; }
  public <T> @A void d() {}
  public @A Modifiers() {}
  @A public @B void d() {}
  final @A class Inner {}
  static non-sealed class Inner {}
  non-sealed static class Inner {}
  sealed final class Inner {}
  /** note */ static /* note */ private int e;
  void d(final @A int x, Object o) {
    final @A int y;
    try (final A z = null) {} catch (final @A E e) {}
    if (o instanceof final @A String s) {}
  }
}
interface Service { default public void f() {} abstract default void g(); static private void h() {} }
@interface Marker { public @A int g(); }
record Pair(int a) { public @A Pair {} }
"#;
    let expected = "\
GoogleMethodName 7:37 8:24 9:18 10:17 11:22 13:21 19:8 25:41 25:70 25:95
ModifierOrder 4:9 6:10 7:12 9:10 13:13 14:9 16:14 18:33 22:28 25:29 25:82 26:28 27:29
OneTopLevelClass 25:1 26:1 27:1
OverloadMethodsDeclarationOrder 13:3 19:3
";
    assert_eq!(findings("modifiers/a/Modifiers.java", source), expected);
}

#[test]
fn annotations() {
    let source = r#"package a;

@A class Annotations {
  @A @B int a;
  @A(1) int b;
  @A
    @B int c;
  @A void d() {}
  @A() void d() {}
  @A({}) void d() {}
  @A(@B) void d() {}
  @A(1) void d() {}
  @A(x = 1) void d() {}
  @A @B void d() {}
  @A(1) @B
  void d() {}
  @A
    @B
  void d() {}
	@A
        @B
	@C
  void d() {}
  @A(1) java
      .util.List d() {}
  <T> @A(1) int d() {}
  @A public @B
  class Inner {}
  public @A class Inner {}
  @A(
    1) class Inner {}
  void d(@A @B int x) { @A @B int y; @A
      @B int z; @A class Local {} }
}
enum Level { @A X, @A
  Y, @A Z { @A(1) int a; } }
@interface Marker { @A int a(); @A(1) int b = 1; }
@A
record Pair(@A(1) int a) {}
"#;
    let expected = "\
AnnotationLocationMethodsAndCtors 12:3 13:3 14:6 15:3 15:9 18:5 21:9
AnnotationLocationTypeAndPackageAndMembers 3:1 27:3 33:17 35:14 36:6 37:21
AnnotationLocationVariables 7:5
GoogleMethodName 8:11 9:13 10:15 11:15 12:14 13:18 14:14 16:8 19:8 23:8 25:18 26:17 32:8
GoogleNonConstantFieldName 4:13 5:13 7:12 36:23
ModifierOrder 27:13 29:10
MultipleVariableDeclarations 32:25
OneTopLevelClass 35:1 37:1 38:1
OverloadMethodsDeclarationOrder 32:3
";
    assert_eq!(findings("annotations/a/Annotations.java", source), expected);
}

#[test]
fn distance() {
    let source = r#"package a;

class Distance {
  void one() { int a = 1; f(); f(); g(a); }
  void one() { int a = 1; f(); f(); f(); g(a); }
  void one() { final int a = 1; f(); f(); f(); g(a); }
  void one() { int a = 1; f(); f(); f(); }
  void one() { int a = 1; int b = f(); int c; ; f(); f(); g(a); }
  void one() { int a = 1; if (x) { f(); } while (x) { f(); } class Q {} g(a); }
  void one() { int a = 1; f(); f(); f(); { g(a); } }
  void one() { int a = 1; f(); f(); f(); synchronized (a) { f(); } }
  void one() { int a = 1; f(); f(); f(); x: { g(a); } }
  void one() { int a = 1; f(); f(); f(); if (x) { { g(a); } } }
  void one() { int a = 1, b = 2; f(); f(); f(); g(b); }
  void one() { java.util.List a; f(); f(); f(); int b = 1, c = x.a; }
  void one() { switch (x) { case 1: var a = 1; f(); f(); f(); g(() -> a); case 2: int b; f(); case 3: f(); f(); g(b); } }
  void one() { for (int a = 1;;) { f(); f(); f(); g(a); } }
}
"#;
    let expected = "\
MultipleVariableDeclarations 8:16 8:27 14:16 15:49
VariableDeclarationUsageDistance 5:16 9:16 13:16 14:16 15:25 16:37
";
    assert_eq!(findings("distance/a/Distance.java", source), expected);
}

#[test]
fn setup() {
    let source = r#"package a;

class Setup {
  void one() { int a = 1; b.f(); b.g(); b.h(); b.x(a); }
  void one() { int a = 1; b.f(); b.g(); b.h(); c.x(a); }
  void one() { int a = 1; b.f(); b.g(); b.h(); int c = 1; int d = a; }
  void one() { int a = 1; b.f(); b.g(); b.h(); int c = 1, d = a; }
  void one() { int a = 1; b.f(); c.g(); b.h(); b.x(a); }
  void one() { int a = 1; b.f(); ; b.g(); b.h(); b.x(a); }
  void one() { int a = 1; f(); f(); f(); int c = a; }
  void one() { int a = 1; b.f(1).g(); c.h().g(); (d).g(); b.f(2).g(a); }
  void one() { int a = 1; b[0].g(); b[1].g(); c[0].g(); b[1].g(a); }
  void one() { int a = 1; b[0].c.g(); d[1].c.g(); b[0].d.g(); b[1].c.g(a); }
  void one() { int a = 1; new B(1).g(); new B(2).g(); new B().g(); new B(3).g(a); }
  void one() { int a = 1; new B(1).g(); new C(2).g(); new B().g(); new B(3).g(a); }
  void one() { int a = 1; this.b.f(); b.f(); this.b.f(); this.b.f(a); }
  void one() { int a = 1; b.f(); b.f(); b.f(); if (x) { b.f(a); } }
}
"#;
    let expected = "\
MultipleVariableDeclarations 6:48 7:48
VariableDeclarationUsageDistance 5:16 7:16 8:16 9:16 10:16 13:16 15:16 16:16 17:16
";
    assert_eq!(findings("setup/a/Setup.java", source), expected);
}

#[test]
fn wide() {
    let source = r#"package a;

class Wide {
  /* 𐀀𐀀𐀀 */ int aURL;
/* 𐀀𐀀𐀀 */	int bURL;	int cURL;
	/* 𐀀é𐀀 */	int dURL;
}
"#;
    let expected = "\
AbbreviationAsWordInName 4:17 5:18 5:34 6:27
GoogleNonConstantFieldName 4:17 5:18 5:34 6:27
MultipleVariableDeclarations 5:11
";
    assert_eq!(findings("wide/a/Wide.java", source), expected);
}
