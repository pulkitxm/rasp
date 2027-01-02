use std::time::Duration;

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
    pub deadline: Option<Duration>,
    pub memory_limit: Option<u64>,
    pub estimated_memory: Option<u64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            language_version: Version::LATEST,
            page_width: 80,
            indent: 0,
            trailing_commas: TrailingCommas::Automate,
            experiments: Vec::new(),
            deadline: None,
            memory_limit: None,
            estimated_memory: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Flag {
    Expired,
    Current,
    Since(Version),
}

impl Flag {
    fn enables(self, version: Version, sdk: Version) -> bool {
        match self {
            Self::Expired => false,
            Self::Current => version == sdk,
            Self::Since(release) => version >= release || version >= sdk,
        }
    }
}

macro_rules! features {
    ($($field:ident $flag:literal $release:expr, $mode:expr;)*) => {
        #[derive(Clone, Copy, Debug, Default)]
        struct Explicit {
            $($field: Option<bool>,)*
        }

        #[derive(Clone, Copy, Debug)]
        pub struct Features {
            $(pub $field: bool,)*
            sdk: Version,
            explicit: Explicit,
        }

        impl Features {
            pub fn new(sdk: Version, experiments: &[String]) -> Self {
                let mut explicit = Explicit::default();
                for experiment in experiments {
                    let (name, enabled) = experiment
                        .strip_prefix("no-")
                        .map_or((experiment.as_str(), true), |name| (name, false));
                    match name {
                        $($flag => explicit.$field = Some(enabled),)*
                        _ => {}
                    }
                }
                Self::resolve(sdk, sdk, explicit)
            }

            #[must_use]
            pub fn for_version(self, version: Version) -> Self {
                Self::resolve(version, self.sdk, self.explicit)
            }

            fn resolve(version: Version, sdk: Version, explicit: Explicit) -> Self {
                let enabled = |release: Option<Version>, mode: Flag, flag: Option<bool>| {
                    let released = release.is_some_and(|release| version >= release);
                    match (mode, flag) {
                        (Flag::Expired, _) | (_, None) => released,
                        (_, Some(false)) => false,
                        (mode, Some(true)) => released || mode.enables(version, sdk),
                    }
                };
                Self {
                    $($field: enabled($release, $mode, explicit.$field),)*
                    sdk,
                    explicit,
                }
            }
        }
    };
}

const fn since(major: u32, minor: u32) -> Option<Version> {
    Some(Version::new(major, minor))
}

features! {
    non_nullable "non-nullable" since(2, 12), Flag::Expired;
    nonfunction_type_aliases "nonfunction-type-aliases" since(2, 13), Flag::Expired;
    triple_shift "triple-shift" since(2, 14), Flag::Expired;
    generic_metadata "generic-metadata" since(2, 14), Flag::Expired;
    constructor_tearoffs "constructor-tearoffs" since(2, 15), Flag::Expired;
    named_arguments_anywhere "named-arguments-anywhere" since(2, 17), Flag::Expired;
    super_parameters "super-parameters" since(2, 17), Flag::Expired;
    enhanced_enums "enhanced-enums" since(2, 17), Flag::Expired;
    unnamed_libraries "unnamed-libraries" since(2, 19), Flag::Expired;
    class_modifiers "class-modifiers" since(3, 0), Flag::Expired;
    sealed_class "sealed-class" since(3, 0), Flag::Expired;
    patterns "patterns" since(3, 0), Flag::Expired;
    records "records" since(3, 0), Flag::Expired;
    inline_class "inline-class" since(3, 3), Flag::Expired;
    digit_separators "digit-separators" since(3, 6), Flag::Expired;
    wildcard_variables "wildcard-variables" since(3, 7), Flag::Expired;
    null_aware_elements "null-aware-elements" since(3, 8), Flag::Expired;
    dot_shorthands "dot-shorthands" since(3, 10), Flag::Expired;
    private_named_parameters "private-named-parameters" since(3, 12), Flag::Expired;
    primary_constructors "primary-constructors" since(3, 13), Flag::Since(Version::new(3, 12));
    augmentations "augmentations" None, Flag::Since(Version::new(3, 6));
    enhanced_parts "enhanced-parts" None, Flag::Since(Version::new(3, 6));
    variance "variance" None, Flag::Current;
    anonymous_methods "anonymous-methods" None, Flag::Current;
}

impl Options {
    pub(crate) fn style(&self) -> (usize, TrailingCommas) {
        (self.page_width, self.trailing_commas)
    }

    pub fn features(&self) -> Features {
        Features::new(self.language_version, &self.experiments)
    }
}
