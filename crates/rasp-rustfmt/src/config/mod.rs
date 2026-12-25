/*! Ported from `src/tools/rustfmt/src/config/mod.rs` and `src/tools/rustfmt/src/config/config_type.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

pub(crate) mod options;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use semver::{Op, Version as Semver, VersionReq};
use serde::Deserialize;

use crate::Channel;
pub(crate) use crate::config::options::{
    BraceStyle, Color, ControlBraceStyle, Density, DocCodeHeuristics, Edition, EmitMode,
    FloatLiteralTrailingZero, GroupImportsTactic, Heuristics, HexLiteralCase, ImportGranularity,
    IndentStyle, ListTactic, MatchArmLeadingPipe, NewlineStyle, SeparatorPlace, SeparatorTactic,
    StyleEdition, TypeDensity, Verbosity, Version, WidthHeuristics,
};

const VERSION: Semver = Semver::new(1, 11, 0);

macro_rules! create_config {
    (
        $($name:ident: $type:ty = $default:expr, $channel:ident;)+
        = $($checked:ident: $checked_type:ty),+ $(,)?
    ) => {
        #[derive(Clone, Debug)]
        pub struct Config {
            $($name: $type,)+
            explicit: BTreeSet<&'static str>,
            nightly_only: BTreeSet<&'static str>,
            deprecated: BTreeMap<&'static str, &'static str>,
            unknown: BTreeSet<String>,
            too_wide: BTreeSet<&'static str>,
            channel: Channel,
            in_macro_body: bool,
        }

        impl Default for Config {
            fn default() -> Self {
                Self {
                    $($name: $default,)+
                    explicit: BTreeSet::new(),
                    nightly_only: BTreeSet::new(),
                    deprecated: BTreeMap::new(),
                    unknown: BTreeSet::new(),
                    too_wide: BTreeSet::new(),
                    channel: Channel::Stable,
                    in_macro_body: false,
                }
            }
        }

        impl Config {
            $(pub(crate) fn $name(&self) -> $type {
                self.$name.clone()
            })+

            fn fill(&mut self, table: &toml::Table, channel: Channel) -> Result<(), String> {
                $(if let Some(value) = parse::<$type>(table, stringify!($name))? {
                    if channel >= Channel::$channel {
                        self.$name = value;
                        self.explicit.insert(stringify!($name));
                    } else {
                        self.nightly_only.insert(stringify!($name));
                    }
                })+
                $(parse::<$checked_type>(table, stringify!($checked))?;)+
                let known = [$(stringify!($name),)+ $(stringify!($checked),)+];
                self.unknown = table
                    .keys()
                    .filter(|name| !known.contains(&name.as_str()))
                    .cloned()
                    .collect();
                Ok(())
            }
        }
    };
}

create_config! {
    max_width: usize = 100, Stable;
    hard_tabs: bool = false, Stable;
    tab_spaces: usize = 4, Stable;
    newline_style: NewlineStyle = NewlineStyle::Auto, Stable;
    indent_style: IndentStyle = IndentStyle::Block, Nightly;
    use_small_heuristics: Heuristics = Heuristics::Default, Stable;
    fn_call_width: usize = 60, Stable;
    attr_fn_like_width: usize = 70, Stable;
    struct_lit_width: usize = 18, Stable;
    struct_variant_width: usize = 35, Stable;
    array_width: usize = 60, Stable;
    chain_width: usize = 60, Stable;
    single_line_if_else_max_width: usize = 50, Stable;
    single_line_let_else_max_width: usize = 50, Stable;
    wrap_comments: bool = false, Nightly;
    format_code_in_doc_comments: bool = false, Nightly;
    doc_comment_code_block_width: usize = 100, Nightly;
    doc_comment_code_block_small_heuristics: DocCodeHeuristics = DocCodeHeuristics::Inherit,
        Nightly;
    comment_width: usize = 80, Nightly;
    normalize_comments: bool = false, Nightly;
    normalize_doc_attributes: bool = false, Nightly;
    format_strings: bool = false, Nightly;
    format_macro_matchers: bool = false, Nightly;
    format_macro_bodies: bool = true, Nightly;
    skip_macro_invocations: Vec<String> = Vec::new(), Nightly;
    hex_literal_case: HexLiteralCase = HexLiteralCase::Preserve, Stable;
    float_literal_trailing_zero: FloatLiteralTrailingZero = FloatLiteralTrailingZero::Preserve,
        Nightly;
    empty_item_single_line: bool = true, Nightly;
    struct_lit_single_line: bool = true, Nightly;
    fn_single_line: bool = false, Nightly;
    where_single_line: bool = false, Nightly;
    imports_indent: IndentStyle = IndentStyle::Block, Nightly;
    imports_layout: ListTactic = ListTactic::Mixed, Nightly;
    imports_granularity: ImportGranularity = ImportGranularity::Preserve, Nightly;
    group_imports: GroupImportsTactic = GroupImportsTactic::Preserve, Nightly;
    merge_imports: bool = false, Nightly;
    reorder_imports: bool = true, Stable;
    reorder_modules: bool = true, Stable;
    reorder_impl_items: bool = false, Nightly;
    type_punctuation_density: TypeDensity = TypeDensity::Wide, Nightly;
    space_before_colon: bool = false, Nightly;
    space_after_colon: bool = true, Nightly;
    spaces_around_ranges: bool = false, Nightly;
    binop_separator: SeparatorPlace = SeparatorPlace::Front, Nightly;
    remove_nested_parens: bool = true, Stable;
    combine_control_expr: bool = true, Nightly;
    short_array_element_width_threshold: usize = 10, Stable;
    overflow_delimited_expr: bool = false, Nightly;
    struct_field_align_threshold: usize = 0, Nightly;
    enum_discrim_align_threshold: usize = 0, Nightly;
    match_arm_blocks: bool = true, Nightly;
    match_arm_leading_pipes: MatchArmLeadingPipe = MatchArmLeadingPipe::Never, Stable;
    match_arm_indent: bool = true, Nightly;
    force_multiline_blocks: bool = false, Nightly;
    fn_args_layout: Density = Density::Tall, Stable;
    fn_params_layout: Density = Density::Tall, Stable;
    brace_style: BraceStyle = BraceStyle::SameLineWhere, Nightly;
    control_brace_style: ControlBraceStyle = ControlBraceStyle::AlwaysSameLine, Nightly;
    trailing_semicolon: bool = true, Nightly;
    trailing_comma: SeparatorTactic = SeparatorTactic::Vertical, Nightly;
    match_block_trailing_comma: bool = false, Stable;
    blank_lines_upper_bound: usize = 1, Nightly;
    blank_lines_lower_bound: usize = 0, Nightly;
    edition: Edition = Edition::Edition2015, Stable;
    style_edition: StyleEdition = StyleEdition::Edition2015, Stable;
    inline_attribute_width: usize = 0, Nightly;
    merge_derives: bool = true, Stable;
    use_try_shorthand: bool = false, Stable;
    use_field_init_shorthand: bool = false, Stable;
    force_explicit_abi: bool = true, Stable;
    condense_wildcard_suffixes: bool = false, Nightly;
    disable_all_formatting: bool = false, Stable;
    error_on_line_overflow: bool = false, Nightly;
    error_on_unformatted: bool = false, Nightly;
    format_generated_files: bool = true, Nightly;
    generated_marker_line_search_limit: usize = 5, Nightly;
    required_version: String = String::new(), Nightly;
    ignore: Vec<PathBuf> = Vec::new(), Stable;
    = width_heuristics: WidthHeuristics,
    version: Version,
    color: Color,
    unstable_features: bool,
    skip_children: bool,
    hide_parse_errors: bool,
    show_parse_errors: bool,
    verbose: Verbosity,
    emit_mode: EmitMode,
    make_backup: bool,
    print_misformatted_file_names: bool,
}

fn parse<T: for<'de> Deserialize<'de>>(
    table: &toml::Table,
    name: &str,
) -> Result<Option<T>, String> {
    table
        .get(name)
        .map(|value| T::deserialize(value.clone()))
        .transpose()
        .map_err(|error| format!("option `{name}`: {}", error.to_string().trim_end()))
}

impl Config {
    #[expect(clippy::missing_errors_doc, reason = "this code has no comments")]
    pub fn from_toml(text: &str, edition: Option<&str>, channel: Channel) -> Result<Self, String> {
        let mut table: toml::Table =
            toml::from_str(text).map_err(|error| error.to_string().trim_end().to_owned())?;
        if table.contains_key("file_lines") {
            return Err("option `file_lines` is only for the command line".to_owned());
        }
        if let Some(edition) = edition {
            parse::<Edition>(&table, "edition")?;
            table.insert("edition".to_owned(), edition.into());
        }
        let style = match (
            parse::<StyleEdition>(&table, "style_edition")?,
            parse::<Version>(&table, "version")?,
            parse::<Edition>(&table, "edition")?,
        ) {
            (Some(style), _, _) => style,
            (None, Some(Version::Two), _) => StyleEdition::Edition2024,
            (None, Some(Version::One), _) | (None, None, None) => StyleEdition::Edition2015,
            (None, None, Some(edition)) => edition.into(),
        };
        let default_style = if style >= StyleEdition::Edition2024 {
            StyleEdition::Edition2024
        } else {
            StyleEdition::Edition2015
        };
        let mut config = Self {
            style_edition: default_style,
            channel,
            ..Self::default()
        };
        config.fill(&table, channel)?;
        if config.style_edition == StyleEdition::Edition2027 && channel == Channel::Stable {
            config.style_edition = default_style;
            _ = config.nightly_only.insert("style_edition = \"2027\"");
        }
        config.note_deprecated(&table)?;
        if config.explicit.contains("required_version") {
            check_version(&config.required_version())?;
        }
        config.set_widths();
        if config.explicit.contains("merge_imports")
            && !config.explicit.contains("imports_granularity")
        {
            config.imports_granularity = if config.merge_imports() {
                ImportGranularity::Crate
            } else {
                ImportGranularity::Preserve
            };
        }
        if config.explicit.contains("fn_args_layout")
            && !config.explicit.contains("fn_params_layout")
        {
            config.fn_params_layout = config.fn_args_layout();
        }
        Ok(config)
    }

    #[must_use]
    pub fn nightly_only(&self) -> Vec<&'static str> {
        self.nightly_only.iter().copied().collect()
    }

    pub fn unknown(&self) -> impl Iterator<Item = &str> {
        self.unknown.iter().map(String::as_str)
    }

    pub fn deprecated(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.deprecated
            .iter()
            .map(|(name, instead)| (*name, *instead))
    }

    pub fn too_wide(&self) -> impl Iterator<Item = &'static str> {
        self.too_wide.iter().copied()
    }

    #[must_use]
    pub fn formats_nothing(&self) -> bool {
        self.disable_all_formatting()
    }

    fn note_deprecated(&mut self, table: &toml::Table) -> Result<(), String> {
        let version = match parse::<Version>(table, "version")? {
            Some(Version::Two) => "style_edition = \"2024\"",
            _ => "style_edition = \"2015\"",
        };
        for (name, replacement, channel) in [
            ("fn_args_layout", "fn_params_layout", Channel::Stable),
            ("hide_parse_errors", "show_parse_errors", Channel::Nightly),
            (
                "merge_imports",
                "imports_granularity = \"Crate\"",
                Channel::Nightly,
            ),
            ("version", version, Channel::Nightly),
        ] {
            if self.channel >= channel && table.contains_key(name) {
                self.deprecated.insert(name, replacement);
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn ignored(&self) -> Vec<PathBuf> {
        self.ignore()
    }

    #[must_use]
    pub fn keeps_line_endings(&self) -> bool {
        self.newline_style() == NewlineStyle::Auto
    }

    pub(crate) fn channel(&self) -> Channel {
        self.channel
    }

    pub(crate) fn set_max_width(&mut self, max_width: usize) {
        self.max_width = max_width;
        self.set_widths();
    }

    pub(crate) fn set_small_heuristics(&mut self, heuristics: Heuristics) {
        self.use_small_heuristics = heuristics;
        self.set_widths();
    }

    pub(crate) fn set_newline_style(&mut self, newline_style: NewlineStyle) {
        self.newline_style = newline_style;
    }

    pub(crate) fn enter_macro_body(&mut self) {
        self.error_on_unformatted = true;
        self.in_macro_body = true;
    }

    pub(crate) fn in_macro_body(&self) -> bool {
        self.in_macro_body
    }

    pub(crate) fn set_wrap_comments(&mut self, wrap_comments: bool) {
        self.wrap_comments = wrap_comments;
    }

    pub(crate) fn rewrites_comments(&self) -> bool {
        self.wrap_comments || self.normalize_comments || self.format_code_in_doc_comments
    }

    pub(crate) fn without_comment_options(&self) -> Self {
        Self {
            wrap_comments: false,
            normalize_comments: false,
            format_code_in_doc_comments: false,
            ..self.clone()
        }
    }

    fn set_widths(&mut self) {
        let max_width = self.max_width;
        let heuristics = match self.use_small_heuristics() {
            Heuristics::Default => WidthHeuristics::scaled(max_width),
            Heuristics::Max => WidthHeuristics::set(max_width),
            Heuristics::Off => WidthHeuristics::null(),
        };
        macro_rules! set {
            ($($name:ident),+) => {
                $(self.$name = if self.explicit.contains(stringify!($name)) {
                    if self.$name > max_width {
                        self.too_wide.insert(stringify!($name));
                    }
                    self.$name.min(max_width)
                } else {
                    heuristics.$name
                };)+
            };
        }
        set!(
            fn_call_width,
            attr_fn_like_width,
            struct_lit_width,
            struct_variant_width,
            array_width,
            chain_width,
            single_line_if_else_max_width,
            single_line_let_else_max_width
        );
    }
}

fn check_version(required: &str) -> Result<(), String> {
    let mut requirement = VersionReq::parse(required)
        .map_err(|error| format!("option `required_version`: {error}"))?;
    for (label, comparator) in required.split(',').zip(&mut requirement.comparators) {
        if !label.starts_with('^') && comparator.op == Op::Caret {
            comparator.op = Op::Exact;
        }
    }
    if requirement.matches(&VERSION) {
        return Ok(());
    }
    Err(format!(
        "option `required_version` asks for rustfmt {required}, and this is rustfmt {VERSION}"
    ))
}
