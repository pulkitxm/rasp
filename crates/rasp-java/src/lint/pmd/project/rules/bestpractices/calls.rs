use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::{constructor_call, field_access};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::types::NameKind;
use crate::lint::pmd::{File, Violation, tree};

const CHARSET: Kind = ("RelianceOnDefaultCharset", 3);
const CLOSE: Kind = ("UseTryWithResources", 3);
const ENUM: Kind = ("EnumComparison", 3);
const PRINT: Kind = ("SystemPrintln", 2);
const TRACE: Kind = ("AvoidPrintStackTrace", 3);

const CLOSEABLE: &str = "java.lang.AutoCloseable";
const DECODING: &[&str] = &[
    "java.io.InputStreamReader#new(java.io.InputStream)",
    "java.io.OutputStreamWriter#new(java.io.OutputStream)",
    "java.io.PrintStream#new(java.io.OutputStream)",
    "java.io.PrintStream#new(java.io.OutputStream,boolean)",
    "java.io.PrintStream#new(java.lang.String)",
    "java.io.PrintStream#new(java.io.File)",
    "java.io.PrintWriter#new(java.lang.String)",
    "java.io.PrintWriter#new(java.io.File)",
    "java.io.PrintWriter#new(java.io.OutputStream)",
    "java.io.PrintWriter#new(java.io.OutputStream,boolean)",
    "java.util.Scanner#new(java.io.InputStream)",
    "java.util.Scanner#new(java.io.File)",
    "java.util.Scanner#new(java.nio.file.Path)",
    "java.util.Scanner#new(java.nio.channels.ReadableByteChannel)",
    "java.util.Formatter#new()",
    "java.util.Formatter#new(java.io.OutputStream)",
    "java.util.Formatter#new(java.io.PrintStream)",
    "java.util.Formatter#new(java.lang.String)",
    "java.util.Formatter#new(java.io.File)",
    "java.lang.String#new(byte[])",
    "java.lang.String#new(byte[],int,int)",
    "java.io.FileReader#new(java.lang.String)",
    "java.io.FileReader#new(java.io.File)",
    "java.io.FileReader#new(java.io.FileDescriptor)",
    "java.io.FileWriter#new(java.lang.String)",
    "java.io.FileWriter#new(java.lang.String,boolean)",
    "java.io.FileWriter#new(java.io.File)",
    "java.io.FileWriter#new(java.io.File,boolean)",
    "java.io.FileWriter#new(java.io.FileDescriptor)",
];
const CONVERTING: &[&str] = &[
    "java.net.URLEncoder#encode(java.lang.String)",
    "java.net.URLDecoder#decode(java.lang.String)",
    "java.lang.String#getBytes()",
    "java.io.ByteArrayOutputStream#toString()",
];

fn is_type_name(file: &File<'_>, id: Id) -> bool {
    file.types().name_kind(id) == NameKind::Type
}

pub(super) fn print_stack_trace(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        if matches!(tree::called(file, id), Some((_, "printStackTrace", _)))
            && file
                .types()
                .matches(id, "java.lang.Throwable#printStackTrace()")
        {
            let message = "Avoid printStackTrace(); use a logger call instead.";
            report(file, found, TRACE, tree::location(file, id), message);
        }
    }
}

pub(super) fn system_print(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let Some((Some(target), name, _)) = tree::called(file, id) else {
            continue;
        };
        if !name.starts_with("print") {
            continue;
        }
        let stream = field_access(file, tree::strip(file, target));
        let Some((owner, "err" | "out")) = stream else {
            continue;
        };
        let types = file.types();
        if is_type_name(file, owner) && types.is_exactly(types.type_of(owner), "java.lang.System") {
            let span = tree::location(file, owner);
            report(file, found, PRINT, span, "Usage of System.out/err");
        }
    }
}

pub(super) fn enum_comparison(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((target, "equals", args)) = tree::called(file, id) else {
            continue;
        };
        let is_enum = |side: &Id| types.is_a(tree::strip(file, *side), "java.lang.Enum");
        if types.matches(id, "_#equals(java.lang.Object)")
            && args.iter().chain(&target).any(is_enum)
        {
            let message = "Enums should be compared using ==";
            report(file, found, ENUM, tree::location(file, id), message);
        }
    }
}

pub(super) fn default_charset(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let signatures = if constructor_call(file, id).is_some() {
            DECODING
        } else if tree::called(file, id).is_some() {
            CONVERTING
        } else {
            continue;
        };
        if signatures
            .iter()
            .any(|signature| types.matches(id, signature))
        {
            let message = "Specify a character set instead of relying on the default charset";
            report(file, found, CHARSET, tree::location(file, id), message);
        }
    }
}

pub(super) fn explicit_close(options: &mut Options<'_>) -> Check {
    let names = options.words("closeMethods", "close,closeQuietly");
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            let Data::Try {
                finally: Some(finally),
                ..
            } = node.data
            else {
                continue;
            };
            let calls = tree::descendants(file, finally, false);
            if calls.iter().any(|call| closes(file, *call, &names)) {
                let message = "Consider using a try-with-resources statement instead of explicitly closing the resource";
                report(file, found, CLOSE, tree::span(file, id), message);
            }
        }
    })
}

fn closes(file: &File<'_>, call: Id, names: &[String]) -> bool {
    let Some((target, name, args)) = tree::called(file, call) else {
        return false;
    };
    let types = file.types();
    let is_closeable = |id: Id| {
        let ty = types.type_of(tree::strip(file, id));
        types.is_kind_of(ty, CLOSEABLE)
    };
    names.iter().any(|known| known == name)
        && (target.is_some_and(|target| !is_type_name(file, target) && is_closeable(target))
            || args.iter().any(|arg| is_closeable(*arg)))
}
