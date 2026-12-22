#![cfg(feature = "js")]

use std::process::Command;

fn fmt(name: &str, text: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join(name);
    std::fs::write(&path, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", name])
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn pages_with_freemarker_or_velocity_code_stay_as_written() {
    for page in [
        "<div>\n#set($a = 1) ## first\n#set($b = 2)\n#if($a == 1)\n<p>$b</p>\n#end\n</div>\n",
        "<ul>\n#foreach( $item in $items )\n<li>$item</li>\n#{end}\n</ul>\n",
        "<div>\n#parse(\"head.vm\")\n<p>a</p>\n</div>\n",
        "<#assign text = \"two  spaces\">\n<p>${text}</p>\n",
        "<@main.scaffold title=\"two  spaces\">\n<p>x</p>\n</@main.scaffold>\n",
        "<ul>\n<#list items as item>\n<li>${item}</li>\n</#list>\n</ul>\n",
        "<p>a</p>\n<#-- note\n  kept -->\n<p>b</p>\n",
        "[#if user?? && user.name == \"two  spaces\"]\n<p>${user.name}</p>\n[/#if]\n",
    ] {
        assert_eq!(fmt("page.html", page), page);
        let block = format!("# Title\n\n```html\n{page}```\n");
        assert_eq!(fmt("page.md", &block), block);
    }
}

#[test]
fn pages_that_only_look_like_templates_are_laid_out() {
    for (page, expected) in [
        (
            "<p>See #setup or issue #if12 [#12]   ##   $cost</p>\n",
            "<p>See #setup or issue #if12 [#12] ## $cost</p>\n",
        ),
        (
            "<a href=\"#end\">   Go to #end</a>\n",
            "<a href=\"#end\"> Go to #end</a>\n",
        ),
        (
            "<style>\n#if { color: red }\n</style>\n",
            "<style>\n  #if {\n    color: red;\n  }\n</style>\n",
        ),
    ] {
        assert_eq!(fmt("page.html", page), expected);
    }
}
