use std::path::Path;

const ACKNOWLEDGEMENT: &str = "This product includes software developed in part by support from \
     the Defense Advanced Research Project Agency (DARPA)";

fn read(path: &str) -> String {
    let full = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    let text = std::fs::read_to_string(full).expect(path);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_acknowledgement_of_pmd_is_in_the_documentation() {
    assert!(read("LICENSE-pmd").contains(&format!("\"{ACKNOWLEDGEMENT}\"")));
    for path in [
        "NOTICE",
        "../../README.md",
        "../../THIRD-PARTY-LICENSES.txt",
        "../../site/src/pages/docs/languages.astro",
        "../../site/src/data/licenses.json",
    ] {
        assert!(read(path).contains(ACKNOWLEDGEMENT), "{path}");
    }
    let page = read("../../site/src/pages/docs/licenses.astro");
    assert!(page.contains("licenses.acknowledgements.map"), "{page}");
}

#[test]
fn every_license_of_the_crate_has_its_text() {
    let manifest = read("Cargo.toml");
    let (_, rest) = manifest.split_once("license = \"").expect("a license");
    let (expression, _) = rest.split_once('"').expect("the end of the license");
    let texts = read("../../THIRD-PARTY-LICENSES.txt");
    for license in expression.split(" AND ") {
        let file = match license {
            "MIT" => "LICENSE-MIT",
            "Apache-2.0" => "LICENSE-google-java-format",
            "BSD-2-Clause" => "LICENSE-commonmark-java",
            "Unicode-3.0" => "LICENSE-UNICODE",
            "LicenseRef-PMD" => "LICENSE-pmd",
            _ => "",
        };
        assert!(!file.is_empty(), "no license file is named for {license}");
        let text = read(file);
        assert!(!text.is_empty(), "{file}");
        if license == "MIT" {
            assert_eq!(text, read("../../LICENSE"), "{file}");
        } else {
            assert!(texts.contains(&text), "{file}");
        }
    }
}
