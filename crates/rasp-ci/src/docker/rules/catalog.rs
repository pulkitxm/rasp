use crate::Severity;

pub(in crate::docker) type Entry = (&'static str, Severity, &'static str);

pub(in crate::docker) const SYNTAX: &str = "DL1000";

const CATALOG: [Entry; 74] = [
    (
        "DL1000",
        Severity::Error,
        "this file does not follow the Dockerfile syntax here",
    ),
    (
        "DL1001",
        Severity::Style,
        "an inline comment switches rules off for this instruction",
    ),
    ("DL3000", Severity::Error, "WORKDIR needs an absolute path"),
    (
        "DL3001",
        Severity::Info,
        "this command has no use inside a container build",
    ),
    (
        "DL3002",
        Severity::Warning,
        "the stage ends with the root user",
    ),
    (
        "DL3003",
        Severity::Warning,
        "change the folder with WORKDIR instead of cd",
    ),
    (
        "DL3004",
        Severity::Error,
        "sudo is not needed in a build; pick the user with USER",
    ),
    ("DL3006", Severity::Warning, "the base image has no tag"),
    (
        "DL3007",
        Severity::Warning,
        "the latest tag moves; pin a release of the base image",
    ),
    (
        "DL3008",
        Severity::Warning,
        "pin the versions of the packages that apt-get installs",
    ),
    (
        "DL3009",
        Severity::Info,
        "the package lists of apt stay in the image; remove /var/lib/apt/lists/* in the same RUN",
    ),
    (
        "DL3010",
        Severity::Info,
        "ADD unpacks a local archive without a separate extraction step",
    ),
    (
        "DL3011",
        Severity::Error,
        "a port has to be between 0 and 65535",
    ),
    (
        "DL3012",
        Severity::Error,
        "a stage can only have one HEALTHCHECK",
    ),
    (
        "DL3013",
        Severity::Warning,
        "pin the versions of the packages that pip installs",
    ),
    (
        "DL3014",
        Severity::Warning,
        "apt-get asks for confirmation here; pass -y",
    ),
    (
        "DL3015",
        Severity::Info,
        "apt-get also installs recommended packages; pass --no-install-recommends",
    ),
    (
        "DL3016",
        Severity::Warning,
        "pin the versions of the packages that npm installs",
    ),
    (
        "DL3018",
        Severity::Warning,
        "pin the versions of the packages that apk adds",
    ),
    (
        "DL3019",
        Severity::Info,
        "apk keeps its index in the image; pass --no-cache",
    ),
    (
        "DL3020",
        Severity::Error,
        "copy local files and folders with COPY, not ADD",
    ),
    (
        "DL3021",
        Severity::Error,
        "with several sources the COPY target has to end with a slash",
    ),
    (
        "DL3022",
        Severity::Warning,
        "COPY --from names no earlier stage",
    ),
    ("DL3023", Severity::Error, "a stage cannot copy from itself"),
    ("DL3024", Severity::Error, "two stages share this name"),
    (
        "DL3025",
        Severity::Warning,
        "write CMD and ENTRYPOINT arguments as a JSON array",
    ),
    (
        "DL3026",
        Severity::Error,
        "the base image comes from a registry that is not trusted",
    ),
    (
        "DL3027",
        Severity::Warning,
        "apt is made for terminals; call apt-get or apt-cache",
    ),
    ("DL3028", Severity::Warning, "pin the versions of the gems"),
    (
        "DL3029",
        Severity::Warning,
        "a fixed --platform on FROM ties the image to one architecture",
    ),
    (
        "DL3030",
        Severity::Warning,
        "yum asks for confirmation here; pass -y",
    ),
    (
        "DL3032",
        Severity::Warning,
        "yum leaves its cache in the image; run yum clean all",
    ),
    (
        "DL3033",
        Severity::Warning,
        "pin the versions of the packages that yum installs",
    ),
    (
        "DL3034",
        Severity::Warning,
        "zypper asks for confirmation here; pass -y",
    ),
    (
        "DL3035",
        Severity::Warning,
        "a distribution upgrade does not belong in an image build",
    ),
    (
        "DL3036",
        Severity::Warning,
        "zypper leaves its cache in the image; run zypper clean",
    ),
    (
        "DL3037",
        Severity::Warning,
        "pin the versions of the packages that zypper installs",
    ),
    (
        "DL3038",
        Severity::Warning,
        "dnf asks for confirmation here; pass -y",
    ),
    (
        "DL3040",
        Severity::Warning,
        "dnf leaves its cache in the image; run dnf clean all",
    ),
    (
        "DL3041",
        Severity::Warning,
        "pin the versions of the packages that dnf installs",
    ),
    (
        "DL3042",
        Severity::Warning,
        "pip leaves its cache in the image; pass --no-cache-dir",
    ),
    (
        "DL3043",
        Severity::Error,
        "ONBUILD cannot trigger ONBUILD, FROM or MAINTAINER",
    ),
    (
        "DL3044",
        Severity::Error,
        "an ENV value uses a variable that the same instruction sets",
    ),
    (
        "DL3045",
        Severity::Warning,
        "a relative COPY target needs a WORKDIR before it",
    ),
    (
        "DL3046",
        Severity::Warning,
        "useradd with a high user id makes a huge log file; pass --no-log-init",
    ),
    (
        "DL3047",
        Severity::Info,
        "wget fills the build log with its progress bar",
    ),
    ("DL3048", Severity::Style, "this label key is not valid"),
    ("DL3049", Severity::Info, "a required label is missing"),
    (
        "DL3050",
        Severity::Info,
        "a label is not part of the label schema",
    ),
    ("DL3051", Severity::Warning, "a required label is empty"),
    ("DL3052", Severity::Warning, "a label has to hold a URL"),
    (
        "DL3053",
        Severity::Warning,
        "a label has to hold an RFC 3339 time",
    ),
    (
        "DL3054",
        Severity::Warning,
        "a label has to hold an SPDX license identifier",
    ),
    (
        "DL3055",
        Severity::Warning,
        "a label has to hold a git hash",
    ),
    (
        "DL3056",
        Severity::Warning,
        "a label has to hold a semantic version",
    ),
    ("DL3057", Severity::Warning, "the stage has no HEALTHCHECK"),
    (
        "DL3058",
        Severity::Warning,
        "a label has to hold an email address",
    ),
    (
        "DL3059",
        Severity::Info,
        "join RUN instructions that follow each other",
    ),
    (
        "DL3060",
        Severity::Info,
        "yarn leaves its cache in the image; run yarn cache clean",
    ),
    (
        "DL3061",
        Severity::Error,
        "only ARG can stand before the first FROM",
    ),
    (
        "DL3062",
        Severity::Warning,
        "pin the versions of the Go packages",
    ),
    ("DL3063", Severity::Warning, "this stage name is reserved"),
    (
        "DL3064",
        Severity::Warning,
        "a secret does not belong in ARG or ENV",
    ),
    (
        "DL3065",
        Severity::Warning,
        "TARGETPLATFORM is already the platform of FROM",
    ),
    (
        "DL3066",
        Severity::Info,
        "name the last user by its numeric id",
    ),
    (
        "DL3067",
        Severity::Warning,
        "copying the root folder of another stage takes too much",
    ),
    (
        "DL3068",
        Severity::Warning,
        "pin the versions of the extensions that pecl installs",
    ),
    (
        "DL3069",
        Severity::Warning,
        "pin the versions of the packages that composer adds",
    ),
    (
        "DL4000",
        Severity::Error,
        "name the maintainer in a label; the MAINTAINER instruction is out of use",
    ),
    (
        "DL4001",
        Severity::Warning,
        "the stage uses both wget and curl",
    ),
    (
        "DL4003",
        Severity::Warning,
        "only the last CMD of a stage counts",
    ),
    (
        "DL4004",
        Severity::Error,
        "only the last ENTRYPOINT of a stage counts",
    ),
    (
        "DL4005",
        Severity::Warning,
        "change the default shell with SHELL",
    ),
    (
        "DL4006",
        Severity::Warning,
        "set the pipefail option with SHELL before a RUN with a pipe",
    ),
];

pub(in crate::docker) const OPTIONAL: [&str; 2] = ["DL1001", "DL3057"];

pub(in crate::docker) fn entry(rule: &str) -> Entry {
    CATALOG
        .into_iter()
        .find(|(name, ..)| *name == rule)
        .unwrap_or(("DL1000", Severity::Error, ""))
}
