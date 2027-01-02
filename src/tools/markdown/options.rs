use schemars::JsonSchema;
use serde::Deserialize;

pub(super) use crate::tools::setting::NoOptions;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HeadingKind {
    #[default]
    Consistent,
    Atx,
    AtxClosed,
    Setext,
    SetextWithAtx,
    SetextWithAtxClosed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BulletKind {
    #[default]
    Consistent,
    Asterisk,
    Plus,
    Dash,
    Sublist,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum NumberKind {
    #[default]
    OneOrOrdered,
    One,
    Ordered,
    Zero,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CodeKind {
    #[default]
    Consistent,
    Fenced,
    Indented,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FenceKind {
    #[default]
    Consistent,
    Backtick,
    Tilde,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MarkerKind {
    #[default]
    Consistent,
    Asterisk,
    Underscore,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PipeKind {
    #[default]
    Consistent,
    LeadingOnly,
    TrailingOnly,
    LeadingAndTrailing,
    NoLeadingOrTrailing,
    PerTable,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ColumnKind {
    #[default]
    Any,
    Aligned,
    Compact,
    Tight,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(
    untagged,
    expecting = "expected a number of lines or a list with one number for each heading level"
)]
pub(crate) enum BlankLines {
    Same(i64),
    ByLevel(Vec<i64>),
}

impl BlankLines {
    pub(super) fn of(&self, level: usize) -> Option<usize> {
        let wanted = match self {
            Self::Same(lines) => *lines,
            Self::ByLevel(lines) => level
                .checked_sub(1)
                .and_then(|at| lines.get(at))
                .copied()
                .unwrap_or(1),
        };
        usize::try_from(wanted).ok()
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Title {
    pub(super) front_matter_title: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct HeadingStyle {
    pub(super) style: HeadingKind,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct BulletStyle {
    pub(super) style: BulletKind,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct BulletIndent {
    pub(super) indent: usize,
    pub(super) start_indented: bool,
    pub(super) start_indent: Option<usize>,
}

impl Default for BulletIndent {
    fn default() -> Self {
        Self {
            indent: 2,
            start_indented: false,
            start_indent: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct TrailingSpaces {
    pub(super) br_spaces: usize,
    pub(super) code_blocks: bool,
    pub(super) list_item_empty_lines: bool,
    pub(super) strict: bool,
}

impl Default for TrailingSpaces {
    fn default() -> Self {
        Self {
            br_spaces: 2,
            code_blocks: false,
            list_item_empty_lines: false,
            strict: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct HardTabs {
    pub(super) code_blocks: bool,
    pub(super) ignore_code_languages: Vec<String>,
    pub(super) spaces_per_tab: Option<usize>,
}

impl Default for HardTabs {
    fn default() -> Self {
        Self {
            code_blocks: true,
            ignore_code_languages: Vec::new(),
            spaces_per_tab: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct MultipleBlanks {
    pub(super) maximum: usize,
}

impl Default for MultipleBlanks {
    fn default() -> Self {
        Self { maximum: 1 }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is an option of its own"
)]
pub(crate) struct LongLines {
    pub(super) line_length: usize,
    pub(super) heading_line_length: Option<usize>,
    pub(super) code_block_line_length: Option<usize>,
    pub(super) code_blocks: bool,
    pub(super) tables: bool,
    pub(super) headings: bool,
    pub(super) strict: bool,
    pub(super) stern: bool,
}

impl Default for LongLines {
    fn default() -> Self {
        Self {
            line_length: 80,
            heading_line_length: None,
            code_block_line_length: None,
            code_blocks: true,
            tables: true,
            headings: true,
            strict: false,
            stern: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct HeadingBlanks {
    pub(super) include_front_matter: bool,
    pub(super) lines_above: BlankLines,
    pub(super) lines_below: BlankLines,
}

impl Default for HeadingBlanks {
    fn default() -> Self {
        Self {
            include_front_matter: false,
            lines_above: BlankLines::Same(1),
            lines_below: BlankLines::Same(1),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DuplicateHeading {
    pub(super) siblings_only: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct SingleTitle {
    pub(super) front_matter_title: Option<String>,
    #[serde(rename = "heading_level", alias = "level")]
    pub(super) level: usize,
}

impl Default for SingleTitle {
    fn default() -> Self {
        Self {
            front_matter_title: None,
            level: 1,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct HeadingPunctuation {
    pub(super) punctuation: String,
}

impl Default for HeadingPunctuation {
    fn default() -> Self {
        Self {
            punctuation: ".,;:!\u{3002}\u{ff0c}\u{ff1b}\u{ff1a}\u{ff01}".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ListItems {
    pub(super) list_items: bool,
}

impl Default for ListItems {
    fn default() -> Self {
        Self { list_items: true }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct NumberStyle {
    pub(super) style: NumberKind,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct MarkerSpace {
    pub(super) ul_single: usize,
    pub(super) ol_single: usize,
    pub(super) ul_multi: usize,
    pub(super) ol_multi: usize,
}

impl Default for MarkerSpace {
    fn default() -> Self {
        Self {
            ul_single: 1,
            ol_single: 1,
            ul_multi: 1,
            ol_multi: 1,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct InlineHtml {
    pub(super) allowed_elements: Vec<String>,
    pub(super) table_allowed_elements: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RuleStyle {
    pub(super) style: String,
}

impl Default for RuleStyle {
    fn default() -> Self {
        Self {
            style: "consistent".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct EmphasisHeading {
    pub(super) punctuation: String,
}

impl Default for EmphasisHeading {
    fn default() -> Self {
        Self {
            punctuation: ".,;:!?\u{3002}\u{ff0c}\u{ff1b}\u{ff1a}\u{ff01}\u{ff1f}".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct CodeLanguage {
    pub(super) allowed_languages: Vec<String>,
    pub(super) language_only: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct FirstHeading {
    pub(super) allow_preamble: bool,
    pub(super) front_matter_title: Option<String>,
    #[serde(rename = "heading_level", alias = "level")]
    pub(super) level: usize,
}

impl Default for FirstHeading {
    fn default() -> Self {
        Self {
            allow_preamble: false,
            front_matter_title: None,
            level: 1,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RequiredHeadings {
    pub(super) headings: Option<Vec<String>>,
    pub(super) match_case: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ProperNames {
    pub(super) names: Vec<String>,
    pub(super) code_blocks: bool,
    pub(super) html_elements: bool,
}

impl Default for ProperNames {
    fn default() -> Self {
        Self {
            names: Vec::new(),
            code_blocks: true,
            html_elements: true,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct CodeStyle {
    pub(super) style: CodeKind,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct FenceStyle {
    pub(super) style: FenceKind,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct EmphasisStyle {
    pub(super) style: MarkerKind,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct LinkFragments {
    pub(super) ignore_case: bool,
    pub(super) ignored_pattern: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DefinedReferences {
    pub(super) ignored_labels: Vec<String>,
    pub(super) shortcut_syntax: bool,
}

impl Default for DefinedReferences {
    fn default() -> Self {
        Self {
            ignored_labels: vec!["x".to_owned()],
            shortcut_syntax: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct NeededDefinitions {
    pub(super) ignored_definitions: Vec<String>,
}

impl Default for NeededDefinitions {
    fn default() -> Self {
        Self {
            ignored_definitions: vec!["//".to_owned()],
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is an option of its own"
)]
pub(crate) struct LinkStyle {
    pub(super) autolink: bool,
    pub(super) inline: bool,
    pub(super) full: bool,
    pub(super) collapsed: bool,
    pub(super) shortcut: bool,
    pub(super) url_inline: bool,
}

impl Default for LinkStyle {
    fn default() -> Self {
        Self {
            autolink: true,
            inline: true,
            full: true,
            collapsed: true,
            shortcut: true,
            url_inline: true,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct PipeStyle {
    pub(super) style: PipeKind,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct DescriptiveText {
    pub(super) prohibited_texts: Vec<String>,
}

impl Default for DescriptiveText {
    fn default() -> Self {
        Self {
            prohibited_texts: ["click here", "here", "link", "more"]
                .map(str::to_owned)
                .to_vec(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ColumnStyle {
    pub(super) style: ColumnKind,
    pub(super) aligned_delimiter: bool,
}
