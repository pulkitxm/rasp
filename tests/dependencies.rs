#[test]
fn ruffs_language_server_is_not_built() {
    let lock = include_str!("../Cargo.lock");
    for name in ["ruff_server", "lsp-server"] {
        assert!(!lock.contains(&format!("name = \"{name}\"\n")), "{name}");
    }
}
