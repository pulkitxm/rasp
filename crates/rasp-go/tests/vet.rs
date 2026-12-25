use rasp_go::{Platform, Source, vet, vet_left_out, vet_loose};

fn findings(sources: &[(&str, &str)]) -> Vec<(String, usize, String)> {
    let files: Vec<_> = sources
        .iter()
        .map(|(name, text)| Source { name, text })
        .collect();
    vet(&Platform::host(), &files)
        .unwrap_or_default()
        .into_iter()
        .map(|finding| (finding.file, finding.line, finding.message))
        .collect()
}

fn check(sources: &[(&str, &str)]) {
    let mut wanted = Vec::new();
    for (name, text) in sources {
        for (index, line) in text.lines().enumerate() {
            for message in line.split(" // want ").skip(1) {
                wanted.push(((*name).to_owned(), index + 1, message.to_owned()));
            }
        }
    }
    wanted.sort();
    assert_eq!(findings(sources), wanted);
}

#[test]
fn unreachable_code() {
    check(&[(
        "a.go",
        r#"package a

func after() int {
	return 1
	println() // want unreachable code
	println()
}

func loops(x int) {
	for {
		if x > 1 {
			break
		}
	}
	println()
	for {
	}
	println() // want unreachable code
}

func labels() {
outer:
	for {
		for {
			break outer
		}
	}
	println()
	goto end
	println() // want unreachable code
end:
	println()
}

func panics() {
	func() {
		panic := print
		panic(1)
		println()
	}()
	panic(1)
	println() // want unreachable code
}

func choices(x int) {
	switch x {
	case 1:
		return
	default:
		panic(1)
	}
	println() // want unreachable code
}
"#,
    )]);
}

#[test]
fn a_declared_panic_does_not_end_the_flow() {
    check(&[(
        "a.go",
        "package a\n\nfunc panic(int) {}\n\nfunc a() {\n\tpanic(1)\n\tprintln()\n}\n",
    )]);
}

#[test]
fn struct_tags() {
    check(&[
        (
            "a.go",
            r#"package a

type A struct {
	B int `json:"b"`
	C int `json:"b"` // want struct field C repeats json tag "b" also at a.go:4
	D int `json: "d"` // want struct field tag `json: "d"` not compatible with reflect.StructTag.Get: bad syntax for struct tag value
	e int `json:"e"` // want struct field e has json tag but is not exported
	F int `json:"f, omitempty"` // want struct field tag `json:"f, omitempty"` not compatible with reflect.StructTag.Get: suspicious space in struct tag value
	G int `json:"g",xml:"g"` // want struct field tag `json:"g",xml:"g"` not compatible with reflect.StructTag.Get: key:"value" pairs not separated by spaces
	H int `x` // want struct field tag `x` not compatible with reflect.StructTag.Get: bad syntax for struct tag pair
	i int `json:"-"`
}

type J struct {
	K // want struct field Q repeats json tag "q" also at b.go:4
	L int `json:"k"`
	M int `json:"n"`
	N int `json:"n,omitempty"` // want struct field N repeats json tag "n" also at a.go:17
}

type O struct {
	K // want struct field Q repeats json tag "q" also at b.go:4
}
"#,
        ),
        (
            "b.go",
            r#"package a

type K struct {
	P int `json:"q"`
	Q int `json:"q"` // want struct field Q repeats json tag "q" also at b.go:4
}
"#,
        ),
    ]);
}

#[test]
fn build_constraints() {
    let sources = [
        ("a.go", "package a\n"),
        (
            "b.go",
            "//go:build ignore\n// +build other\n\npackage a\n\n//go:build linux\n",
        ),
        ("c.go", "//go:build ignore\n// +build other\n\npackage a\n"),
    ];
    let finding = |file: &str, line, message: &str| (file.to_owned(), line, message.to_owned());
    assert_eq!(
        findings(&sources),
        [
            finding("b.go", 6, "misplaced //go:build comment"),
            finding("c.go", 2, "+build lines do not match //go:build condition"),
        ]
    );
}

#[test]
fn a_directory_without_a_file_for_this_platform_is_not_checked() {
    check(&[(
        "a.go",
        "//go:build ignore\n\npackage a\n\n//go:build linux\n",
    )]);
}

#[test]
fn directives() {
    check(&[(
        "a.go",
        "//go:debug x=y // want //go:debug directive only valid in package main or test\n\npackage a\n\n//go:noinline\u{a0}x // want invalid space '\\u00a0' in //go:noinline directive\nfunc a() {}\n",
    )]);
}

#[test]
fn test_functions() {
    check(&[(
        "a_test.go",
        r#"package a

import "testing"

func Testlower(t *testing.T) {} // want Testlower has malformed name: first letter after 'Test' must not be lowercase

func TestUpper(t *testing.T) {}

func Testhelper(n int) {}

func Example_Bad() {} // want Example_Bad has malformed example suffix: Bad

func Example_good() int { // want Example_good should return nothing
	// Output: 1 // want output comment block must be the last comment block

	// 2
	return 1
}

type T struct{ Field int }

func (*T) Method() {}

type U struct{ T }

func ExampleT_Method() {}

func ExampleT_Field() {}

func ExampleT_Other() {} // want ExampleT_Other refers to unknown field or method: T.Other

func ExampleTestUpper_Case() {} // want ExampleTestUpper_Case refers to unknown field or method: TestUpper.Case

func ExampleU_Method() {}

func ExampleT_good() {}
"#,
    )]);
}

#[test]
fn calls() {
    check(&[(
        "a.go",
        r#"package a

import (
	"errors"
	"fmt"
	"sync/atomic"
	"time"
)

func a(x []int, n int32, start time.Time) {
	x = append(x) // want append with no values
	fmt.Sprintf("a") // want result of fmt.Sprintf call not used
	fmt.Println("a")
	n = atomic.AddInt32(&n, 1) // want direct assignment to atomic value
	m := atomic.AddInt32(&n, 1)
	defer fmt.Println(m, time.Since(start)) // want call to time.Since is not deferred
	defer func() { fmt.Println(time.Since(start)) }()
	func(fmt error) {
		_ = fmt.Error()
	}(errors.New("b"))
	append := func([]int) {}
	append(x)
}
"#,
    )]);
}

#[test]
fn operands() {
    check(&[(
        "a.go",
        r#"package a

const limit = 3

type T struct{ n int }

func (t *T) next() int { t.n++; return t.n }

func a(t *T, x, y int, m map[int]int) bool {
	x = x // want self-assignment of x
	t.n = t.n // want self-assignment of t.n
	m[x] = m[x]
	x, y = y, x
	t.next()
	if x == 1 || y == 1 || x == 1 { // want redundant or: x == 1 || x == 1
		return x != 1 || x != limit // want suspect or: x != 1 || x != limit
	}
	return t.next() == 1 && t.next() == 1
}
"#,
    )]);
}

#[test]
fn a_package_that_does_not_parse_is_not_checked() {
    check(&[
        (
            "a.go",
            "package a\n\nfunc a() int {\n\treturn 1\n\tprintln()\n}\n",
        ),
        ("b.go", "package a\n\nfunc {\n"),
    ]);
}

#[test]
fn comparisons_of_functions_with_nil() {
    check(&[(
        "a.go",
        r#"package a

func f() {}

func a(g func()) bool {
	if f == nil { // want comparison of function f == nil is always false
		return nil != f // want comparison of function f != nil is always true
	}
	return g == nil
}
"#,
    )]);
}

#[test]
fn methods_with_a_well_known_name() {
    check(&[(
        "a.go",
        r#"package a

import (
	"encoding/xml"
	"fmt"
	"io"
)

type T struct{}

func (T) Seek(at int64) error { return nil } // want method Seek(at int64) error should have signature Seek(int64, int) (int64, error)

func (T) Scan(rows int) error { return nil }

func (T) ReadByte() byte { return 0 } // want method ReadByte() byte should have signature ReadByte() (byte, error)

func (T) MarshalXML(e *xml.Encoder) error { return nil } // want method MarshalXML(e *xml.Encoder) error should have signature MarshalXML(*xml.Encoder, xml.StartElement) error

func (T) Format(s fmt.State, verb rune) {}

func (T) WriteTo(w io.Writer) (n int64, err error) { return 0, nil }

func (T) Is(other T) bool { return true }

type E struct{}

func (*E) Error() string { return "" }

func (*E) Is(other E) bool { return true } // want method Is(other a.E) bool should have signature Is(error) bool

func (*E) As(target interface{}) bool { return true }

func (E) Unwrap() {}

func (*E) Unwrap2() {}

type I interface {
	error
	Unwrap() int // want method Unwrap() should have signature Unwrap() error or Unwrap() []error
}
"#,
    )]);
}

#[test]
fn the_environment_chooses_the_platform_and_the_tags() {
    let assign = |constraint: &str| {
        format!("//go:build {constraint}\n\npackage p\n\nfunc f(x int) {{\n\tx = x\n}}\n")
    };
    let is_built = |variables: &[(&str, &str)], constraint: &str| {
        let text = assign(constraint);
        let variable = |name: &str| {
            let set = variables.iter().find(|(set, _)| *set == name);
            set.map(|(_, value)| (*value).to_owned())
        };
        let sources = [Source {
            name: "a.go",
            text: &text,
        }];
        let found = vet(&Platform::named(variable), &sources);
        !found.unwrap_or_default().is_empty()
    };
    let flags = [("GOFLAGS", "-buildvcs=false '-tags=one,two' --mod=mod")];
    assert!(is_built(&flags, "one && two && !three"));
    assert!(is_built(&[("GOFLAGS", "")], "!one && cgo"));
    let plan9 = [("GOOS", "plan9"), ("GOARCH", "386")];
    assert!(is_built(&plan9, "plan9 && 386 && !unix && !cgo"));
    assert!(is_built(&[("CGO_ENABLED", "0")], "!cgo"));
}

#[test]
fn programs_that_share_a_folder_are_checked_with_each_other() {
    let first = "package main\n\nfunc main() { die() }\n\nfunc die() {}\n\ntype T struct{}\n\nfunc (T) Error() string { return \"\" }\n\ntype S struct{}\n\nfunc (S) Error() string { return \"\" }\n";
    let second = "package main\n\nfunc main() { _ = die == nil }\n\nfunc (T) Unwrap() []string { return nil }\n\ntype S struct{}\n\nfunc (S) Unwrap() []string { return nil }\n";
    let sources = [("a.go", first), ("b.go", second)].map(|(name, text)| Source { name, text });
    let found: Vec<_> = vet_loose(&Platform::host(), &sources, true)
        .unwrap()
        .into_iter()
        .map(|finding| (finding.file, finding.line, finding.analyzer))
        .collect();
    assert_eq!(
        found,
        [
            ("b.go".to_owned(), 3, "nilfunc"),
            ("b.go".to_owned(), 5, "stdmethods")
        ]
    );
}

#[test]
fn only_files_left_out_of_the_build_are_checked_alone() {
    let plan9 = Platform::named(|name| match name {
        "GOOS" => Some("plan9".to_owned()),
        "GOARCH" => Some("386".to_owned()),
        _ => None,
    });
    let body = "func f(x int) {\n\tx = x\n}\n";
    let built = [
        ("a.go", format!("package p\n\n{body}")),
        ("a_plan9.go", format!("package p\n\n{body}")),
        (
            "text.go",
            format!("package p\n\n// package documentation\n{body}"),
        ),
        ("near.go", format!("package documentation_x\n\n{body}")),
    ];
    let left_out = [
        ("_a.go", format!("package p\n\n{body}")),
        (".a.go", format!("package p\n\n{body}")),
        ("a_linux.go", format!("package p\n\n{body}")),
        ("c.go", format!("package p\n\nimport \"C\"\n\n{body}")),
        ("doc.go", format!("package documentation\n\n{body}")),
        (
            "gen.go",
            format!("//go:build ignore\n\npackage p\n\n{body}"),
        ),
    ];
    let sources: Vec<_> = built
        .iter()
        .chain(&left_out)
        .map(|(name, text)| Source { name, text })
        .collect();
    let mut found: Vec<_> = vet_left_out(&plan9, &sources)
        .unwrap()
        .into_iter()
        .map(|finding| finding.file)
        .collect();
    found.sort();
    let mut wanted = left_out.map(|(name, _)| name);
    wanted.sort_unstable();
    assert_eq!(found, wanted);
}

#[test]
fn text_that_looks_like_a_package_clause_or_an_import_keeps_the_file() {
    let no_cgo = Platform::named(|name| (name == "CGO_ENABLED").then(|| "0".to_owned()));
    let sources = [
        ("a.go", "package p\n\ntype T struct{}\n"),
        (
            "a_test.go",
            "package p\n\nfunc ExampleT_M() {}\n\nfunc ExampleT_N() {}\n",
        ),
        (
            "doc.go",
            "/*\npackage documentation lives here.\n*/\npackage p\n\nfunc (T) M() {}\n",
        ),
        (
            "raw.go",
            "package p\n\nconst header = `\nimport \"C\"\n`\n\nfunc (T) N() {}\n",
        ),
    ]
    .map(|(name, text)| Source { name, text });
    assert_eq!(vet(&no_cgo, &sources), Some(Vec::new()));
    assert_eq!(vet_left_out(&no_cgo, &sources), Some(Vec::new()));
}

#[test]
fn the_tags_of_the_installed_go_decide() {
    let text = |constraint: &str| {
        format!("//go:build {constraint}\n\npackage p\n\nfunc f(x int) {{\n\tx = x\n}}\n")
    };
    let tags = ["one", "go1.23", "go1.24", "amd64.v1"].map(str::to_owned);
    let old = Platform::exact("linux", "amd64", false, tags.to_vec());
    let is_left_out = |constraint: &str| {
        let text = text(constraint);
        let sources = [Source {
            name: "a.go",
            text: &text,
        }];
        !vet_left_out(&old, &sources).unwrap().is_empty()
    };
    for left_out in ["go1.26", "goexperiment.jsonv2", "!amd64.v1", "cgo", "two"] {
        assert!(is_left_out(left_out), "{left_out}");
    }
    for built in ["go1.24", "!go1.28", "one", "unix && gc && linux", "!cgo"] {
        assert!(!is_left_out(built), "{built}");
    }
}
