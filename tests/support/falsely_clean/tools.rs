use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

pub(crate) const MARK: &str = "NFC_MARK";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Fault {
    None,
    Absent,
    NoStart,
    Fails,
    Killed,
    Hangs,
    Garbage,
    Nothing,
    Half,
    LeavesOut,
    Changes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Depth {
    EveryCall,
    MainCall,
}

pub(crate) struct Tool {
    pub(crate) name: &'static str,
    pub(crate) variable: &'static str,
    questions: &'static str,
    body: &'static str,
}

const HEAD: &str = r#"#!/bin/sh
fault=FAULT
depth=DEPTH
home=${0%/*}
marked() {
  [ -f "$1" ] || return 1
  while IFS= read -r line; do
    case "$line" in *NFC_MARK*) return 0;; esac
  done < "$1" 2>/dev/null
  return 1
}
kept() { [ "$fault" != LeavesOut ]; }
change() {
  [ "$fault" = Changes ] || return 0
  name=${1##*/}
  mkdir "$home/changed-$name" 2>/dev/null || return 0
  file=$(find "$home/../project" -name "$name")
  { cat "$file"; cat "$home/addition-$name"; } > "$home/new-$name"
  echo "$name" >> "$home/late-$$"
}
finish_changes() {
  [ -f "$home/late-$$" ] || return 0
  while read -r name; do
    cat "$home/new-$name" > "$(find "$home/../project" -name "$name")"
  done < "$home/late-$$"
}
trap finish_changes EXIT
say() {
  case "$fault" in
  Garbage) echo 'this is no result';;
  Nothing) ;;
  Half)
    size=$((${#1} / 2))
    printf "%.${size}s" "$1";;
  *) [ -z "$1" ] || printf '%s\n' "$1";;
  esac
}
break_down() {
  case "$fault" in
  Fails) exit 1;;
  Killed) kill -KILL $$;;
  Hangs) exec sleep 600;;
  esac
  if [ "$depth" = EveryCall ]; then
    case "$fault" in
    Garbage) echo 'this is no result'; exit 0;;
    Nothing) exit 0;;
    esac
  fi
}
[ "$depth" = MainCall ] || break_down
"#;

pub(crate) const TOOLS: &[Tool] = &[
    Tool {
        name: "lighthouse",
        variable: "RASP_LIGHTHOUSE",
        questions: "",
        body: r#"while read -r line; do
  scores='"performance":{"score":1},"accessibility":{"score":1},"best-practices":{"score":1},"seo":{"score":1}'
  kept || scores=
  say "{\"report\":{\"lighthouseVersion\":\"13.9.0\",\"categories\":{$scores},\"audits\":{}}}"
done"#,
    },
    Tool {
        name: "shellcheck",
        variable: "RASP_SHELLCHECK",
        questions: "",
        body: r#"list=
for arg in "$@"; do
  case "$arg" in
  -*) ;;
  *)
    change "$arg"
    if marked "$arg"; then
      list="$list${list:+,}{\"file\":\"$arg\",\"line\":1,\"endLine\":1,\"column\":1,\"endColumn\":2,\"level\":\"warning\",\"code\":2086,\"message\":\"marked\",\"fix\":null}"
    fi;;
  esac
done
case " $* " in
*json1*) say "{\"comments\":[$list]}";;
*) say "[$list]";;
esac
[ -z "$list" ]"#,
    },
    Tool {
        name: "shfmt",
        variable: "RASP_SHFMT",
        questions: "",
        body: r#"changed=
files=
for arg in "$@"; do
  case "$arg" in
  --filename=*) change "${arg#*=}";;
  -*) ;;
  *)
    files=yes
    change "$arg"
    sed 's/^ *//; s/   */ /g' "$arg" > "$arg.new"
    if ! cmp -s "$arg" "$arg.new"; then
      case "$fault" in
      Garbage | Nothing | Half) ;;
      *) cat "$arg.new" > "$arg";;
      esac
      changed="$changed${changed:+
}$arg"
    fi
    rm "$arg.new";;
  esac
done
if [ -z "$files" ]; then
  say "$(sed 's/^ *//; s/   */ /g')"
else
  say "$changed"
fi"#,
    },
    Tool {
        name: "go",
        variable: "RASP_GO",
        questions: "version|env|mod",
        body: r#"case "$1" in
version) echo 'go version go1.25.0 linux/amd64';;
env) printf 'linux\namd64\n0\n\n';;
list)
  files=
  for file in *.go; do
    kept || continue
    files="$files${files:+,}\"$file\""
  done
  say "{\"Dir\":\"$PWD\",\"GoFiles\":[$files]}";;
vet)
  found=
  for file in *.go; do
    change "$file"
    if marked "$file"; then
      found="{\"example.com/app\":{\"printf\":[{\"posn\":\"$PWD/$file:3:2\",\"message\":\"marked\"}]}}"
    fi
  done
  say "${found:-{\}}";;
esac"#,
    },
    Tool {
        name: "java",
        variable: "RASP_JAVA",
        questions: "-version",
        body: r#"case " $* " in
*" -version "*) echo 'openjdk version "21.0.1"' >&2; exit 0;;
esac
files=
report=
kind=
format=
for arg in "$@"; do
  case "$arg" in
  --format) format=yes;;
  --reporter=json,output=*) kind=ktlint; report=${arg#*output=};;
  *PmdCli*) kind=pmd;;
  *checkstyle*) [ -n "$kind" ] || kind=checkstyle;;
  -*) ;;
  *.java | *.kt | *.kts) files="$files $arg";;
  esac
done
found=
for file in $files; do
  change "$file"
  case "$kind" in
  ktlint)
    if [ -n "$format" ]; then
      case "$fault" in
      Garbage | Nothing | Half | LeavesOut) ;;
      *) sed 's/  */ /g; s/b=/b = /' "$file" > "$file.new"; cat "$file.new" > "$file"; rm "$file.new";;
      esac
    elif marked "$file"; then
      found="$found${found:+,}{\"file\":\"$file\",\"errors\":[{\"line\":1,\"column\":1,\"message\":\"marked\",\"rule\":\"standard:marked\"}]}"
    fi;;
  checkstyle)
    kept || continue
    error=
    if marked "$file"; then
      error='<error line="1" column="1" severity="warning" message="marked" source="com.puppycrawl.tools.checkstyle.checks.MarkedCheck"/>'
    fi
    found="$found<file name=\"$PWD/$file\">
$error
</file>
";;
  pmd)
    if marked "$file"; then
      found="$found${found:+,}{\"filename\":\"$file\",\"violations\":[{\"beginline\":1,\"begincolumn\":1,\"endline\":1,\"endcolumn\":2,\"description\":\"marked\",\"rule\":\"Marked\",\"priority\":3}]}"
    fi;;
  esac
done
case "$kind" in
ktlint) say "[$found]" > "$report"; [ -z "$found" ];;
checkstyle)
  say "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<checkstyle version=\"14.5.0\">
$found</checkstyle>";;
pmd) say "{\"formatVersion\":0,\"files\":[$found],\"processingErrors\":[],\"configurationErrors\":[]}"; [ -z "$found" ] || exit 4;;
esac"#,
    },
    Tool {
        name: "google-java-format",
        variable: "RASP_GOOGLE_JAVA_FORMAT",
        questions: "",
        body: r#"for arg in "$@"; do
  case "$arg" in
  *.java)
    change "$arg"
    case "$fault" in
    Garbage | Nothing | Half | LeavesOut) ;;
    *) sed 's/  *class/class/' "$arg" > "$arg.new"; cat "$arg.new" > "$arg"; rm "$arg.new";;
    esac;;
  esac
done
case "$fault" in
Garbage | Half) echo 'this is no result';;
esac"#,
    },
    Tool {
        name: "cargo",
        variable: "RASP_CARGO",
        questions: "metadata|--version",
        body: r#"case "$1" in
metadata) cat "$home/metadata";;
clippy)
  found=
  for file in rust/src/*.rs src/*.rs; do
    [ -f "$file" ] || continue
    change "$file"
    if marked "$file"; then
      found="{\"reason\":\"compiler-message\",\"message\":{\"message\":\"marked\",\"level\":\"warning\",\"code\":{\"code\":\"clippy::marked\"},\"spans\":[{\"file_name\":\"$file\",\"byte_start\":0,\"byte_end\":1,\"line_start\":1,\"line_end\":1,\"column_start\":1,\"column_end\":2,\"is_primary\":true,\"label\":null,\"suggested_replacement\":null,\"suggestion_applicability\":null}],\"children\":[]}}
"
    fi
  done
  crate=${home%/*}/project/rust
  built="{\"reason\":\"compiler-artifact\",\"package_id\":\"path+file://$crate#part@0.1.0\",\"manifest_path\":\"$crate/Cargo.toml\",\"target\":{\"kind\":[\"bin\"],\"crate_types\":[\"bin\"],\"name\":\"part\",\"src_path\":\"$crate/src/main.rs\",\"edition\":\"2024\",\"doc\":true,\"doctest\":false,\"test\":true},\"profile\":{\"opt_level\":\"0\",\"debuginfo\":2,\"debug_assertions\":true,\"overflow_checks\":true,\"test\":false},\"features\":[],\"filenames\":[\"$crate/target/debug/libpart.rmeta\"],\"executable\":null,\"fresh\":false}
"
  kept || { found=; built=; }
  say "$found$built{\"reason\":\"build-finished\",\"success\":true}";;
esac"#,
    },
    Tool {
        name: "dart",
        variable: "RASP_DART",
        questions: "--version|format",
        body: r#"case "$1" in
--version) echo 'Dart SDK version: 3.9.0 (stable) on "linux_x64"';;
analyze)
  found=
  for file in $(find . -name '*.dart'); do
    file=${file#./}
    change "$file"
    if marked "$file"; then
      found="WARNING|STATIC_WARNING|MARKED|$PWD/$file|1|1|2|marked"
    fi
  done
  say "$found";;
esac"#,
    },
    Tool {
        name: "mago",
        variable: "RASP_MAGO",
        questions: "",
        body: r#"found=
for arg in "$@"; do
  case "$arg" in
  *.php)
    change "$arg"
    if marked "$arg"; then
      found="$found${found:+,}{\"level\":\"Error\",\"code\":\"marked\",\"message\":\"marked\",\"notes\":[],\"help\":null,\"link\":null,\"annotations\":[{\"message\":null,\"kind\":\"Primary\",\"span\":{\"file_id\":{\"name\":\"$arg\",\"path\":\"$PWD/$arg\",\"size\":1,\"file_type\":\"Host\"},\"start\":{\"offset\":0,\"line\":0,\"column\":0},\"end\":{\"offset\":1,\"line\":0,\"column\":1}}}],\"edits\":[]}"
    fi;;
  esac
done
say "{\"issues\": [$found]}""#,
    },
    Tool {
        name: "lychee",
        variable: "RASP_LYCHEE",
        questions: "",
        body: r#"report=
found=
for arg in "$@"; do
  case "$arg" in
  --output=*) report=${arg#--output=};;
  *.md | *.mdx)
    change "$arg"
    if marked "$arg"; then
      found="$found${found:+,}\"$arg\":[{\"url\":\"file:///gone.md\",\"status\":{\"text\":\"marked\"},\"span\":{\"line\":1,\"column\":1}}]"
    fi;;
  esac
done
say "{\"success_map\":{},\"error_map\":{$found},\"timeout_map\":{}}" > "$report"
[ -z "$found" ] || exit 2"#,
    },
    Tool {
        name: "clang-tidy",
        variable: "RASP_CLANG_TIDY",
        questions: "--dump-config|--version",
        body: r#"case " $* " in
*" --dump-config "*) echo "Checks: '-*,bugprone-*'"; exit 0;;
*" --version "*) echo 'LLVM version 23.1.7'; exit 0;;
esac
found=
for arg in "$@"; do
  case "$arg" in
  -*) ;;
  *.c | *.cpp | *.h)
    change "$arg"
    if marked "$arg"; then
      found="$arg:1:1: warning: marked [bugprone-marked]"
    fi;;
  esac
done
say "$found""#,
    },
    Tool {
        name: "tflint",
        variable: "RASP_TFLINT",
        questions: "--init|--version",
        body: r#"case " $* " in
*" --init "* | *" --version "*) exit 0;;
esac
found=
for file in *.tf; do
  change "$file"
  if marked "$file"; then
    found="$found${found:+,}{\"rule\":{\"name\":\"aws_marked\",\"severity\":\"error\",\"link\":\"\"},\"message\":\"marked\",\"range\":{\"filename\":\"$file\",\"start\":{\"line\":1,\"column\":1},\"end\":{\"line\":1,\"column\":2}},\"callers\":[]}"
  fi
done
say "{\"issues\":[$found],\"errors\":[]}""#,
    },
];

const WITHOUT_LIMIT: [&str; 2] = ["go", "cargo"];

pub(crate) fn install(dir: &Path, tool: &Tool, fault: Fault, depth: Depth) {
    let path = dir.join(tool.name);
    let is_endless = fault == Fault::Hangs && WITHOUT_LIMIT.contains(&tool.name);
    let fault = if is_endless { Fault::None } else { fault };
    let mode = match fault {
        Fault::Absent => return,
        Fault::NoStart => 0o644,
        _ => 0o755,
    };
    let guard = if tool.questions.is_empty() {
        "break_down\n".to_owned()
    } else {
        let questions: Vec<String> = tool
            .questions
            .split('|')
            .map(|word| format!("*\" {word} \"*"))
            .collect();
        format!(
            "case \" $* \" in\n{}) ;;\n*) break_down;;\nesac\n",
            questions.join(" | ")
        )
    };
    let head = HEAD
        .replace("=FAULT", &format!("={fault:?}"))
        .replace("=DEPTH", &format!("={depth:?}"));
    std::fs::write(&path, format!("{head}{guard}{}\n", tool.body)).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
}

pub(crate) fn describe_crate(tools: &Path, root: &Path) {
    static KNOWN: std::sync::LazyLock<(String, String)> = std::sync::LazyLock::new(|| {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("rust/src")).unwrap();
        for (name, text) in crate::samples::BESIDE {
            if name.starts_with("rust/") {
                std::fs::write(root.join(name), text).unwrap();
            }
        }
        std::fs::write(root.join("rust/src/main.rs"), "fn main() {}\n").unwrap();
        let output = std::process::Command::new(env!("CARGO"))
            .args(["metadata", "--format-version", "1", "--offline"])
            .current_dir(root.join("rust"))
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        (root.to_string_lossy().into_owned(), text)
    });
    let (known, text) = &*KNOWN;
    let text = text.replace(known, &root.to_string_lossy());
    std::fs::write(tools.join("metadata"), text).unwrap();
}
