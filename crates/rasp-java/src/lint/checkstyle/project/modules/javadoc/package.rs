use super::super::super::Check;
use super::super::super::options::Options;
use std::path::Path;

pub(super) fn folder(options: &mut Options<'_>) -> Check {
    let allows_html = options.flag("allowLegacy", false);
    let extensions = options.words("fileExtensions", ".java");
    let is_java = |word: &String| word.trim_start_matches('.') == "java";
    if extensions.is_empty() || !extensions.iter().all(is_java) {
        options.refuse("fileExtensions");
    }
    Box::new(move |source, found| {
        if !source.is_first {
            return;
        }
        let folder = Path::new(source.file.path).parent();
        let has = |name: &str| folder.is_some_and(|folder| folder.join(name).exists());
        let has_html = has("package.html");
        if has("package-info.java") {
            if has_html {
                found.line(
                    1,
                    "Remove `package.html`, the folder has a `package-info.java`",
                );
            }
        } else if !(allows_html && has_html) {
            found.line(1, "Add a `package-info.java` to this folder");
        }
    })
}
