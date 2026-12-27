use std::error::Error;
use std::fmt::Write as _;

use rasp_infra::buf::{Memory, Report, breaking};

fn sections(text: &str) -> Vec<(&str, String)> {
    let mut output: Vec<(&str, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        let name = line
            .trim_end()
            .strip_prefix("-- ")
            .and_then(|line| line.strip_suffix(" --"));
        if let Some(name) = name {
            output.push((name, String::new()));
        } else if let Some((_, content)) = output.last_mut() {
            content.push_str(line);
        }
    }
    output
}

fn show(report: &Report) -> String {
    let mut output = String::new();
    for finding in &report.findings {
        let range = &finding.range;
        _ = writeln!(
            output,
            "{}:{}:{}-{}:{}: {}: {}",
            finding.path,
            range.start_line,
            range.start_column,
            range.end_line,
            range.end_column,
            finding.rule,
            finding.message
        );
    }
    output
}

type Outcome = Result<(), Box<dyn Error>>;

fn compare(name: &str, text: &str) -> Outcome {
    let mut files = sections(text);
    let (last, expected) = files.pop().ok_or("no sections")?;
    assert_eq!(last, "want");
    let side = |own: &str| -> Memory {
        let files = files.iter().filter_map(|(path, content)| {
            let (side, path) = path.split_once('/')?;
            (side == own || side == "both").then(|| (path.to_owned(), content.clone()))
        });
        files.collect()
    };
    let (new, old) = (side("new"), side("old"));
    let report = breaking(&new, ".", &old, ".")?;
    assert_eq!(show(&report), expected, "{name}");
    let same = breaking(&new, ".", &new, ".")?;
    assert_eq!(show(&same), "", "{name}");
    Ok(())
}

macro_rules! official {
    ($($name:ident)+) => {
        $(#[test]
        fn $name() -> Outcome {
            compare(
                stringify!($name),
                include_str!(concat!("buf_breaking/", stringify!($name), ".txt")),
            )
        })+
    };
}

official! {
    enum_no_delete
    enum_same_json_format
    enum_same_type
    enum_value_no_delete
    enum_value_no_delete_unless_name_reserved
    enum_value_no_delete_unless_number_reserved
    enum_value_same_json_name
    enum_value_same_name
    extension_message_no_delete
    extension_no_delete
    field_no_delete
    field_no_delete_unless_name_reserved
    field_no_delete_unless_number_reserved
    field_same_cardinality
    field_same_cpp_string_type
    field_same_ctype
    field_same_default
    field_same_java_utf8_validation
    field_same_json_name
    field_same_jstype
    field_same_label
    field_same_name
    field_same_oneof
    field_same_type
    field_same_utf8_validation
    field_wire_compatible_cardinality
    field_wire_compatible_type
    field_wire_json_compatible_cardinality
    field_wire_json_compatible_type
    file_no_delete
    file_no_delete_ignores
    file_no_delete_unstable
    file_same_cc_enable_arenas_edition_2026
    file_same_package
    file_same_syntax
    file_same_values
    ignore_unstable_packages_delete_file
    ignore_unstable_packages_false
    ignore_unstable_packages_true
    int_enum
    message_enum
    message_int
    message_message
    message_no_delete
    message_same_json_format
    message_same_required_fields
    message_same_values
    oneof_no_delete
    package_extension_no_delete
    package_no_delete
    package_service_no_delete
    reserved_enum_no_delete
    reserved_message_no_delete
    rpc_no_delete
    rpc_same_values
    service_no_delete
}

official! {
    default_formats
    deprecated_rules
    editions
    group
    import_changed
    map_field
    module_added
    module_moved_file
    module_rules
    module_swapped
    moved_between_packages
    old_side_has_own_modules
    old_side_has_own_rules
    package_split
    proto2_to_proto3
    syntax_to_edition
    type_with_scope
    v1_workspace
    v1beta1
}

#[test]
fn a_module_less_cannot_be_compared() {
    let modules = |names: &[&str]| -> Memory {
        let list: String = names.iter().fold(String::new(), |mut list, name| {
            _ = writeln!(list, "  - path: {name}");
            list
        });
        let config = (
            "buf.yaml".to_owned(),
            format!("version: v2\nmodules:\n{list}"),
        );
        let files = names.iter().map(|name| {
            let text = format!("syntax = \"proto3\";\npackage {name};\n");
            (format!("{name}/{name}.proto"), text)
        });
        files.chain([config]).collect()
    };
    assert_eq!(
        breaking(&modules(&["x"]), ".", &modules(&["x", "y"]), ".").err(),
        Some("input contained 1 images, whereas against contained 2 images".to_owned())
    );
}

#[test]
fn an_error_names_the_side_that_has_it() {
    let side =
        |config: &str, text: &str| Memory::from_iter([("buf.yaml", config), ("a.proto", text)]);
    let (config, text) = ("version: v2\n", "syntax = \"proto3\";\n");
    let good = side(config, text);
    let error = |new: &Memory, old: &Memory| breaking(new, ".", old, ".").err();
    assert_eq!(
        error(&good, &side("version: v9\n", text)),
        Some(
            "the old files cannot be read: decode buf.yaml: unknown file version: \"v9\""
                .to_owned()
        )
    );
    assert_eq!(
        error(
            &good,
            &side(config, "syntax = \"proto3\";\nmessage A { B b = 1; }\n")
        ),
        Some("the old files do not compile: a.proto:2: cannot find `B` in this scope".to_owned())
    );
    assert_eq!(
        error(&side("version: v9\n", text), &good),
        Some("decode buf.yaml: unknown file version: \"v9\"".to_owned())
    );
}
