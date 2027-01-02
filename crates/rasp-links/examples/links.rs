use std::io::{Write as _, stderr, stdout};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use rasp_links::{Net, Outcome, Settings, check};
use ureq::unversioned::resolver::DefaultResolver;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut given = std::env::args().skip(1);
    let how = given.next().ok_or("say --offline or --online first")?;
    let root = std::fs::canonicalize(given.next().ok_or("name a folder")?)?;
    let files: Vec<PathBuf> = given.map(|name| root.join(name)).collect();
    let settings = Settings::read(&root)?;
    let net = (how == "--online").then(|| Net {
        roots: ureq::tls::RootCerts::PlatformVerifier,
        resolver: Arc::new(DefaultResolver::default()),
        agent: concat!("rasp/", env!("CARGO_PKG_VERSION")).to_owned(),
        token: None,
        api: "https://api.github.com".to_owned(),
        patience: Duration::from_mins(5),
        told: |text| _ = writeln!(stderr(), "{text}"),
    });
    let mut out = stdout().lock();
    for page in check(&root, &files, &settings, net)? {
        let path = page.path.strip_prefix(&root)?;
        for link in page.links {
            let outcome = match link.outcome {
                Outcome::Fine => "fine".to_owned(),
                Outcome::LeftOut => "left out".to_owned(),
                Outcome::Broken(why) => why.to_string(),
            };
            let place = format!("{}:{}:{}", path.display(), link.line, link.column);
            writeln!(out, "{place}\t{}\t{outcome}", link.target)?;
        }
    }
    Ok(())
}
