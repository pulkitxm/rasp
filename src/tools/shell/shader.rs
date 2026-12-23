use std::sync::LazyLock;

use regex::Regex;

const DIRECTIVES: &[&str] = &[
    "#include <",
    "#include \"",
    "#define ",
    "#ifdef ",
    "#ifndef ",
];

static SHADER_CODE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:uniform|varying|attribute|const|static|precision|layout|struct|void|flat|highp|mediump|lowp",
        r"|(?:float|half|double|u?int|bool)(?:[1-4](?:x[1-4])?)?|[biud]?vec[234]|mat[234](?:x[234])?",
        r"|[A-Za-z_]\w*(?:\s+[A-Za-z_]\w*)+\s*\(\s*\w[^)]*[),]|[A-Z_][A-Z0-9_]*\(\s*\w+)",
        r"(?:\W|$)",
    ))
    .ok()
});

pub(super) fn is_shader(text: &str) -> bool {
    if text.starts_with("#!") {
        return false;
    }
    let start = text.trim_start();
    start.starts_with("//")
        || start.starts_with("/*")
        || text
            .lines()
            .take_while(|line| !line.contains("<<"))
            .any(|line| DIRECTIVES.iter().any(|name| line.starts_with(name)))
            && first_code(text).is_none_or(|code| {
                SHADER_CODE
                    .as_ref()
                    .is_some_and(|shader| shader.is_match(code))
            })
}

fn first_code(text: &str) -> Option<&str> {
    let mut lines = text.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if line.starts_with('#') {
            let mut last = line;
            while last.ends_with('\\') {
                last = lines.next()?;
            }
        } else if line.starts_with("/*") {
            let mut last = line;
            while !last.contains("*/") {
                last = lines.next()?;
            }
        } else if !line.starts_with("//") && !matches!(line, "" | "{" | "}") {
            return Some(line);
        }
    }
    None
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
        ] {
            assert!(is_shader(text), "{text:?}");
        }
        for text in [
            "",
            "#!/bin/sh\n#define A 1\n",
            "cat >a.c <<EOF\n#include <stdio.h>\nEOF\n",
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
            "sudo apt update;\n#define the rest\n",
        ] {
            assert!(!is_shader(text), "{text:?}");
        }
    }
}
