#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
}

impl Version {
    pub const LATEST: Self = Self::new(3, 14);
    pub const LATEST_SHORT_STYLE: Self = Self::new(3, 6);

    pub const fn new(major: u32, minor: u32) -> Self {
        Self { major, minor }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrailingCommas {
    #[default]
    Automate,
    Preserve,
}

#[derive(Clone, Debug)]
pub struct Options {
    pub language_version: Version,
    pub page_width: usize,
    pub indent: usize,
    pub trailing_commas: TrailingCommas,
    pub experiments: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            language_version: Version::LATEST,
            page_width: 80,
            indent: 0,
            trailing_commas: TrailingCommas::Automate,
            experiments: Vec::new(),
        }
    }
}

macro_rules! features {
    ($($field:ident $flag:literal $major:literal $minor:literal)*) => {
        #[derive(Clone, Copy, Debug)]
        pub struct Features {
            $(pub $field: bool,)*
        }

        impl Features {
            pub fn new(version: Version, experiments: &[String]) -> Self {
                Self {
                    $($field: version >= Version::new($major, $minor)
                        || experiments.iter().any(|flag| flag == $flag),)*
                }
            }
        }
    };
}

features! {
    non_nullable "non-nullable" 2 12
    triple_shift "triple-shift" 2 14
    generic_metadata "generic-metadata" 2 14
    constructor_tearoffs "constructor-tearoffs" 2 15
    named_arguments_anywhere "named-arguments-anywhere" 2 17
    super_parameters "super-parameters" 2 17
    enhanced_enums "enhanced-enums" 2 17
    unnamed_libraries "unnamed-libraries" 2 19
    class_modifiers "class-modifiers" 3 0
    sealed_class "sealed-class" 3 0
    patterns "patterns" 3 0
    records "records" 3 0
    inline_class "inline-class" 3 3
    digit_separators "digit-separators" 3 6
    wildcard_variables "wildcard-variables" 3 7
    null_aware_elements "null-aware-elements" 3 8
    dot_shorthands "dot-shorthands" 3 10
    primary_constructors "primary-constructors" 3 13
    private_named_parameters "private-named-parameters" 3 12
    augmentations "augmentations" 1000 0
    enhanced_parts "enhanced-parts" 1000 0
    variance "variance" 1000 0
    anonymous_methods "anonymous-methods" 1000 0
}

impl Options {
    pub fn features(&self) -> Features {
        Features::new(self.language_version, &self.experiments)
    }
}
