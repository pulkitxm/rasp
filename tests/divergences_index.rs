use std::path::Path;

#[test]
fn the_index_links_every_divergence_once() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/divergences");
    let index = std::fs::read_to_string(folder.join("README.md")).unwrap();
    let mut linked: Vec<String> = index
        .lines()
        .filter(|line| line.starts_with("- ["))
        .filter_map(|line| line.rsplit_once("](")?.1.strip_suffix(')'))
        .map(str::to_owned)
        .collect();
    linked.sort();
    let mut files: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "README.md")
        .collect();
    files.sort();
    assert_eq!(linked, files);
}
