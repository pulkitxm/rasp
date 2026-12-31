use zed_extension_api::settings::LspSettings;
use zed_extension_api::{
    Architecture, Command, Extension, LanguageServerId, LanguageServerInstallationStatus as Status,
    Os, Result, Worktree, current_platform, make_file_executable, npm_install_package,
    npm_package_installed_version, npm_package_latest_version, register_extension,
    set_language_server_installation_status,
};

struct Rasp;

fn package() -> Result<(&'static str, &'static str)> {
    match current_platform() {
        (Os::Mac, Architecture::Aarch64) => Ok(("@pulkitxm/rasp-darwin-arm64", "rasp")),
        (Os::Mac, Architecture::X8664) => Ok(("@pulkitxm/rasp-darwin-x64", "rasp")),
        (Os::Linux, Architecture::Aarch64) => Ok(("@pulkitxm/rasp-linux-arm64", "rasp")),
        (Os::Linux, Architecture::X8664) => Ok(("@pulkitxm/rasp-linux-x64", "rasp")),
        (Os::Windows, Architecture::X8664) => Ok(("@pulkitxm/rasp-win32-x64", "rasp.exe")),
        _ => Err(
            "rasp has no program for this computer. Build it with `cargo install rasp-cli`".into(),
        ),
    }
}

fn installed(id: &LanguageServerId) -> Result<String> {
    let (package, program) = package()?;
    let here = npm_package_installed_version(package)?;
    set_language_server_installation_status(id, &Status::CheckingForUpdate);
    match npm_package_latest_version(package) {
        Ok(latest) if here.as_ref() != Some(&latest) => {
            set_language_server_installation_status(id, &Status::Downloading);
            npm_install_package(package, &latest)?;
        }
        Err(reason) if here.is_none() => return Err(reason),
        _ => {}
    }
    let path = format!("node_modules/{package}/bin/{program}");
    make_file_executable(&path)?;
    Ok(path)
}

impl Extension for Rasp {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        let own = LspSettings::for_worktree(id.as_ref(), worktree)?.binary;
        let (path, args) = own.map_or((None, None), |own| (own.path, own.arguments));
        let command = match path.or_else(|| worktree.which("rasp")) {
            Some(path) => path,
            None => installed(id)?,
        };
        Ok(Command {
            command,
            args: args.unwrap_or_else(|| vec!["lsp".into()]),
            env: worktree.shell_env(),
        })
    }
}

register_extension!(Rasp);
