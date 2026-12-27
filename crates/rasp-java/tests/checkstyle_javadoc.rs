use rasp_java::lint::checkstyle;
use std::collections::BTreeMap;
use std::fmt::Write as _;

const GROUP: &[&str] = &[
    "AtclauseOrder",
    "InvalidJavadocPosition",
    "JavadocContentLocation",
    "JavadocLeadingAsteriskAlign",
    "JavadocMethod",
    "JavadocMissingLeadingAsterisk",
    "JavadocParagraph",
    "JavadocTagContinuationIndentation",
    "MissingJavadocMethod",
    "MissingJavadocType",
    "MultilineCommentLeadingAsteriskPresence",
    "NonEmptyAtclauseDescription",
    "RequireEmptyLineBeforeBlockTagGroup",
    "SingleLineJavadoc",
    "SummaryJavadoc",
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
fn paragraphs() {
    let source = r#"package a;

/** Doc. */
class Paragraphs {

  /**
   * Foo.
   *
   * bar
   *
   * <p> bar
   *
   * <p>
   * bar
   * <p>bar
   *
   * <p><ul><li>x</ul>
   */
  int f0;

  /**
   * <p>Foo.
   *
   * <P>bar
   */
  int f1;

  /**
   * Foo.
   *
   * <b>{@custom <p>x}
   */
  int f2;

  /**
   * Foo.
   *
   * {@custom <p>x}
   */
  int f3;

  /**
   * Foo.
   *
   * <b>x
   *
   * foo
   */
  int f4;

  /**
   * Foo.
   *
   * @since <b>x
   *
   * foo
   */
  int f5;

  /**
   * Foo.
   *
   * <pre>
   *  a
   *
   *  b
   * </pre>
   *
   * bar
   */
  int f6;
}
"#;
    let expected = "\
JavadocParagraph 8:5 11:6 13:6 15:6 17:6 22:6 38:15 46:5 55:5 68:5
JavadocTagContinuationIndentation 56:0
";
    assert_eq!(findings("paragraphs/a/Paragraphs.java", source), expected);
}

#[test]
fn summaries() {
    let source = r#"package a;

/** Doc. */
class Summaries {

  /**
   * Foo
   */
  int f0;

  /**
   * Foo.
   */
  int f1;

  /**
   * Returns foo.
   */
  int f2;

  /**
   * @return foo
   */
  int f3;

  /**
   * This method returns foo.
   */
  int f4;

  /**
   * {@summary Foo.}
   */
  int f5;

  /**
   * {@summary Foo} bar.
   */
  int f6;

  /**
   * {@return foo}
   */
  int f7;

  /**
   * {@return}
   */
  int f8;

  /**
   * {@inheritDoc}
   */
  int f9;

  /**
   * Foo bar
   * x.y
   */
  int f10;

  /**
   * <b>Foo.</b>
   */
  int f11;

  /**
   * {@code x} foo.
   */
  int f12;

  /**
   * <b>x</b> {@summary foo}
   */
  int f13;

  /**
   * <br> {@summary foo}
   */
  int f14;

  /**
   * @since x {@summary Foo}
   */
  int f15;

  /**
   * @param x {@summary foo}
   */
  int f16;

  /**
   * @see <a href="x">x</a> {@summary foo}
   */
  int f17;

  /**
   * <b>{@summary Foo}</b> {@return}
   */
  int f18;

  /**
   *
   */
  int f19;

  /**
   * {@summary {@summary Foo} x.}
   */
  int f20;

  /**
   * @return the {@inheritDoc}
   */
  int f21;
}
"#;
    let expected = "\
SummaryJavadoc 6:6 21:6 26:6 37:6 47:6 56:6 72:6 78:11 82:6 88:15 93:30 98:9 98:28 102:6 108:16 112:6
";
    assert_eq!(findings("summaries/a/Summaries.java", source), expected);
}

#[test]
fn block_tags() {
    let source = r#"package a;

/** Doc. */
class Tags {

  /**
   * Foo.
   * @since x
   */
  int f0;

  /**
   * Foo.
   *
   * @since x
   * foo
   *   foo
   *     foo
   *      foo
   */
  int f1;

  /**
   * Foo.
   *
   * @since
   */
  int f2;

  /**
   * Foo.
   *
   * @deprecated
   * @see X
   */
  int f3;

  /**
   * Foo.
   *
   * @see
   * <a href="x">
   *  x</a>
   */
  int f4;

  /**
   * Foo.
   *
   * @since x <pre>
   *  a
   * </pre>
   * foo
   */
  int f5;

  /**
   * Foo.
   *
   * @since a <pre>foo
   *  bar
   *   <b>x</b>
   */
  int f6;

  /**
   * Foo.
   *
   * @since
   * <pre>
   * x
   */
  int f7;

  /**
   * Foo.
   *
   * @since x
   */
  int f8;
}
"#;
    let expected = "\
JavadocTagContinuationIndentation 16:0 17:0 42:0 43:0 53:0 62:0
NonEmptyAtclauseDescription 26:0 33:0
RequireEmptyLineBeforeBlockTagGroup 8:0
";
    assert_eq!(findings("block_tags/a/Tags.java", source), expected);
}

#[test]
fn methods() {
    let source = r#"package a;

/** Doc. */
public class Methods {

  /**
   * Foo.
   *
   * @throws X foo
   * @param a foo
   * @param b
   * @return foo
   * @throws Y
   */
  public void f(int a, int c) { }

  /**
   * Foo.
   *
   * @param a<b> foo
   * @param <T> foo
   * @param <U> foo
   */
  public <T> int g(int a) { return 1; }

  /** Foo. */
  @Deprecated
  public int h(int a) {
    return a;
  }

  /** @return foo */
  public int i() { return 1; }

  /**
   * Foo.
   *
   * @throws X foo
   * @param a foo
   */
  <T> void j(int a) { }

  /**
   * Foo.
   *
   * @throws X foo
   * @param a foo
   */
  void k(int a) { }
}
"#;
    let expected = "\
AtclauseOrder 10:0 11:0 12:0 47:0
JavadocMethod 11:6 12:0 20:6 22:6
NonEmptyAtclauseDescription 11:0 13:0
RequireEmptyLineBeforeBlockTagGroup 32:0
SingleLineJavadoc 32:0
SummaryJavadoc 32:6
";
    assert_eq!(findings("methods/a/Methods.java", source), expected);
}

#[test]
fn missing_comments() {
    let source = r#"package a;

public class Missing {
  public Missing() {
    super();
    f();
  }

  public void f() {
    g();
    g();
  }

  public void small() { }

  public void setFoo(int a) {
    this.foo = a;
  }

  public int getFoo() {
    return foo;
  }

  @Override
  public String toString() {
    String a = "";
    return a;
  }

  @Test
  public void test() {
    g();
    g();
  }

  protected a.b.C g() {
    g();
    return null;
  }

  void h() {
    g();
    g();
  }

  public class Inner { }

  class Hidden {
    public class Deep { }

    public void f() {
      g();
      g();
    }
  }

  protected @interface Marker { }

  /** Doc. */ int a; public class Beside { }
}

interface Second {
  void f();

  class Z { }

  default void g() {
    f();
    f();
  }
}

public interface Third {
  void f();

  a.b.C g();

  class Z { }
}

public enum Level {
  A {
    public void f() {
      g();
      g();
    }
  };

  public void f_g() {
    g();
    g();
  }
}
"#;
    let expected = "\
MissingJavadocMethod 4:3 9:3 14:3 36:3 74:3 76:6 83:5 89:3
MissingJavadocType 3:1 46:3 57:3 73:1 78:3 81:1
";
    assert_eq!(
        findings("missing_comments/a/Missing.java", source),
        expected
    );
}

#[test]
fn comment_layout() {
    let source = r#"package a;

/** Foo
 * bar.
 */
class Layout {

  /**
  * Foo.
    * bar.
   bar.
   *
   **/
  int a;

  /*
   foo
   */
  int b;

  /* foo
   * bar */
  void f(/* a
    b */ int a) {
    do {
      f();
    } while (a) /* a
      b */;
    this.f() /* a
      b */;
  }

  abstract void g() /* a
    b */;

  Layout() {
    this(1) /* a
      b */;
  }

  /** Foo.

   */
  int c;

  /**
   * Foo.
   {@snippet :
   x
   }
   */
  int d;

  /** Foo. */ /** Bar */ int e;
}
"#;
    let expected = "\
InvalidJavadocPosition 54:3
JavadocContentLocation 3:1 41:3
JavadocLeadingAsteriskAlign 9:3 10:5
JavadocMissingLeadingAsterisk 11:0 42:0 48:0 49:0
MultilineCommentLeadingAsteriskPresence 16:3 23:10 29:14
SummaryJavadoc 54:18
";
    assert_eq!(findings("comment_layout/a/Layout.java", source), expected);
}

#[test]
fn comment_positions() {
    let source = r#"/**
 * Foo.
 */
/* x */
package a;

/** Foo. */
import a.b;

/** Foo. */
/** Bar. */
@Foo /** Baz. */
class Positions {
  /** Foo. */
  static {
    /** Foo. */
    int a = /** Foo. */ 1;
  }

  /** Foo. */
  ;

  /** Foo. */
  int a, /** Foo. */ b;

  void /** Foo. */ f(/** Foo. */ int a) { }
  /** Foo. */
}
/** Foo. */
"#;
    let expected = "\
InvalidJavadocPosition 1:1 7:1 10:1 12:6 14:3 16:5 17:13 20:3 24:10 26:8 26:22 27:3 29:1
";
    assert_eq!(
        findings("comment_positions/a/Positions.java", source),
        expected
    );
}

#[test]
fn unreadable_comments() {
    let source = r#"package a;

/** Doc. */
class Unreadable {

  /**
   * Foo. <b
   */
  int f0;

  /**
   * Foo.
   * </b>
   */
  int f1;

  /**
   * Foo {@code x.
   */
  int f2;

  /**
   * Foo.
   *
   * @see <a href="x">x
   */
  int f3;

  /**
   * Foo.
   *
   * @throws a<b foo
   */
  int f4;

  /**
   * Foo <b>{@code x}</i>.
   */
  int f5;

  /**
   * Foo.
   *
   * @see *
   */
  int f6;

  /**
   * {@link x#}
   */
  int f7;

  /**
   * Foo.
   *
   * @since <b>x
   * @since y</b>
   */
  int f8;

  /**
   * Foo a < b & c.
   */
  int f9;

  /**
   * Foo. <a href=x>x</a>
   */
  int f10;

  /**
   * Foo. {@link x y z}
   */
  int f11;
}

class More {
  /** Foo <b. */
  public void f() { }

  /** Foo <b. */
  private void g() { }
}
"#;
    let expected = "\
AtclauseOrder 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
JavadocLeadingAsteriskAlign 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
JavadocMissingLeadingAsterisk 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
JavadocParagraph 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
JavadocTagContinuationIndentation 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
NonEmptyAtclauseDescription 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
RequireEmptyLineBeforeBlockTagGroup 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
SingleLineJavadoc 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
SummaryJavadoc 8:0 13:0 19:0 33:0 37:0 45:0 49:0 57:0 78:0 81:0
";
    assert_eq!(
        findings("unreadable_comments/a/Unreadable.java", source),
        expected
    );
}

#[test]
fn long_comments() {
    let count = 50_000;
    let bodies = [
        "{@custom ".repeat(count) + &"}".repeat(count),
        "<b>".repeat(count) + &"</b>".repeat(count),
        "<b>\n * ".repeat(count),
        "{@summary ".repeat(count) + &"}".repeat(count),
        "\n * \n * <p>x".repeat(count),
        "\n * @see <a>x</a> {@summary x}".repeat(count),
    ];
    for body in bodies {
        let source = format!("package a;\n\n/**\n * Foo.\n * {body}\n */\nclass Long {{ }}\n");
        assert!(checkstyle::check("long/a/Long.java", &source).is_ok());
    }
}
