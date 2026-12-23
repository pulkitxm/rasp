mod allocations;
mod appends;
mod builders;
mod calendars;
mod capacity;
mod concatenations;
mod copies;
mod fields;
mod literals;
mod streams;
mod strings;
pub(super) mod support;
mod switches;

use super::super::Build;

pub(super) const BUILDS: &[(&str, Build)] = &[
    ("AddEmptyString", |_| Box::new(strings::empty)),
    ("AppendCharacterWithChar", |_| {
        Box::new(builders::single_characters)
    }),
    ("AvoidArrayLoops", |_| Box::new(copies::between_arrays)),
    ("AvoidCalendarDateCreation", |_| {
        Box::new(calendars::current_time)
    }),
    ("AvoidFileStream", |_| Box::new(streams::of_files)),
    ("AvoidInstantiatingObjectsInLoops", |_| {
        Box::new(allocations::in_loops)
    }),
    ("ConsecutiveAppendsShouldReuse", |_| {
        Box::new(appends::separate)
    }),
    ("ConsecutiveLiteralAppends", literals::consecutive),
    ("InefficientEmptyStringCheck", |_| {
        Box::new(strings::blank_checks)
    }),
    ("InefficientStringBuffering", |_| {
        Box::new(builders::concatenated)
    }),
    ("InsufficientStringBufferDeclaration", |_| {
        Box::new(capacity::insufficient)
    }),
    ("RedundantFieldInitializer", |_| {
        Box::new(fields::redundant_initializers)
    }),
    ("StringInstantiation", |_| Box::new(strings::created)),
    ("StringToString", |_| Box::new(strings::converted)),
    ("TooFewBranchesForSwitch", switches::too_few_branches),
    ("UseArraysAsList", |_| Box::new(copies::into_lists)),
    ("UseIOStreamsWithApacheCommonsFileItem", |_| {
        Box::new(streams::of_uploads)
    }),
    ("UseIndexOfChar", |_| Box::new(strings::searches)),
    ("UseStringBufferForStringAppends", |_| {
        Box::new(concatenations::repeated)
    }),
    ("UseStringBufferLength", |_| Box::new(builders::lengths)),
    ("UselessStringValueOf", |_| Box::new(strings::formatted)),
];
