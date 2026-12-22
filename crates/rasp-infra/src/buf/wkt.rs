/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

macro_rules! known {
    ($($path:literal => $file:literal,)+) => {
        pub(super) const FILES: &[(&str, &str)] = &[$(($path, include_str!(concat!("wkt/", $file))),)+];
    };
}

known! {
    "google/protobuf/any.proto" => "any.proto",
    "google/protobuf/api.proto" => "api.proto",
    "google/protobuf/c_sharp_features.proto" => "c_sharp_features.proto",
    "google/protobuf/compiler/plugin.proto" => "compiler_plugin.proto",
    "google/protobuf/cpp_features.proto" => "cpp_features.proto",
    "google/protobuf/cpp_file_options.proto" => "cpp_file_options.proto",
    "google/protobuf/cpp_options.proto" => "cpp_options.proto",
    "google/protobuf/descriptor.proto" => "descriptor.proto",
    "google/protobuf/duration.proto" => "duration.proto",
    "google/protobuf/empty.proto" => "empty.proto",
    "google/protobuf/field_mask.proto" => "field_mask.proto",
    "google/protobuf/go_features.proto" => "go_features.proto",
    "google/protobuf/java_features.proto" => "java_features.proto",
    "google/protobuf/json_enumvalue_options.proto" => "json_enumvalue_options.proto",
    "google/protobuf/json_options.proto" => "json_options.proto",
    "google/protobuf/source_context.proto" => "source_context.proto",
    "google/protobuf/struct.proto" => "struct.proto",
    "google/protobuf/timestamp.proto" => "timestamp.proto",
    "google/protobuf/type.proto" => "type.proto",
    "google/protobuf/wrappers.proto" => "wrappers.proto",
}
