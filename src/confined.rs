#[cfg(target_os = "linux")]
#[derive(Debug)]
pub(crate) struct Confined {
    pub(crate) folder: std::path::PathBuf,
    pub(crate) program: std::path::PathBuf,
}

#[cfg(target_os = "linux")]
impl Confined {
    pub(crate) fn run<T: Send>(
        &self,
        start: impl FnOnce() -> std::io::Result<T> + Send,
    ) -> std::io::Result<T> {
        let enter = || {
            self.enter()?;
            start()
        };
        std::thread::scope(|scope| {
            let thread = std::thread::Builder::new().spawn_scoped(scope, enter);
            let thread = thread.map_err(|error| {
                std::io::Error::other(format!(
                    "cannot start a thread that starts a confined tool: {error}"
                ))
            })?;
            thread.join().map_err(|_| {
                std::io::Error::other("the thread that starts a confined tool broke")
            })?
        })
    }

    fn enter(&self) -> std::io::Result<()> {
        use landlock::{
            ABI, Access as _, AccessFs, CompatLevel, Compatible as _, PathBeneath, PathFd, Ruleset,
            RulesetAttr as _, RulesetCreatedAttr as _,
        };
        let folder = PathFd::new(&self.folder).map_err(std::io::Error::other)?;
        let program = PathFd::new(&self.program).map_err(std::io::Error::other)?;
        let read = AccessFs::ReadFile | AccessFs::ReadDir;
        let execute = AccessFs::ReadFile | AccessFs::Execute;
        Ruleset::default()
            .set_compatibility(CompatLevel::HardRequirement)
            .handle_access(AccessFs::from_all(ABI::V1))
            .and_then(Ruleset::create)
            .and_then(|rules| rules.add_rule(PathBeneath::new(folder, read)))
            .and_then(|rules| rules.add_rule(PathBeneath::new(program, execute)))
            .and_then(landlock::RulesetCreated::restrict_self)
            .map(drop)
            .map_err(std::io::Error::other)
    }
}

#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub(crate) struct Confined(std::convert::Infallible);

#[cfg(not(target_os = "linux"))]
impl Confined {
    pub(crate) const fn run<T>(
        &self,
        _: impl FnOnce() -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        match self.0 {}
    }
}
