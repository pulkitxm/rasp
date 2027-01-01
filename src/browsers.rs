use std::path::{Path, PathBuf};

struct Browser {
    names: &'static [&'static str],
    apps: &'static [&'static str],
    on_windows: &'static [&'static str],
    on_linux: &'static [&'static str],
}

const CHROME: Browser = Browser {
    names: &[
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "chromium-browser",
        "chrome",
    ],
    apps: &["Google Chrome", "Chromium"],
    on_windows: &[
        "Google/Chrome/Application/chrome.exe",
        "Chromium/Application/chrome.exe",
    ],
    on_linux: &[
        "/opt/google/chrome/chrome",
        "/usr/lib/chromium/chromium",
        "/usr/lib64/chromium-browser/chromium-browser",
    ],
};

const EARLY_CHROME: Browser = Browser {
    names: &["google-chrome-beta", "google-chrome-unstable"],
    apps: &[
        "Google Chrome Beta",
        "Google Chrome Dev",
        "Google Chrome Canary",
        "Google Chrome for Testing",
    ],
    on_windows: &[
        "Google/Chrome Beta/Application/chrome.exe",
        "Google/Chrome Dev/Application/chrome.exe",
        "Google/Chrome SxS/Application/chrome.exe",
    ],
    on_linux: &[
        "/opt/google/chrome-beta/chrome",
        "/opt/google/chrome-unstable/chrome",
    ],
};

const EDGE: Browser = Browser {
    names: &[
        "microsoft-edge-stable",
        "microsoft-edge",
        "msedge",
        "microsoft-edge-beta",
        "microsoft-edge-dev",
    ],
    apps: &[
        "Microsoft Edge",
        "Microsoft Edge Beta",
        "Microsoft Edge Dev",
        "Microsoft Edge Canary",
    ],
    on_windows: &[
        "Microsoft/Edge/Application/msedge.exe",
        "Microsoft/Edge Beta/Application/msedge.exe",
        "Microsoft/Edge Dev/Application/msedge.exe",
        "Microsoft/Edge SxS/Application/msedge.exe",
    ],
    on_linux: &[
        "/opt/microsoft/msedge/msedge",
        "/opt/microsoft/msedge-beta/msedge",
        "/opt/microsoft/msedge-dev/msedge",
    ],
};

const FIREFOX: Browser = Browser {
    names: &[
        "firefox",
        "firefox-esr",
        "firefox-beta",
        "firefox-nightly",
        "firefox-developer-edition",
    ],
    apps: &["Firefox", "Firefox Developer Edition", "Firefox Nightly"],
    on_windows: &[
        "Mozilla Firefox/firefox.exe",
        "Firefox Developer Edition/firefox.exe",
        "Firefox Nightly/firefox.exe",
    ],
    on_linux: &[
        "/opt/firefox/firefox",
        "/usr/lib/firefox/firefox",
        "/usr/lib/firefox-esr/firefox-esr",
        "/usr/lib64/firefox/firefox",
    ],
};

const SAFARI: Browser = Browser {
    names: &["safaridriver"],
    apps: &["Safari", "Safari Technology Preview"],
    on_windows: &[],
    on_linux: &[],
};

const ALL: [Browser; 5] = [CHROME, EARLY_CHROME, EDGE, FIREFOX, SAFARI];

const DRIVERS: [&str; 3] = ["chromedriver", "geckodriver", "msedgedriver"];

const VARIABLES: [&str; 21] = [
    "CHROMEDRIVER_PATH",
    "CHROME_BIN",
    "CHROME_PATH",
    "CHROMIUM_BIN",
    "CHROMIUM_PATH",
    "EDGE_BIN",
    "EDGE_PATH",
    "FIREFOX_BIN",
    "FIREFOX_PATH",
    "GOOGLE_CHROME_BIN",
    "GOOGLE_CHROME_SHIM",
    "LIGHTHOUSE_CHROMIUM_PATH",
    "MSEDGE_BIN",
    "PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH",
    "PLAYWRIGHT_FIREFOX_EXECUTABLE_PATH",
    "PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH",
    "PUPPETEER_EXECUTABLE_PATH",
    "SE_CHROMEDRIVER",
    "SE_CHROME_PATH",
    "SE_EDGEDRIVER",
    "SE_GECKODRIVER",
];

const FOLDERS_OF_DRIVERS: [&str; 3] = ["CHROMEWEBDRIVER", "EDGEWEBDRIVER", "GECKOWEBDRIVER"];

impl Browser {
    fn places(&self) -> Vec<PathBuf> {
        let mut places = Vec::new();
        if cfg!(target_os = "macos") {
            let at_home = std::env::home_dir().map(|home| home.join("Applications"));
            for folder in [Some(PathBuf::from("/Applications")), at_home] {
                let Some(folder) = folder else {
                    continue;
                };
                places.extend(self.apps.iter().flat_map(|app| {
                    let programs = folder.join(format!("{app}.app/Contents/MacOS"));
                    [programs.join(app), programs.join("firefox")]
                }));
            }
        } else if cfg!(windows) {
            for variable in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
                let folder = std::env::var_os(variable).map(PathBuf::from);
                let programs = self.on_windows.iter();
                places.extend(programs.filter_map(|program| Some(folder.as_ref()?.join(program))));
            }
        } else {
            places.extend(self.on_linux.iter().map(PathBuf::from));
        }
        places.retain(|place| place.is_file());
        places
    }
}

pub(crate) fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| {
            [
                dir.join(name),
                dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            ]
        })
        .find(|candidate| candidate.is_file())
}

pub(crate) fn chrome() -> Option<PathBuf> {
    CHROME
        .names
        .iter()
        .find_map(|name| on_path(name))
        .or_else(|| CHROME.places().into_iter().next())
}

pub(crate) fn names() -> impl Iterator<Item = &'static str> {
    let browsers = ALL.into_iter().flat_map(|browser| browser.names);
    browsers.copied().chain(DRIVERS)
}

pub(crate) fn is_one(path: &Path) -> bool {
    let name = path.file_stem().and_then(std::ffi::OsStr::to_str);
    name.is_some_and(|name| names().any(|browser| browser == name))
}

fn chosen(value: &std::ffi::OsStr) -> Option<PathBuf> {
    let path = PathBuf::from(value);
    if path.is_file() {
        return Some(path);
    }
    on_path(path.to_str().filter(|name| !name.is_empty())?)
}

pub(crate) fn chosen_by(variable: &str, value: &str) -> Option<PathBuf> {
    VARIABLES
        .contains(&variable)
        .then(|| chosen(value.as_ref()))
        .flatten()
}

pub(crate) fn places() -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = ALL.iter().flat_map(Browser::places).collect();
    let named = VARIABLES.iter().filter_map(std::env::var_os);
    places.extend(named.filter_map(|value| chosen(&value)));
    for folder in FOLDERS_OF_DRIVERS.iter().filter_map(std::env::var_os) {
        let drivers = DRIVERS.map(|name| format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let drivers = drivers.map(|name| Path::new(&folder).join(name));
        places.extend(drivers.into_iter().filter(|path| path.is_file()));
    }
    places
}

const PACKAGES: [&str; 9] = [
    "@playwright/test",
    "chromedriver",
    "cypress",
    "geckodriver",
    "lighthouse",
    "playwright",
    "playwright-core",
    "puppeteer",
    "puppeteer-core",
];

pub(crate) fn packages_above(dir: &Path, root: &Path) -> Vec<PathBuf> {
    let folders = dir
        .ancestors()
        .take_while(|folder| folder.starts_with(root));
    let packages = folders
        .map(|folder| folder.join("node_modules"))
        .filter(|folder| folder.is_dir())
        .flat_map(|folder| PACKAGES.map(|name| folder.join(name).join("package.json")));
    packages.filter(|file| file.is_file()).collect()
}
