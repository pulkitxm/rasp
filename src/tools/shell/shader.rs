use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

const DIRECTIVES: &[&str] = &[
    "#include <",
    "#include \"",
    "#define ",
    "#ifdef ",
    "#ifndef ",
];

const DIRECTIVE_NAMES: &[&str] = &[
    "define",
    "elif",
    "else",
    "endif",
    "error",
    "extension",
    "if",
    "ifdef",
    "ifndef",
    "import",
    "include",
    "line",
    "pragma",
    "undef",
    "version",
    "warning",
];

const CLOSERS: [char; 2] = [')', '`'];
const SHADER_INPUTS: &[&str] = &["$input", "$output", "$raw"];

static OPEN_QUOTE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"^(?:[^"'\\]|\\.|"(?:[^"\\]|\\.)*"|'[^']*')*"#,
        r#"(?:"(?:[^"\\]|\\.)*\\?|(?:^|[^\w"'\\]|\\.|"(?:[^"\\]|\\.)*"|'[^']*')'[^']*)$"#,
    ))
    .ok()
});

static SCRIPT_CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:fi|done|esac)\s*(?:$|[;&|<>)])|;;$|(?:^|;\s*)then$|;\s*do$",
        r#"|`|\$[\w{(@#?*"'!]"#,
        r"|^(?:if|elif|while|until)\s+[^(\s]|^function\s+\w",
        r#"|^\[{1,2}\s+(?:-[a-z]\s|["!])"#,
        r"|^[A-Za-z_]\w*\+?=[^\s=][^;,]*$",
        r"|>\s*/dev/null|[0-9]>&[0-9]",
        r"|^(?:alias|awk|cat|cd|chmod|cp|curl|declare|echo|eval|exec|exit|export|find|git|grep",
        r"|local|make|mkdir|mv|printf|python3?|readonly|rm|sed|set|shift|source|sudo|test|touch",
        r"|trap|unset|wget|\.)\s+[^=(\s]",
    ))
    .ok()
});

static SHELL_STATEMENT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"`|\$\(|=\$|^[^=]*\$[^=]*$",
        r"|^(?:cat|cd|chmod|cp|curl|echo|exec|exit|git|grep|mkdir|mv|rm|sed|sudo|touch|unset|wget)",
        r"\s+[^=(\s]",
    ))
    .ok()
});

static C_CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\$|;$|\w\([^)\s]|(?:^|\s)//|/\*|^\{$|^[A-Z][A-Z0-9_]*(?:\(\))?$").ok()
});

pub(super) fn is_shader(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}');
    if text.starts_with("#!") {
        return false;
    }
    let start = text.trim_start();
    if start.starts_with("//") || start.starts_with("/*") {
        return true;
    }
    let Some(directive) = text
        .lines()
        .position(|line| DIRECTIVES.iter().any(|name| line.starts_with(name)))
    else {
        return false;
    };
    let before: Vec<&str> = text.lines().take(directive).collect();
    let before = before.join("\n");
    let is_quoted = code_lines(&before)
        .into_iter()
        .filter(|line| !line.starts_with('#'))
        .any(|line| {
            line.contains("<<<") || line.ends_with(['\'', '"']) || matches(&OPEN_QUOTE, line)
        });
    if is_quoted || has_here_document(text) {
        return false;
    }
    let code = code_lines(text);
    if code.iter().any(|line| is_shellcheck_comment(line)) {
        return false;
    }
    let (statements, others): (Vec<&str>, Vec<&str>) = code
        .iter()
        .copied()
        .partition(|line| is_statement(line) && !matches(&SHELL_STATEMENT, line));
    let scripts = others.iter().filter(|line| is_script(line)).count();
    scripts <= statements.len()
        && (code.is_empty() || code.iter().any(|line| matches(&C_CODE, line)))
}

fn has_here_document(text: &str) -> bool {
    let last: HashMap<(bool, &str), usize> = text
        .lines()
        .enumerate()
        .flat_map(|(at, line)| {
            let end = line.trim_end();
            [
                ((false, end), at),
                ((true, end.trim_start_matches('\t')), at),
            ]
        })
        .collect();
    let closed: HashMap<(bool, &str), usize> = last
        .iter()
        .map(|((is_indented, end), at)| ((*is_indented, end.trim_end_matches(CLOSERS)), *at))
        .fold(HashMap::new(), |mut closed, (end, at)| {
            let latest = closed.entry(end).or_insert(at);
            *latest = at.max(*latest);
            closed
        });
    let mut is_substituted = false;
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.starts_with('#') && !line.trim_start().starts_with("//"))
        .any(|(at, line)| {
            is_substituted |= line.contains("$(");
            let ends = if is_substituted || ["<(", "`"].iter().any(|open| line.contains(open)) {
                &closed
            } else {
                &last
            };
            here_documents(line).any(|(is_indented, end)| {
                ends.get(&(is_indented, end.trim_end()))
                    .is_some_and(|end| *end > at)
            })
        })
}

fn here_documents(line: &str) -> impl Iterator<Item = (bool, String)> {
    let mut rest = line;
    std::iter::from_fn(move || {
        loop {
            let (_, after) = rest.split_once("<<")?;
            let word = after.trim_start_matches('<');
            rest = word;
            if word.len() < after.len() {
                continue;
            }
            let end = word.strip_prefix('-');
            let name = end.unwrap_or(word);
            let is_a_shift = name.starts_with(char::is_whitespace) && is_number(name.trim_start());
            if let Some(name) = delimiter(name.trim_start()).filter(|_| !is_a_shift) {
                return Some((end.is_some(), name));
            }
        }
    })
}

fn is_number(text: &str) -> bool {
    let number = text
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or_default()
        .trim_end_matches(['u', 'U']);
    let hex = number
        .strip_prefix("0x")
        .or_else(|| number.strip_prefix("0X"));
    !number.is_empty()
        && hex.map_or_else(
            || number.chars().all(|c| c.is_ascii_digit()),
            |digits| digits.chars().all(|c| c.is_ascii_hexdigit()),
        )
}

fn delimiter(word: &str) -> Option<String> {
    let mut name = String::new();
    let mut quote = None;
    let mut is_quoted = false;
    let mut chars = word.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quote) {
            (_, Some(open)) if c == open => quote = None,
            ('$', None) if matches!(chars.peek(), Some('\'' | '"')) => {}
            ('\'' | '"', None) => {
                quote = Some(c);
                is_quoted = true;
            }
            ('\\', Some('"')) if !matches!(chars.peek(), Some('$' | '`' | '"' | '\\')) => {
                name.push(c);
            }
            ('\\', None | Some('"')) => name.extend(chars.next()),
            (';' | '&' | '|' | '<' | '>' | '(' | ')' | '`', None) => break,
            (_, None) if c.is_whitespace() => break,
            _ => name.push(c),
        }
    }
    (is_quoted || !name.is_empty()).then_some(name)
}

fn is_statement(line: &str) -> bool {
    line.ends_with(';') && !line.ends_with(";;")
}

fn is_shellcheck_comment(line: &str) -> bool {
    line.strip_prefix('#')
        .is_some_and(|comment| comment.trim_start().starts_with("shellcheck "))
}

fn matches(pattern: &LazyLock<Option<Regex>>, line: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(line))
}

fn is_script(line: &str) -> bool {
    line.starts_with('#')
        || !SHADER_INPUTS.iter().any(|name| line.starts_with(name)) && matches(&SCRIPT_CODE, line)
}

fn is_shell_comment(line: &str) -> bool {
    line.strip_prefix('#').is_some_and(|comment| {
        let word = comment.trim_start();
        let name: &str = word
            .split(|c: char| !c.is_ascii_lowercase())
            .next()
            .unwrap_or_default();
        is_shellcheck_comment(line)
            || !word.is_empty() && word.len() < comment.len() && !DIRECTIVE_NAMES.contains(&name)
    })
}

fn code_lines(text: &str) -> Vec<&str> {
    let mut code = Vec::new();
    let mut lines = text.lines().map(str::trim).enumerate();
    let last_end = text
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains("*/"))
        .last()
        .map_or(0, |(at, _)| at);
    while let Some((at, line)) = lines.next() {
        if is_shell_comment(line) {
            code.push(line);
            continue;
        }
        if line.starts_with('#') {
            let mut last = Some(line);
            while last.is_some_and(|last| last.ends_with('\\')) {
                last = lines.next().map(|(_, line)| line);
            }
            continue;
        }
        let end = comment_start(line).unwrap_or(line.len());
        let (before, comment) = line.split_at_checked(end).unwrap_or((line, ""));
        if !before.is_empty() {
            code.push(before.trim_end());
        }
        if comment.starts_with("/*") && !comment.contains("*/") && at < last_end {
            while lines.next().is_some_and(|(_, line)| !line.contains("*/")) {}
        }
    }
    code
}

fn comment_start(line: &str) -> Option<usize> {
    line.match_indices('/').map(|(at, _)| at).find(|at| {
        let (Some(before), Some(rest)) = (line.get(..*at), line.get(*at..)) else {
            return false;
        };
        let is_comment = rest.starts_with("//") || rest.starts_with("/*");
        let is_after_a_name = before.ends_with([',', ']']);
        is_comment
            && !before.contains("${")
            && (before.is_empty()
                || before.ends_with([' ', '\t', ';', '{', '}', ')'])
                || is_after_a_name && !is_a_glob(rest))
    })
}

fn is_a_glob(text: &str) -> bool {
    text.strip_prefix("/*").is_some_and(|rest| {
        !rest.contains("*/")
            && !rest.is_empty()
            && !rest.starts_with(|c: char| c.is_whitespace() || c == '*')
    })
}

#[cfg(test)]
mod tests {
    use super::is_shader;

    #[test]
    fn shader_headers_are_told_from_scripts() {
        for text in [
            "#ifndef COMMON_SH\n#define COMMON_SH\n",
            "#include \"common.sh\"\n",
            "\nuniform vec4 u_params[2];\n#define u_time u_params[0].x\n",
            "/*\n * Shared.\n */\nuniform vec4 u_color;\n",
            "// Noise.\nuniform vec4 u_seed;\n",
            "#define add(a, b) \\\n  echo \\\n  a + b\nvec2 blinn(vec3 light, vec3 normal)\n{\n",
            "#define u_ambient u_params[0].x\n{\n\tvec3 v = v_view;\n",
            "#include \"bgfx_compute.sh\"\r\n\r\nBUFFER_RW(u_counter, uint, 4);\r\n",
            "#ifdef GL_ES\nprecision highp float;\n#endif\n",
            "#define PI 3.14\nmyStruct shade(myStruct one,\n  int two)\n",
            "#define N 4\nfloat4x4 u_bones[N];\nfloat3 f(float3 x)\n",
            "#define N 4\nLight lights[N];\n",
            "#define N 4\nLight sun;\n",
            "#include \"a.sh\"\nSamplerState s_linear;\n",
            "#define A 1\nsampler2D s_tex;\n",
            "#include \"a.sh\"\nshared uint counts[4];\n",
            "#define A 1\nin vec3 a_position;\n",
            "uniform vec4 u_a; // the sun's \"color\n#define A 1\nuniform vec4 u_b;\n",
            "uniform vec4 u_a; /* don't\n * change the light's size */\n#define A 1\nuniform vec4 u_b;\n",
            "#define A 1\ninvariant gl_Position;\n",
            "const uint k = 1u << 3; // x\n#define A 1\nvoid main()\n{\n}\n",
            "uint f() { return 1u << 3; }\n#define A 1\nvec4 b;\n",
            "const uint k = 1u << 3\n  | 1u;\n#define A 1\nvec4 b;\n",
            "uniform vec4 u_a; /* x */\n/*\n * Say \"hi\"\n */\n#define A 1\nvec4 b;\n",
            "#define A 1\nuint y = a << 8;\nuint t[2] = uint[2](\n4,\n8\n);\n",
            "#define A 1\nuint f() { return (x << shift);\n}\nuint g(uint x, uint\nshift)\n{\n}\n",
            "uniform vec4 u[2]// 5\" wide\n;\n#include \"common.sh\"\nvoid main()\n{\n}\n",
            "$input a_position,/* a 'quoted\n word' */ b\n#include \"common.sh\"\nvoid main()\n{\n}\n",
            "$input v_a // see << there\n#define A 1\nvec4 b;\n",
            "$input v_a\n\n/*\n * The \"sun and\n * moon\" light.\n */\n#include \"common.sh\"\nvoid main()\n{\n}\n",
            "uniform vec4 u_a;// \"light\n#define A 1\nvec4 b;\n",
            "#define A 1\ncbuffer Frame\n{\n",
            "#define A 1\nTexture2D<float4> t;\n",
            "#define A 1\nTexture2D    t : REGISTER(t, 1);\n",
            "#define A 1\nlayout(location = 0) out vec4 color;\n",
            "#define A 1\n[numthreads(8, 8, 1)]\nvoid main()\n",
            "#define A 1\nMaterial defaultMaterial()\n{\n",
            "#define A 1\nMaterial shade(\n  vec3 a)\n{\n",
            "#define A 1\ncolor.rgb *= u_tint.rgb;\n",
            "\u{feff}#ifndef COMMON_SH\n#define COMMON_SH\nuniform vec4 u_color;\n",
            "$input v_texcoord0,   v_color0\n\n#include \"common.sh\"\n\nuniform vec4 u_tint;\n",
            "#include \"a.sh\"\nLight  sun = u_sun;\n",
            "#include \"a.sh\"\nmaterial_t  m = x;\n",
            "#define A 1\nreturn   A;\n",
            "#define A 1\ndiscard;\n",
            "#define A 1\nx  <<= 1;\n",
            "#define A 1\nFOO()\nfloat  y;\n",
            "#define A 1\nBEGIN_X\nvec4  x;\n",
            "#define A 1\nSAMPLER2D (s_tex, 0);\n",
            "#define N (1 << 2)\nuniform uint u_n;\n",
            "uniform  uint u_n;\n#define N  (1 << 2)\n",
            "uint x  = 1 << 2;\n#define N  4\n",
            "#define A 1\nuint mask = (1u << bits) - f(\n  a,\n  bits\n);\n",
            "#define A 1\nuint mask = (1u<<bits) - f(\n\ta,\n\tbits\n);\n",
            "#define A 1\nIMPORT_UNIFORMS()\nIMPORT_SAMPLERS()\n",
            "#ifndef A\n#define A\nMY_MACRO\n#endif\n",
            "#define A 1\nif (A > 0)\n{\n  x = y;\n}\n",
            "#define A 1\nfloat x = 1.0; // costs $x\n",
            "#define A 1\nsource *= 2.0;\ntest -= 1.0;\n",
            "#define A 1\nx=u_a.x*\n  2.0;\n",
            "#define A 1\nuint x = 1 <<BITS;\n",
            "#define A 1\n# Shared inputs\nuniform vec4 u_tint;\n",
            "#define A 1\nvec4 $name = x;\n",
            "#define A 1\nfloat x = a;;\nfloat y;\n",
            "#define A 1\nfloat  y; /* start\n costs $x\n*/\n",
            "uniform vec4 u_a;\n/*\n  printf doesn't work here\n*/\n#define A 1\n",
            "#import \"common.sh\"\n#ifdef GL_ES\nprecision highp float;\n#endif\nuniform vec4 u_a;\n",
            "#define A 1\nuint t[3] = uint[3](\na << 8,\n8,\na << 0x1Fu\n+\n0x1Fu\n);\nvec4 b;\n",
            "uniform vec4 u[2]/* 5\" wide\n */;\n#include \"common.sh\"\nvoid main()\n{\n}\n",
            "#pragma include \"common.sh\"\n#define PI 3.14\nuniform vec4 u_a;\n",
            "#if !defined(A)\n#error \"no A\"\n#endif\n#define B 1\nuniform vec4 u_a;\n",
        ] {
            assert!(is_shader(text), "{text:?}");
        }
        for text in [
            "",
            "#!/bin/sh\n#define A 1\n",
            "cat >a.c <<EOF\n#include <stdio.h>\nEOF\n",
            "#define the probe\ncat >a.c << 'EOF'\nint a;\nint b;\nint c;\nEOF\n",
            "cat >a.c<<EOF\n#include <a.h>\nint a;\nint b;\nint c;\nEOF\n",
            "#define the probe\ncat >a.c<<'EOF'\nint a;\nint b;\nint c;\nEOF\n",
            "cat >a.c <<'END CODE'\n#include <a.h>\nint a;\nint b;\nint c;\nEND CODE\n",
            "cat >a.c <<'END CODE';\n#include <a.h>\nint a;\nint b;\nint c;\nEND CODE\n",
            "flags=$((1 << 3));\n#define the pigeon run\ndart run pigeon --input $1\n",
            "# x << y\n#define the folders\ncd build;\nrm *.o;\necho `date`;\n",
            "\u{feff}#define the folders\ncd $1;\nrm -rf $2;\n",
            "mask=$((1 << 3));\n#define the tools\ncd $1\nrm -rf $2;\n",
            "# bits: 1 << 3\n#define the list\nXa;\necho $NAME;\n",
            "cat >a.c <<EOF-C\n#include <a.h>\nint a;\nint b;\nint c;\nEOF-C\n",
            "cat >a.c <<!\n#include <a.h>\nint a;\nint b;\nint c;\n!\n",
            "cat 0<<1 >a.c\n#include <a.h>\nint a;\nint b;\nint c;\n1\n",
            "a=$(cat <<EOF\n#include <a.h>\nint a;\nint b;\nint c;\nEOF)\n",
            "read -r a <<<$1\necho '\n#include <a.h>\nint a;\nint b;\nint c;\n' >a.c\n",
            "a=$((1 << 3))\necho '\n#include <a.h>\nint a;\nint b;\nint c;\n' >a.c\n",
            "#define the probe\ncat >a.c <<-EOF\n\tint a;\n\tint b;\n\tint c;\n\tEOF\n",
            "# Write the test\necho '\n#define A (1 << 0)\nint a;\nint b;\nint c;\n' >a.c\ncc -c a.c\n",
            "# include the helpers\n. ./helpers.sh\n",
            "#include the helpers\n. ./helpers.sh\n",
            "/usr/bin/true\n",
            "#define the folders\nroot=/tmp\n",
            "#define the folders\r\nexport root=/tmp\r\n",
            "echo start\nsed -i '/#include <a>/a\\\n#include \"b.h\"\n' c.h\n",
            "build() {\n  echo '\n#define A 1\n' >a.h\n}\n",
            "function build () {\n  echo \"\n#define A 1\n\" >a.h\n}\n",
            "if(test -f a.h); then\n  echo '\n#define A 1\n' >a.h\nfi\n",
            "{\n  echo '\n#define A 1\n'\n} >a.h\n",
            "sudo apt update;\n#define the rest\nsudo apt upgrade -y\nsudo reboot\n",
            "#define the layout\nlayout=us\nsetxkbmap $layout\n",
            "#define the folder\nstatic=/var/www\nls $static/*\n",
            "#define the tool\nflat/build.sh $1\n",
            "#define the test\n[ -f a.h ] || exit 1\n",
            "#define the test\n[[ -f a.h ]] || exit 1\n",
            "#define the list\ndeclare -a names=(one two)\n",
            "#define the names\nexport A=1 B[1]=2\n",
            "#define the steps\nfunction build () {\n  make\n}\n",
            "#define the steps\nfunction build\n{\n  make\n}\n",
            "\u{feff}#define the steps\nmake all\n",
            "#define the dir\nlayout us\n",
            "#define the dir\nstatic build\nstruct build\n",
            "#define the dir\nout () {\n  Rscript \"$1\"\n}\n",
            "#define the dir\n# shellcheck shell=bash\nXvfb display;\n",
            "#shellcheck shell=bash\n#define the dir\nGET url;\n",
            "#define the dir\n# Say hello.\nhello\n",
            "#define the page\nxdg-open https://example.com\n",
            "SRC=\"#version 330\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "declare -r SRC=\"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "printf %s \"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "printf '%s\\n' 'int x;\n#define A 1\nint a;\nint b;\nint c;\n'\n",
            "SRC+=\"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "SRC=$'int x;\n#define A 1\nint a;\nint b;\nint c;\n'\n",
            "try_compile \"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "try_compile 'int x;\n#define A 1\nint a;\nint b;\nint c;\n'\n",
            "try_compile \"a \\\"b\\\" c;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "SRC=\"$HDR\"'int x;\n#define A 1\nint a;\nint b;\nint c;\n'\n",
            "cat >a.c <<'E'\"O\"\\F; ls\n#include <a.h>\nint a;\nint b;\nint c;\nEOF\n",
            "a=`cat <<EOF\n#include <a.h>\nint a;\nint b;\nint c;\nEOF`\n",
            "cat <<$'EOF' >a.c\n#include <a.h>\nint a;\nint b;\nint c;\nEOF\n",
            "cat <<'' >a.c\n#include <a.h>\nint a;\nint b;\nint c;\n\n",
            "cat <<\"a\\\"b\" >a.c\n#include <a.h>\nint a;\nint b;\nint c;\na\"b\n",
            "cat <<A - <<B >a.c\nx\n#include <a.h>\nint a;\nint b;\nint c;\nB\n",
            "A=1 SRC=\"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "local x; SRC=\"int x; // Probe\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "SRC=$(echo \"int x;\n#define A 1\nint a;\nint b;\nint c;\n\")\n",
            "true || echo \"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "cc -x c - <<<\"int x;\n#define A 1\nint a;\nint b;\nint c;\n\"\n",
            "export SRC='// Probe.\n#include <a.h>\nint a;\nint b;\nint c;\n'\n",
            "cc -x c ${CFLAGS[@]//-g/} -o a - <<< '\n#include <a.h>\nint a;\nint b;\nint c;\n'\n./a\n",
            "echo ${names[@]//-/_} '\n#include <a.h>\nint a;\nint b;\nint c;\n' >a.c\n",
            "echo ${a}//b '\n#include <a.h>\nint a;\nint b;\nint c;\n' >a.c\n",
            "rm -f out[0-9]/*.o; echo '\n#include <a.h>\nint a;\nint b;\nint c;\n' >a.c\n",
            "ls {a,b,/*}; echo '\n#include <a.h>\nint a;\nint b;\nint c;\n' >a.c\n",
            "cat << 2EOF >a.c\n#include <a.h>\nint a;\nint b;\nint c;\n2EOF\n",
            "a=$(\n  cat <<EOF\n#include <a.h>\nint a;\nint b;\nint c;\nEOF)\n",
            "cat <<\"a\\b\" >a.c\n#include <a.h>\nint a;\nint b;\nint c;\na\\b\n",
            "# Write the \"probe\"\necho '\n#define A 1\nint a;\nint b;\n' >a.c\n",
        ] {
            assert!(!is_shader(text), "{text:?}");
        }
    }
}
