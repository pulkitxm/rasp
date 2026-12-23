use super::support::{method_name, receiver};
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::{File, Violation, tree};

const FILE: Kind = ("AvoidFileStream", 1);
const UPLOAD: Kind = ("UseIOStreamsWithApacheCommonsFileItem", 3);

const FILE_STREAMS: [&str; 4] = [
    "java.io.FileInputStream",
    "java.io.FileOutputStream",
    "java.io.FileReader",
    "java.io.FileWriter",
];

pub(super) fn of_files(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((ty, _)) = constructor_call(file, id) else {
            continue;
        };
        if FILE_STREAMS.iter().any(|name| types.is_a(ty, name)) {
            let message =
                "Avoid instantiating FileInputStream, FileOutputStream, FileReader, or FileWriter";
            report(file, found, FILE, tree::span(file, ty), message);
        }
    }
}

pub(super) fn of_uploads(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        if matches!(method_name(file, id), Some("get" | "getString"))
            && receiver(file, id).is_some_and(|item| {
                let types = file.types();
                types.is_a(item, "org.apache.commons.fileupload.FileItem")
            })
        {
            let message = "Avoid memory intensive FileItem.get() or FileItem.getString()";
            report(file, found, UPLOAD, tree::location(file, id), message);
        }
    }
}
