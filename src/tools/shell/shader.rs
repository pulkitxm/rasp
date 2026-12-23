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
        r"^(?:(?:uniform|varying|attribute|in|out|inout|const|static|shared|groupshared|inline|typedef",
        r"|precision|layout|struct|cbuffer|void|flat|smooth|centroid|invariant|highp|mediump|lowp",
        r"|(?:float|half|double|u?int|bool)(?:[1-4](?:x[1-4])?)?|[biud]?vec[234]|mat[234](?:x[234])?",
        r"|[iu]?(?:sampler|image)[1-9C]\w*|Sampler\w*|(?:RW)?(?:Texture|Buffer|StructuredBuffer)\w*)",
        r"(?:\s+[\w<]|\s*[(<]|$)",
        r"|[A-Za-z_]\w*(?:\s+[A-Za-z_]\w*)+\s*(?:\((?:\s*\w[^)]*[),]|$)|\[[^\]]*\]\s*[;=])",
        r"|[A-Z]\w*\s+[A-Za-z_]\w*\s*[;(]",
        r"|[A-Z_][A-Z0-9_]*\(\s*\w",
        r"|\[{1,2}\w",
        r"|[A-Za-z_][\w.\[\]]*\s+[-+*/]?=\s)",
    ))
    .ok()
});

pub(super) fn is_shader(text: &str) -> bool {
    let text = text.trim_start_matches('\u{feff}');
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
            "#define N 4\nLight lights[N];\n",
            "#define N 4\nLight sun;\n",
            "#include \"a.sh\"\nSamplerState s_linear;\n",
            "#define A 1\nsampler2D s_tex;\n",
            "#include \"a.sh\"\nshared uint counts[4];\n",
            "#define A 1\nin vec3 a_position;\n",
            "#define A 1\ninvariant gl_Position;\n",
            "#define A 1\ncbuffer Frame\n{\n",
            "#define A 1\nTexture2D<float4> t;\n",
            "#define A 1\nTexture2D    t : REGISTER(t, 1);\n",
            "#define A 1\nlayout(location = 0) out vec4 color;\n",
            "#define A 1\n[numthreads(8, 8, 1)]\nvoid main()\n",
            "#define A 1\nMaterial defaultMaterial()\n{\n",
            "#define A 1\nMaterial shade(\n  vec3 a)\n{\n",
            "#define A 1\ncolor.rgb *= u_tint.rgb;\n",
            "\u{feff}#ifndef COMMON_SH\n#define COMMON_SH\nuniform vec4 u_color;\n",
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
        ] {
            assert!(!is_shader(text), "{text:?}");
        }
    }
}
