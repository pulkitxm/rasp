mod bestpractices;
mod codestyle;
mod design;
mod documentation;
mod errorprone;
mod multithreading;
mod performance;
mod security;

use super::Build;

const BUILDS: &[&[(&str, Build)]] = &[
    bestpractices::BUILDS,
    codestyle::BUILDS,
    design::BUILDS,
    documentation::BUILDS,
    errorprone::BUILDS,
    multithreading::BUILDS,
    performance::BUILDS,
    security::BUILDS,
];

pub(super) fn builder(name: &str) -> Option<Build> {
    let builds = BUILDS.iter().copied().flatten();
    builds
        .copied()
        .find(|(known, _)| *known == name)
        .map(|(_, build)| build)
}
