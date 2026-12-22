use super::ast::{Dockerfile, Image, Kind};

#[derive(Debug, Clone, Copy)]
pub(super) struct Stage<'f> {
    pub(super) line: usize,
    pub(super) first: usize,
    pub(super) end: usize,
    pub(super) image: &'f Image,
    pub(super) parent: Option<usize>,
    pub(super) used: bool,
}

impl Stage<'_> {
    pub(super) fn name(&self) -> &str {
        self.image.alias.as_deref().unwrap_or(&self.image.name)
    }
}

pub(super) fn stages(file: &Dockerfile) -> Vec<Stage<'_>> {
    let mut stages: Vec<Stage<'_>> = Vec::new();
    for (index, instruction) in file.instructions.iter().enumerate() {
        let Kind::From(image) = &instruction.kind else {
            continue;
        };
        if let Some(previous) = stages.last_mut() {
            previous.end = index;
        }
        let parent = stages
            .iter()
            .rposition(|stage| stage.image.alias.as_deref() == Some(image.name.as_str()));
        for stage in stages.iter_mut().filter(|stage| stage.name() == image.name) {
            stage.used = true;
        }
        stages.push(Stage {
            line: instruction.line,
            first: index,
            end: file.instructions.len(),
            image,
            parent,
            used: false,
        });
    }
    if let Some(last) = stages.last_mut() {
        last.used = true;
    }
    stages
}
