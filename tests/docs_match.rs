use std::path::Path;

fn text(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

#[test]
fn no_package_promises_a_type_checker() {
    for file in [
        "Cargo.toml",
        "npm/rasp/package.json",
        "packaging/aur/PKGBUILD",
        "packaging/chocolatey/rasp.nuspec",
        "packaging/homebrew/rasp.rb",
        "packaging/nfpm.yaml",
        "packaging/scoop/rasp.json",
        "packaging/snap/snapcraft.yaml",
        "packaging/winget/Pulkitxm.Rasp.locale.en-US.yaml",
        "scripts/build-wheels.py",
    ] {
        assert!(!text(file).contains("type checker"), "{file}");
    }
}
