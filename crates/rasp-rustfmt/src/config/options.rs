/*! Ported from `src/tools/rustfmt/src/config/options.rs` and `src/tools/rustfmt/src/config/lists.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use std::fmt;

use serde::{Deserialize, Deserializer, de};

struct Text;

impl de::Visitor<'_> for Text {
    type Value = String;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("string")
    }

    fn visit_str<E>(self, value: &str) -> Result<String, E> {
        Ok(value.to_owned())
    }
}

macro_rules! choices {
    ($($name:ident {
        $($variant:ident = $text:literal),+ $(,)?
        $(; $other:ident($payload:ty))?
    })+) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub(crate) enum $name {
            $($variant,)+
            $($other($payload),)?
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = deserializer.deserialize_string(Text)?;
                $(if $text.eq_ignore_ascii_case(&text) {
                    return Ok(Self::$variant);
                })+
                Err(de::Error::unknown_variant(&text, &[$($text),+]))
            }
        }
    )+};
}

choices! {
    NewlineStyle { Auto = "Auto", Windows = "Windows", Unix = "Unix", Native = "Native" }
    BraceStyle {
        AlwaysNextLine = "AlwaysNextLine",
        PreferSameLine = "PreferSameLine",
        SameLineWhere = "SameLineWhere",
    }
    ControlBraceStyle {
        AlwaysSameLine = "AlwaysSameLine",
        ClosingNextLine = "ClosingNextLine",
        AlwaysNextLine = "AlwaysNextLine",
    }
    IndentStyle { Visual = "Visual", Block = "Block" }
    Density { Compressed = "Compressed", Tall = "Tall", Vertical = "Vertical" }
    TypeDensity { Compressed = "Compressed", Wide = "Wide" }
    Heuristics { Off = "Off", Max = "Max", Default = "Default" }
    DocCodeHeuristics { Inherit = "Inherit", Off = "Off", Max = "Max", Default = "Default" }
    GroupImportsTactic {
        Preserve = "Preserve",
        StdExternalCrate = "StdExternalCrate",
        One = "One",
    }
    ImportGranularity {
        Preserve = "Preserve",
        Crate = "Crate",
        Module = "Module",
        Item = "Item",
        One = "One",
    }
    HexLiteralCase { Preserve = "Preserve", Upper = "Upper", Lower = "Lower" }
    FloatLiteralTrailingZero {
        Preserve = "Preserve",
        Always = "Always",
        IfNoPostfix = "IfNoPostfix",
        Never = "Never",
    }
    Version { One = "One", Two = "Two" }
    MatchArmLeadingPipe { Always = "Always", Never = "Never", Preserve = "Preserve" }
    ListTactic {
        Vertical = "Vertical",
        Horizontal = "Horizontal",
        HorizontalVertical = "HorizontalVertical",
        Mixed = "Mixed";
        LimitedHorizontalVertical(usize)
    }
    SeparatorTactic { Always = "Always", Never = "Never", Vertical = "Vertical" }
    SeparatorPlace { Front = "Front", Back = "Back" }
    Edition {
        Edition2015 = "2015",
        Edition2018 = "2018",
        Edition2021 = "2021",
        Edition2024 = "2024",
    }
    StyleEdition {
        Edition2015 = "2015",
        Edition2018 = "2018",
        Edition2021 = "2021",
        Edition2024 = "2024",
        Edition2027 = "2027",
    }
    EmitMode {
        Files = "Files",
        Stdout = "Stdout",
        Coverage = "Coverage",
        Checkstyle = "Checkstyle",
        Json = "Json",
        ModifiedLines = "ModifiedLines",
        Diff = "Diff",
    }
    Color { Always = "Always", Never = "Never", Auto = "Auto" }
    Verbosity { Verbose = "Verbose", Normal = "Normal", Quiet = "Quiet" }
}

impl DocCodeHeuristics {
    pub(crate) fn to_heuristics(self) -> Option<Heuristics> {
        match self {
            Self::Inherit => None,
            Self::Off => Some(Heuristics::Off),
            Self::Max => Some(Heuristics::Max),
            Self::Default => Some(Heuristics::Default),
        }
    }
}

impl Density {
    pub(crate) fn to_list_tactic(self, style_edition: StyleEdition, len: usize) -> ListTactic {
        match self {
            Self::Compressed => ListTactic::Mixed,
            Self::Tall => ListTactic::HorizontalVertical,
            Self::Vertical if len == 1 => {
                if style_edition <= StyleEdition::Edition2024 {
                    ListTactic::Horizontal
                } else {
                    ListTactic::HorizontalVertical
                }
            }
            Self::Vertical => ListTactic::Vertical,
        }
    }
}

impl SeparatorTactic {}

impl SeparatorPlace {
    pub(crate) fn is_front(self) -> bool {
        self == Self::Front
    }

    pub(crate) fn is_back(self) -> bool {
        self == Self::Back
    }

    pub(crate) fn from_tactic(default: Self, tactic: DefinitiveListTactic, sep: &str) -> Self {
        if tactic != DefinitiveListTactic::Vertical && sep == "," {
            Self::Back
        } else {
            default
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefinitiveListTactic {
    Vertical,
    Horizontal,
    Mixed,
    SpecialMacro(usize),
}

impl DefinitiveListTactic {
    pub(crate) fn ends_with_newline(self, indent_style: IndentStyle) -> bool {
        match indent_style {
            IndentStyle::Block => self != Self::Horizontal,
            IndentStyle::Visual => false,
        }
    }
}

impl From<Edition> for StyleEdition {
    fn from(edition: Edition) -> Self {
        match edition {
            Edition::Edition2015 => Self::Edition2015,
            Edition::Edition2018 => Self::Edition2018,
            Edition::Edition2021 => Self::Edition2021,
            Edition::Edition2024 => Self::Edition2024,
        }
    }
}

#[derive(Deserialize)]
#[expect(
    clippy::struct_field_names,
    reason = "the fields are named after the options"
)]
pub(crate) struct WidthHeuristics {
    pub(crate) fn_call_width: usize,
    pub(crate) attr_fn_like_width: usize,
    pub(crate) struct_lit_width: usize,
    pub(crate) struct_variant_width: usize,
    pub(crate) array_width: usize,
    pub(crate) chain_width: usize,
    pub(crate) single_line_if_else_max_width: usize,
    pub(crate) single_line_let_else_max_width: usize,
}

impl WidthHeuristics {
    pub(crate) fn null() -> Self {
        Self {
            fn_call_width: usize::MAX,
            attr_fn_like_width: usize::MAX,
            struct_lit_width: 0,
            struct_variant_width: 0,
            array_width: usize::MAX,
            chain_width: usize::MAX,
            single_line_if_else_max_width: 0,
            single_line_let_else_max_width: 0,
        }
    }

    pub(crate) fn set(max_width: usize) -> Self {
        Self {
            fn_call_width: max_width,
            attr_fn_like_width: max_width,
            struct_lit_width: max_width,
            struct_variant_width: max_width,
            array_width: max_width,
            chain_width: max_width,
            single_line_if_else_max_width: max_width,
            single_line_let_else_max_width: max_width,
        }
    }

    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rustfmt rounds these numbers as `f32`, and `as` limits them to the range of `usize`"
    )]
    pub(crate) fn scaled(max_width: usize) -> Self {
        const DEFAULT_MAX_WIDTH: usize = 100;
        let ratio = if max_width > DEFAULT_MAX_WIDTH {
            let ratio = max_width as f32 / DEFAULT_MAX_WIDTH as f32;
            (ratio * 10.0).round() / 10.0
        } else {
            1.0
        };
        Self {
            fn_call_width: (60.0 * ratio).round() as usize,
            attr_fn_like_width: (70.0 * ratio).round() as usize,
            struct_lit_width: (18.0 * ratio).round() as usize,
            struct_variant_width: (35.0 * ratio).round() as usize,
            array_width: (60.0 * ratio).round() as usize,
            chain_width: (60.0 * ratio).round() as usize,
            single_line_if_else_max_width: (50.0 * ratio).round() as usize,
            single_line_let_else_max_width: (50.0 * ratio).round() as usize,
        }
    }
}
