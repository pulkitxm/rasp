#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceTrust {
    Trusted,
    Untrusted,
}

pub fn run(_: Option<bool>, _: WorkspaceTrust) -> anyhow::Result<()> {
    anyhow::bail!("rasp does not include ruff's language server")
}
