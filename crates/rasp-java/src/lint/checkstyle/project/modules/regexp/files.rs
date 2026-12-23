use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;

#[derive(Clone, Copy)]
enum End {
    Any,
    Lf,
    Cr,
    CrLf,
    System,
}

pub(super) fn line_ending(options: &mut Options<'_>) -> Check {
    let choices = [("lf", "\n"), ("cr", "\r"), ("crlf", "\r\n")];
    let wanted = options.choice("lineEnding", "\n", &choices);
    Box::new(move |source, found| {
        let mut rest = source.file.source;
        let mut line = 0;
        while let Some((_, tail)) = rest
            .find(['\n', '\r'])
            .and_then(|at| rest.split_at_checked(at))
        {
            line += 1;
            let length = if tail.starts_with("\r\n") { 2 } else { 1 };
            let Some((ending, after)) = tail.split_at_checked(length) else {
                break;
            };
            if ending != wanted {
                found.line(line, "End the line with the configured line separator");
            }
            rest = after;
        }
    })
}

pub(super) fn last_newline(options: &mut Options<'_>) -> Check {
    let end = options.choice(
        "lineSeparator",
        End::Any,
        &[
            ("lf_cr_crlf", End::Any),
            ("lf", End::Lf),
            ("cr", End::Cr),
            ("crlf", End::CrLf),
            ("system", End::System),
        ],
    );
    Box::new(move |source, found| {
        let text = source.file.source;
        let is_right = match end {
            _ if text.is_empty() => !matches!(end, End::Lf),
            End::Any => text.ends_with(['\n', '\r']),
            End::Lf => text.ends_with('\n') && !text.ends_with("\r\n"),
            End::System => text.ends_with('\n'),
            End::Cr => text.ends_with('\r'),
            End::CrLf => text.ends_with("\r\n"),
        };
        if !is_right {
            found.line(1, "End the file with a line separator");
        }
    })
}

pub(super) fn name(options: &mut Options<'_>) -> Check {
    let folder = options.optional_pattern("folderPattern");
    let mut name = options.optional_pattern("fileNamePattern");
    if folder.is_none() && name.is_none() {
        name = Pattern::new("\\s");
    }
    let wants_match = options.flag("match", true);
    let ignores_extension = options.flag("ignoreFileNameExtensions", false);
    Box::new(move |source, found| {
        let Some((in_folder, file)) = split(source.file.path) else {
            return;
        };
        let file = if ignores_extension {
            file.rsplit_once('.')
                .map_or(file.as_str(), |(stem, _)| stem)
        } else {
            &file
        };
        let has_folder = folder.as_ref().map(|folder| folder.finds(&in_folder));
        let has_name = name.as_ref().map(|name| name.finds(file));
        let is_wrong = match (has_folder, has_name) {
            (None | Some(true), Some(has_name)) => has_name == wants_match,
            (Some(has_folder), None) => has_folder == wants_match,
            _ => false,
        };
        if is_wrong {
            found.line(1, "The name of the file breaks the pattern");
        }
    })
}

fn split(path: &str) -> Option<(String, String)> {
    let path = std::path::absolute(path).ok()?;
    let folder = path.parent()?.to_str()?.to_owned();
    Some((folder, path.file_name()?.to_str()?.to_owned()))
}

pub(super) fn other_files(options: &mut Options<'_>) -> Check {
    refuse_java(options);
    Box::new(|_, _| {})
}

pub(super) fn translation(options: &mut Options<'_>) -> Check {
    refuse_java(options);
    drop(options.pattern("baseName", "^messages.*$"));
    drop(options.words("requiredTranslations", ""));
    Box::new(|_, _| {})
}

fn refuse_java(options: &mut Options<'_>) {
    let extensions = options.words("fileExtensions", ".properties");
    let has_java = extensions
        .iter()
        .any(|extension| extension.trim_start_matches('.') == "java");
    if extensions.is_empty() || has_java {
        options.refuse("fileExtensions");
    }
}
