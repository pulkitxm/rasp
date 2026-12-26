#![expect(
    clippy::unwrap_used,
    clippy::string_slice,
    reason = "a failing test may panic"
)]

use std::time::Duration;
#[cfg(not(unix))]
use std::time::Instant;

use rasp_ci::docker::{Config, analyse};
use rasp_ci::{Finding, Severity};

#[path = "../../../tests/support/growth.rs"]
mod growth;

type Case = (&'static str, &'static str, &'static [&'static str]);

const FAILING: &[Case] = &[
    ("", "FROM debian:12\nRUNS a\n", &["DL1000 2:4 error"]),
    (
        "override:\n  warning: [DL1001]\n",
        "# hadolint ignore=DL3006\nFROM debian\n",
        &["DL1001 1:1 warning"],
    ),
    ("", "FROM debian:12\nWORKDIR a/b\n", &["DL3000 2:1 error"]),
    ("", "FROM debian:12\nRUN ssh a\n", &["DL3001 2:1 info"]),
    (
        "",
        "FROM debian:12\nUSER root\n",
        &["DL3002 2:1 warning", "DL3066 2:1 info"],
    ),
    (
        "",
        "FROM debian:12\nRUN cd /a && make\n",
        &["DL3003 2:1 warning"],
    ),
    ("", "FROM debian:12\nRUN a; sudo b\n", &["DL3004 2:1 error"]),
    ("", "FROM debian\n", &["DL3006 1:1 warning"]),
    ("", "FROM debian:latest\n", &["DL3007 1:1 warning"]),
    (
        "",
        "FROM debian:12\nRUN apt-get install -y --no-install-recommends a && rm -rf /var/lib/apt/lists/*\n",
        &["DL3008 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN apt-get update && a\n",
        &["DL3009 2:1 info"],
    ),
    (
        "",
        "FROM debian:12\nCOPY a.tar.gz /b/\nRUN tar -xf /b/a.tar.gz\n",
        &["DL3010 2:1 info"],
    ),
    (
        "",
        "FROM debian:12\nEXPOSE 80 65536\n",
        &["DL3011 2:1 error"],
    ),
    (
        "",
        "FROM debian:12\nHEALTHCHECK CMD [\"a\"]\nHEALTHCHECK CMD [\"b\"]\n",
        &["DL3012 3:1 error"],
    ),
    (
        "",
        "FROM debian:12\nRUN pip install --no-cache-dir a\n",
        &["DL3013 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN apt-get install --no-install-recommends -qqq a=1\n",
        &["DL3014 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN apt-get install -y a=1\n",
        &["DL3015 2:1 info"],
    ),
    (
        "",
        "FROM debian:12\nRUN npm install a\n",
        &["DL3016 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN apk add --no-cache a\n",
        &["DL3018 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN apk add a=1\n",
        &["DL3019 2:1 info"],
    ),
    ("", "FROM debian:12\nADD a /b\n", &["DL3020 2:1 error"]),
    ("", "FROM debian:12\nCOPY a b /c\n", &["DL3021 2:1 error"]),
    (
        "",
        "FROM debian:12\nCOPY --from=a b /c\n",
        &["DL3022 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12 AS a\nCOPY --from=a b /c\n",
        &["DL3023 2:1 error"],
    ),
    (
        "",
        "FROM debian:12 AS a\nFROM debian:11 AS a\n",
        &["DL3024 2:1 error"],
    ),
    (
        "",
        "FROM debian:12\nCMD a b\nENTRYPOINT c\n",
        &["DL3025 2:1 warning", "DL3025 3:1 warning"],
    ),
    (
        "trustedRegistries: [example.com]\n",
        "FROM other.io/a:1\n",
        &["DL3026 1:1 error"],
    ),
    (
        "",
        "FROM debian:12\nRUN apt install a\n",
        &["DL3027 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN gem install a\n",
        &["DL3028 2:1 warning"],
    ),
    (
        "",
        "FROM --platform=linux/amd64 debian:12\n",
        &["DL3029 1:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN yum install a-1 && yum clean all\n",
        &["DL3030 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN yum install -y a-1\n",
        &["DL3032 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN yum install -y a && yum clean all\n",
        &["DL3033 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN zypper install a=1 && zypper clean\n",
        &["DL3034 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN zypper dist-upgrade\n",
        &["DL3035 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN zypper install -y a=1\n",
        &["DL3036 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN zypper install -y a && zypper clean\n",
        &["DL3037 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN dnf install a-1 && dnf clean all\n",
        &["DL3038 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN dnf install -y a-1\n",
        &["DL3040 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN dnf install -y a && dnf clean all\n",
        &["DL3041 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN pip install a==1\n",
        &["DL3042 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nONBUILD ONBUILD RUN a\nONBUILD FROM a\n",
        &["DL3043 2:1 error", "DL3043 3:1 error"],
    ),
    ("", "FROM debian:12\nENV A=1 B=$A\n", &["DL3044 2:1 error"]),
    ("", "FROM debian:12\nCOPY a b\n", &["DL3045 2:1 warning"]),
    (
        "",
        "FROM debian:12\nRUN useradd -u 123456 a\n",
        &["DL3046 2:1 warning"],
    ),
    ("", "FROM debian:12\nRUN wget a\n", &["DL3047 2:1 info"]),
    (
        "",
        "FROM debian:12\nLABEL a..b=\"c\"\n",
        &["DL3048 2:1 style"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &["DL3049 1:1 info"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"b\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\" more=\"a\"\n",
        &["DL3050 2:1 info"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &["DL3051 2:1 warning"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"a b\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &["DL3052 2:1 warning"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"yesterday\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &["DL3053 2:1 warning"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"None\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &["DL3054 2:1 warning"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"xyz\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &["DL3055 2:1 warning"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1\" contact=\"a@example.com\"\n",
        &["DL3056 2:1 warning"],
    ),
    (
        "override:\n  info: [DL3057]\n",
        "FROM debian:12\nUSER 1\n",
        &["DL3057 1:1 info"],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a\"\n",
        &["DL3058 2:1 warning"],
    ),
    ("", "FROM debian:12\nRUN a\nRUN b\n", &["DL3059 3:1 info"]),
    (
        "",
        "FROM debian:12\nRUN yarn install\n",
        &["DL3060 2:1 info"],
    ),
    ("", "USER 1\nFROM debian:12\n", &["DL3061 1:1 error"]),
    (
        "",
        "FROM debian:12\nRUN go install example.com/a\n",
        &["DL3062 2:1 warning"],
    ),
    ("", "FROM debian:12 AS scratch\n", &["DL3063 1:1 warning"]),
    (
        "",
        "FROM debian:12\nENV A_PASSWORD=b\n",
        &["DL3064 2:1 warning"],
    ),
    (
        "",
        "FROM --platform=$TARGETPLATFORM debian:12\n",
        &["DL3065 1:1 warning"],
    ),
    ("", "FROM debian:12\nUSER a\n", &["DL3066 2:1 info"]),
    (
        "",
        "FROM debian:12 AS a\nFROM debian:12\nCOPY --from=a / /\n",
        &["DL3067 3:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN pecl install a\n",
        &["DL3068 2:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nRUN composer require a/b\n",
        &["DL3069 2:1 warning"],
    ),
    ("", "FROM debian:12\nMAINTAINER a\n", &["DL4000 2:1 error"]),
    (
        "",
        "FROM debian:12\nRUN curl a\nCOPY a /b\nRUN wget -q a\n",
        &["DL4001 4:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nCMD [\"a\"]\nCMD [\"b\"]\n",
        &["DL4003 3:1 warning"],
    ),
    (
        "",
        "FROM debian:12\nENTRYPOINT [\"a\"]\nENTRYPOINT [\"b\"]\n",
        &["DL4004 3:1 error"],
    ),
    (
        "",
        "FROM debian:12\nRUN ln -sf /bin/bash /bin/sh\n",
        &["DL4005 2:1 warning"],
    ),
    ("", "FROM debian:12\nRUN a | b\n", &["DL4006 2:1 warning"]),
];

const CLEAN: &[Case] = &[
    ("", "FROM debian:12\nEXPOSE \n", &[]),
    ("", "FROM debian:12\n# a comment\n", &[]),
    ("", "FROM debian:12\nWORKDIR /a\nWORKDIR ${A}/b\n", &[]),
    ("", "FROM debian:12\nRUN echo ssh\n", &[]),
    ("", "FROM debian:12\nUSER root\nUSER 1000\n", &[]),
    ("", "FROM debian:12\nWORKDIR /a\nRUN make\n", &[]),
    ("", "FROM debian:12\nRUN echo sudo\n", &[]),
    (
        "",
        "FROM debian:12 AS a\nFROM a\nFROM scratch\nFROM ${b}\n",
        &[],
    ),
    ("", "FROM debian:12\nFROM debian:latest@sha256:0a\n", &[]),
    (
        "",
        "FROM debian:12\nRUN apt-get install -y --no-install-recommends a=1 ./b.deb && rm -rf /var/lib/apt/lists/*\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN apt-get update && a && rm -rf /var/lib/apt/lists/*\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nCOPY a.tar.gz /b/\nRUN tar -xf /b/a.tar.gz\nFROM debian:12\n",
        &[],
    ),
    ("", "FROM debian:12\nEXPOSE 80 65535/udp $a\n", &[]),
    (
        "",
        "FROM debian:12\nHEALTHCHECK CMD [\"a\"]\nFROM debian:12\nHEALTHCHECK NONE\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN pip install --no-cache-dir a==1\nWORKDIR /a\nRUN pip install --no-cache-dir -r b.txt\nWORKDIR /b\nRUN pip install --no-cache-dir b .\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN apt-get install --no-install-recommends -qq a=1\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN apt-get install -y -o APT::Install-Recommends=false a=1\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN npm install a@1 ./b && npm ci\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN apk add --no-cache a=1 --virtual .b b~2\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN --mount=type=cache,target=/var/cache/apk apk add a=1\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nADD https://example.com/a /b\nADD a.tar.gz /b\n",
        &[],
    ),
    ("", "FROM debian:12\nCOPY a b /c/\nCOPY a \"$b\"\n", &[]),
    (
        "",
        "FROM debian:12 AS a\nFROM debian:12\nCOPY --from=a b /c\nCOPY --from=0 b /c\n",
        &[],
    ),
    (
        "",
        "FROM debian:12 AS a\nFROM a AS b\nCOPY --from=a b /c\n",
        &[],
    ),
    ("", "FROM debian:12 AS a\nFROM debian:11 AS b\n", &[]),
    (
        "",
        "FROM debian:12\nCMD [\"a\", \"b\"]\nENTRYPOINT [\"c\"]\n",
        &[],
    ),
    (
        "trustedRegistries: [example.com, \"*.trusted.io\"]\n",
        "FROM example.com/a:1\nFROM b.trusted.io/a:1\n",
        &[],
    ),
    ("", "FROM debian:12\nRUN echo apt\n", &[]),
    (
        "",
        "FROM debian:12\nRUN gem install a:1 b --version 2\n",
        &[],
    ),
    ("", "FROM --platform=$BUILDPLATFORM debian:12\n", &[]),
    (
        "",
        "FROM debian:12\nRUN yum install -y a-1 && yum clean all\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN yum install -y a-1 && rm -rf /var/cache/yum/*\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN yum install -y a-1 b-1.rpm && yum clean all\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN zypper install -y a=1 && zypper clean\n",
        &[],
    ),
    ("", "FROM debian:12\nRUN zypper refresh\n", &[]),
    (
        "",
        "FROM debian:12\nRUN zypper -rn in a=1 && zypper clean\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN zypper install -y a=1 && zypper cc\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN zypper install -y \"a>=1\" b.rpm && zypper clean\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN dnf install -y a-1 && dnf clean all\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN microdnf install -y a-1 && microdnf clean all\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN dnf install -y a-1 && dnf clean all\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nENV PIP_NO_CACHE_DIR=1\nRUN pip install a==1\n",
        &[],
    ),
    ("", "FROM debian:12\nONBUILD RUN a\n", &[]),
    ("", "FROM debian:12\nENV A=1\nENV B=$A\n", &[]),
    ("", "FROM debian:12\nWORKDIR /a\nCOPY a b\n", &[]),
    (
        "",
        "FROM debian:12\nRUN useradd -l -u 123456 a\nRUN useradd -u 1234 b\n",
        &["DL3059 3:1 info"],
    ),
    (
        "",
        "FROM debian:12\nRUN wget -q a\nRUN wget --progress=dot:giga a\n",
        &["DL3059 3:1 info"],
    ),
    ("", "FROM debian:12\nLABEL a.b=\"c\"\n", &[]),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"b\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"b\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"b\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"b\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"b\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"Apache-2.0\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"a\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3-a+b\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "override:\n  info: [DL3057]\n",
        "FROM debian:12\nHEALTHCHECK CMD [\"a\"]\n",
        &[],
    ),
    (
        "label-schema:\n  author: text\n  made: rfc3339\n  licence: spdx\n  site: url\n  commit: hash\n  version: semver\n  contact: email\nstrict-labels: true\n",
        "FROM debian:12\nLABEL author=\"b\" made=\"2024-01-02T03:04:05Z\" licence=\"MIT\" site=\"https://example.com/a\" commit=\"0123456789abcdef0123456789abcdef01234567\" version=\"1.2.3\" contact=\"a@example.com\"\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN a\nCOPY a /b\nRUN b\nRUN c && d\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nRUN yarn install && yarn cache clean\n",
        &[],
    ),
    ("", "ARG a=12\nFROM debian:$a\n", &[]),
    ("", "FROM debian:12\nRUN go install example.com/a@v1\n", &[]),
    ("", "FROM debian:12 AS a\n", &[]),
    ("", "FROM debian:12\nENV A=b\n", &[]),
    ("", "FROM --platform=$BUILDPLATFORM debian:12\n", &[]),
    ("", "FROM debian:12\nUSER 1:2\n", &[]),
    (
        "",
        "FROM debian:12 AS a\nFROM debian:12\nCOPY --from=a /b /\n",
        &[],
    ),
    ("", "FROM debian:12\nRUN pecl install a-1.2\n", &[]),
    ("", "FROM debian:12\nRUN composer require a/b:1.2\n", &[]),
    ("", "FROM debian:12\nLABEL maintainer=\"a\"\n", &[]),
    (
        "",
        "FROM debian:12\nRUN curl a\nFROM debian:12\nRUN wget -q a\n",
        &[],
    ),
    (
        "",
        "FROM debian:12\nCMD [\"a\"]\nFROM debian:12\nCMD [\"b\"]\n",
        &[],
    ),
    ("", "FROM debian:12\nENTRYPOINT [\"a\"]\nCMD [\"b\"]\n", &[]),
    ("", "FROM debian:12\nRUN ln -s /a /b\n", &[]),
    (
        "",
        "FROM debian:12\nSHELL [\"/bin/bash\", \"-o\", \"pipefail\", \"-c\"]\nRUN a | b\n",
        &[],
    ),
];

const CONTINUATION_IN_WORDS: &[Case] = &[
    ("", "\\\nFROM a:1\n", &["DL1000 1:1 error"]),
    ("", "FROM a:1\nR\\\nUN b\n", &["DL1000 2:1 error"]),
    ("", "FROM a:1\nFROM a\\\n AS b\n", &["DL1000 3:5 error"]),
    (
        "",
        "FROM a:1\nCOPY --from=a\\\n b /c\n",
        &["DL1000 3:6 error"],
    ),
    ("", "FROM a:1\nEXPOSE 80\\\n-81\n", &["DL1000 3:1 error"]),
    ("", "FROM a:1\nEXPOSE 8\\\n0\n", &["DL1000 3:1 error"]),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=\\\n5s CMD [\"a\"]\n",
        &["DL1000 2:24 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --inter\\\nval=5s CMD [\"a\"]\n",
        &["DL1000 3:8 error"],
    ),
    (
        "",
        "FROM a:1\nRUN --mount=type=cache,target=/x\\\n b\n",
        &["DL1000 3:3 error"],
    ),
    (
        "",
        "FROM a:1\nRUN --network=ho\\\nst b\n",
        &["DL1000 2:15 error"],
    ),
    ("", "FROM a:1\nENV a=\\\n\"b\"\n", &["DL1000 3:1 error"]),
    ("", "FROM a:1\nENV a=\\\n b\n", &[]),
    ("", "FROM a:1\nENV a=\\\n b c\n", &["DL1000 3:5 error"]),
    ("", "FROM a:1\nFROM ${b\\\nRUN c\n", &[]),
    ("", "FROM a:1\nWORKDIR a\\\n /b\n", &["DL3000 2:1 error"]),
    (
        "",
        "FROM a:1\nRUN a \\\n\n  && sudo b\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN a \\\n# sudo c\n  && sudo b\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nCOPY a b \\\n#x",
        &["DL3021 2:1 error", "DL3045 2:1 warning"],
    ),
    ("", "FROM a:1\nENV a=b \\\n#x", &["DL1000 3:3 error"]),
    (
        "",
        "FROM a:1\nENTRYPOINT [\"a\"] \\\n#x",
        &["DL1000 3:1 error"],
    ),
];

const ESCAPES: &[Case] = &[
    (
        "",
        "# escape=`\nFROM a:1\nRUN b `\n && sudo c\n",
        &["DL3004 3:1 error"],
    ),
    ("", "# escape=`\nFROM a:1\nRUN b \\\n", &[]),
    ("", "# escape=ab\nFROM a:1\n", &["DL1000 1:11 error"]),
    (
        "",
        "# syntax=a\n# escape=`\nFROM a:1\nWORKDIR C:\\\nRUN sudo b\n",
        &["DL3004 5:1 error"],
    ),
    ("", "FROM a:1\nCMD [\"a\\\\\"]\n", &["DL3025 2:1 warning"]),
    (
        "",
        "FROM a:1\nCMD [\"a\\\\\", \"b\"]\n",
        &["DL3025 2:1 warning"],
    ),
    ("", "FROM a:1\nENV a=\"b\\\"c\" d=e\\ f\n", &[]),
    ("", "FROM a:1\nENV a=\"b\n", &["DL1000 2:9 error"]),
    ("", "FROM a:1\nENV a='b' c\n", &["DL1000 2:12 error"]),
    ("", "FROM a:1\nLABEL \"a b\"=c\n", &["DL3048 2:1 style"]),
];

const WHITE_SPACE: &[Case] = &[
    ("", "\u{feff}FROM a:1\nRUN sudo b\n", &["DL3004 2:1 error"]),
    ("", "\rFROM a:1\n", &[]),
    ("", "FROM a:1\n\rRUN b\n", &["DL1000 2:1 error"]),
    (
        "",
        "FROM a:1\r\nRUN a \\\r\n  && sudo b\r\n",
        &["DL3004 2:1 error"],
    ),
    ("", "FROM a:1\nRUN sudo a\r", &[]),
    ("", "FROM a:1\n\tRUN sudo\u{a0}a\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN\tsudo a\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\n \t RUN\n", &["DL1000 2:13 error"]),
    ("", "\u{a0}FROM a:1\n", &["DL1000 1:1 error"]),
    ("", "\n\n  FROM a:1\n\n\n  USER b\n", &["DL3066 6:1 info"]),
    ("", "FROM a:1\nFROM\tb:1\tx\n", &["DL1000 2:17 error"]),
    ("", "\r\n", &[]),
    ("", "", &[]),
    ("", "# only\n", &[]),
];

const HEREDOCS: &[Case] = &[
    ("", "FROM a:1\nRUN <<E\nsudo a\nE\n", &["DL3004 2:1 error"]),
    (
        "",
        "FROM a:1\nRUN <<-E\n\tsudo a\n\tE\n",
        &["DL1000 3:9 error"],
    ),
    ("", "FROM a:1\nRUN <<E sudo a\nE\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN <<E | sudo a\nb\nE\n", &[]),
    ("", "FROM a:1\nRUN <<E > b sudo a\nc\nE\n", &[]),
    ("", "FROM a:1\nRUN cat <<E && sudo a\nb\nE\n", &[]),
    (
        "",
        "FROM a:1\nRUN cat <<\"E F\" > b\nE F\nRUN sudo c\n",
        &["DL3004 4:1 error", "DL3059 4:1 info"],
    ),
    (
        "",
        "FROM a:1\nRUN a << b\nRUN sudo c\n",
        &["DL3004 3:1 error", "DL3059 3:1 info"],
    ),
    (
        "",
        "FROM a:1\nRUN a <<\nb\n\nRUN sudo c\n",
        &["DL3004 5:1 error", "DL3059 5:1 info"],
    ),
    (
        "",
        "FROM a:1\nRUN <<E\n#!/usr/bin/python\nsudo a\nE\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN cat <<E\nRUN sudo a\n",
        &["DL3004 3:1 error", "DL3059 3:1 info"],
    ),
    (
        "",
        "FROM a:1\nRUN a <<<b\nRUN sudo c\n",
        &["DL3004 3:1 error", "DL3059 3:1 info"],
    ),
    ("", "FROM a:1\nCOPY <<E /a\nb\nE\n", &[]),
    (
        "",
        "FROM a:1\nCOPY <<E <<F /a\nb\nE\nc\nF\n",
        &["DL3021 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN a \"<<E\"\nRUN sudo b\n",
        &["DL3004 3:1 error", "DL3059 3:1 info"],
    ),
];

const SHELL_SYNTAX: &[Case] = &[
    ("", "FROM a:1\nRUN coproc sudo ls\n", &["DL3004 2:1 error"]),
    (
        "",
        "FROM a:1\nRUN coproc NAME { cd /x; }\n",
        &["DL3003 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN coproc NAME sudo ls\n", &[]),
    (
        "",
        "FROM a:1\nRUN echo $((cd /x; ls))\n",
        &["DL3003 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN x=$((sudo ls))\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN ((sudo a && b))\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN ((sudo - ls))\n", &[]),
    (
        "",
        "FROM a:1\nRUN echo $((sudo + a[1 + $b]++, ~c ? -1 : \"d\"))\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nRUN if a; then sudo b; fi\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN while a; do sudo b; done\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN for a in b c; do sudo $a; done\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN case $a in b) sudo c;; esac\n",
        &["DL3004 2:1 error"],
    ),
    ("", "FROM a:1\nRUN a() { sudo b; }\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN (cd /a; b)\n", &["DL3003 2:1 warning"]),
    ("", "FROM a:1\nRUN { sudo a; }\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN echo $(sudo a)\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN echo `sudo a`\n", &["DL3004 2:1 error"]),
    (
        "",
        "FROM a:1\nRUN echo \"$(sudo a)\"\n",
        &["DL3004 2:1 error"],
    ),
    ("", "FROM a:1\nRUN echo \"sudo a\"\n", &[]),
    ("", "FROM a:1\nRUN echo 'a; sudo b'\n", &[]),
    ("", "FROM a:1\nRUN a=1 sudo b\n", &["DL3004 2:1 error"]),
    (
        "",
        "FROM a:1\nRUN a > b 2>&1; sudo c\n",
        &["DL3004 2:1 error"],
    ),
    ("", "FROM a:1\nRUN sudo a; \"\n", &[]),
    ("", "FROM a:1\nRUN sudo a; (b\n", &[]),
    ("", "FROM a:1\nRUN sudo a; b(\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN sudo a; b()\n", &[]),
    (
        "",
        "FROM a:1\nRUN sudo a; { b; } c\n",
        &["DL3004 2:1 error"],
    ),
    ("", "FROM a:1\nRUN sudo a; { b; } \"\n", &[]),
    (
        "",
        "FROM a:1\nRUN sudo a; [ b ] \"\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN [[ a =~ (b|c) ]] && sudo d\n",
        &["DL3004 2:1 error"],
    ),
    ("", "FROM a:1\nRUN a \\; sudo b\n", &[]),
    ("", "FROM a:1\nRUN a # ; sudo b\n", &[]),
    ("", "FROM a:1\nRUN a#b; sudo c\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN ! sudo a\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN time sudo a\n", &["DL3004 2:1 error"]),
    (
        "",
        "FROM a:1\nRUN a |& sudo b\n",
        &["DL3004 2:1 error", "DL4006 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN sudo a &>&b\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN a & sudo b\n", &["DL3004 2:1 error"]),
    (
        "",
        "FROM a:1\nRUN ((a = 1)); sudo b\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN a \"${b:-\"$(sudo c)\"}\"\n",
        &["DL3004 2:1 error"],
    ),
    ("", "FROM a:1\nRUN $(echo sudo) a\n", &[]),
    ("", "FROM a:1\nRUN s\"ud\"o a\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN \\sudo a\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN exec sudo a\n", &["DL3004 2:1 error"]),
    ("", "FROM a:1\nRUN env sudo a\n", &[]),
    (
        "",
        "FROM a:1\nRUN echo ${ sudo a; }\n",
        &["DL3004 2:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN echo \"${ a | b; }\"\n",
        &["DL4006 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN sudo ${ a}\n", &[]),
    (
        "",
        "FROM a:1\nRUN [\\\na ]; sudo b\n",
        &["DL3004 2:1 error"],
    ),
];

const SHELLS: &[Case] = &[
    (
        "",
        "FROM a:1\nSHELL [\"/bin/bash\", \"-c\"]\nRUN a | b\n",
        &["DL4006 3:1 warning"],
    ),
    (
        "",
        "FROM a:1\nSHELL [\"/bin/bash\", \"-o\", \"pipefail\", \"-c\"]\nRUN a | b\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nSHELL [\"/bin/bash\", \"-euo\", \"pipefail\", \"-c\"]\nRUN a | b\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nSHELL [\"/bin/sh\", \"-o\", \"pipefail\", \"-c\"]\nRUN a | b\n",
        &["DL4006 3:1 warning"],
    ),
    (
        "",
        "FROM a:1\nSHELL [\"/usr/bin/env\", \"pwsh\"]\nRUN a | b\n",
        &["DL4006 3:1 warning"],
    ),
    (
        "",
        "FROM a:1\nSHELL [\"powershell\", \"-Command\"]\nRUN a | b\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nSHELL [\"cmd\", \"/S\", \"/C\"]\nRUN a | b\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nSHELL [\"/bin/zsh\", \"-o\", \"pipefail\", \"-c\"]\nRUN a | b\n",
        &[],
    ),
    (
        "",
        "FROM a:1\n# hadolint shell=pwsh\nRUN a | b\n",
        &["DL4006 3:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN set -o pipefail && a | b\n",
        &["DL4006 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN a | b\nRUN set -o pipefail; c | d\n",
        &["DL4006 2:1 warning", "DL4006 3:1 warning"],
    ),
];

const NO_FROM: &[Case] = &[
    ("", "USER a\n", &["DL3061 1:1 error", "DL3066 1:1 info"]),
    ("", "USER root\n", &["DL3061 1:1 error", "DL3066 1:1 info"]),
    ("", "RUN apt-get update\nFROM a:1\n", &["DL3061 1:1 error"]),
    (
        "",
        "COPY a.tar.gz .\nRUN tar -xf a.tar.gz\nFROM a:1\n",
        &["DL3045 1:1 warning", "DL3061 1:1 error", "DL3061 2:1 error"],
    ),
    ("", "ARG a\nARG b\n", &[]),
    ("", "CMD a\n", &["DL3025 1:1 warning", "DL3061 1:1 error"]),
];

const DURATIONS_AND_PORTS: &[Case] = &[
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=soon CMD [\"a\"]\n",
        &["DL1000 2:24 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=5 CMD [\"a\"]\n",
        &["DL1000 2:25 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=5.s CMD [\"a\"]\n",
        &["DL1000 2:25 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=5.5s CMD [\"a\"]\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=5e1s CMD [\"a\"]\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=5es CMD [\"a\"]\n",
        &["DL1000 2:25 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=.5s CMD [\"a\"]\n",
        &["DL1000 2:24 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --interval=5ms CMD [\"a\"]\n",
        &["DL1000 2:26 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --retries=x CMD [\"a\"]\n",
        &["DL1000 2:23 error"],
    ),
    ("", "FROM a:1\nHEALTHCHECK --\n", &["DL1000 2:15 error"]),
    (
        "",
        "FROM a:1\nHEALTHCHECK --a=b CMD [\"a\"]\n",
        &["DL1000 2:19 error"],
    ),
    ("", "FROM a:1\nHEALTHCHECK none\n", &["DL1000 2:13 error"]),
    ("", "FROM a:1\nEXPOSE \n", &[]),
    ("", "FROM a:1\nEXPOSE 80-90/tcp\n", &[]),
    ("", "FROM a:1\nEXPOSE 80-90/x\n", &["DL1000 2:13 error"]),
    ("", "FROM a:1\nEXPOSE 80/sctp\n", &["DL1000 2:11 error"]),
    ("", "FROM a:1\nEXPOSE $a/x\n", &[]),
    ("", "FROM a:1\nEXPOSE $a-$b/x\n", &["DL1000 2:13 error"]),
    ("", "FROM a:1\nEXPOSE 80:80\n", &["DL1000 2:10 error"]),
    ("", "FROM a:1\nEXPOSE $\n", &["DL1000 2:8 error"]),
    ("", "FROM a:1\nEXPOSE 70000\n", &["DL3011 2:1 error"]),
    ("", "FROM a:1\nEXPOSE 1-$a\n", &[]),
];

const PRAGMAS: &[Case] = &[
    ("", "# hadolint ignore=DL3006\nFROM a\n", &[]),
    (
        "",
        "# hadolint ignore=DL3006,DL3066\nFROM a\nUSER b\n",
        &["DL3066 3:1 info"],
    ),
    ("", "# hadolint global ignore=DL3006\nFROM a\nFROM b\n", &[]),
    (
        "",
        "# hadolint ignore=DL3006\n\nFROM a\n",
        &["DL3006 3:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN a \\\n# hadolint ignore=DL3004\n && sudo b\n",
        &["DL3004 2:1 error"],
    ),
    ("", "#hadolint ignore = DL3006\nFROM a\n", &[]),
    (
        "",
        "# hadolint ignore=DL1000\nFROM\n",
        &["DL1000 2:5 error"],
    ),
];

const COPIES: &[Case] = &[
    ("", "FROM a:1\nCOPY --from=0 /b /c\n", &[]),
    (
        "",
        "FROM a:1\nCOPY --from=1 /b /c\n",
        &["DL3022 2:1 warning"],
    ),
    ("", "FROM a:1\nADD -- a /b\n", &["DL1000 2:5 error"]),
    ("", "FROM a:1\nADD --a b /c\n", &["DL1000 2:5 error"]),
    ("", "FROM a:1\nCOPY -- a /b/\n", &[]),
    ("", "FROM a:1\nCOPY --a=b c /d\n", &["DL1000 2:12 error"]),
    ("", "FROM a:1\nCOPY --link=no a /b\n", &["DL3021 2:1 error"]),
    ("", "FROM a:1\nADD --checksum a /b\n", &["DL1000 2:5 error"]),
    ("", "FROM a:1\nCOPY [\"a\nb\", \"/c\"]\n", &[]),
    ("", "FROM a:1\nCOPY <<E\n /a\nb\nE\n", &[]),
    ("", "FROM a:1\nCOPY <<E\nRUN a\n", &["DL1000 4:1 error"]),
    ("", "FROM a:1\nCOPY a\n", &["DL1000 2:7 error"]),
    (
        "",
        "FROM a:1\nRUN --mount=type=cache,target=\"/a, b\" c\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nRUN --mount=type=cache,target=\"/a c\n",
        &["DL1000 3:1 error"],
    ),
    (
        "",
        "FROM a:1\nRUN --mount=type=cache c\n",
        &["DL1000 2:23 error"],
    ),
    (
        "",
        "FROM a:1\nRUN --mount=type=tmpfs,target=/a,uid=1 c\n",
        &["DL1000 2:39 error"],
    ),
];

const PACKAGES: &[Case] = &[
    (
        "",
        "FROM a:1\nRUN apt-get -y install a\n",
        &["DL3008 2:1 warning", "DL3015 2:1 info"],
    ),
    (
        "",
        "FROM a:1\nRUN apt-get install -y a=$b\n",
        &["DL3015 2:1 info"],
    ),
    (
        "",
        "FROM a:1\nRUN apt-get install -qy a\n",
        &["DL3008 2:1 warning", "DL3015 2:1 info"],
    ),
    (
        "",
        "FROM a:1\nRUN apt-get install --yes --no-install-recommends a=1 && apt-get clean\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nRUN apt-get update; apt-get install -y --no-install-recommends a=1; rm -r /var/lib/apt/lists\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nRUN pip3 install -r a\n",
        &["DL3042 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN pip install --r a\n",
        &["DL3013 2:1 warning", "DL3042 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN pip install -U pip\n",
        &["DL3013 2:1 warning", "DL3042 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN pip install git+https://example.com/a\n",
        &["DL3013 2:1 warning", "DL3042 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN python3 -m pip install a\n",
        &["DL3013 2:1 warning", "DL3042 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN pip install --no-cache-dir a==1 && b\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nRUN pip install \"a>=1\"\n",
        &["DL3042 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN npm install -g a\n",
        &["DL3016 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN npm install --save a@latest\n", &[]),
    ("", "FROM a:1\nRUN npm i a\n", &[]),
    (
        "",
        "FROM a:1\nRUN npm install https://example.com/a.tgz\n",
        &[],
    ),
    ("", "FROM a:1\nRUN gem install a -v 1\n", &[]),
    (
        "",
        "FROM a:1\nRUN apk --no-cache add a\n",
        &["DL3018 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN apk add --no-cache a~=1\n", &[]),
    (
        "",
        "FROM a:1\nRUN yum -y install a\n",
        &["DL3032 2:1 warning", "DL3033 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nRUN dnf install -y https://example.com/a\n",
        &["DL3040 2:1 warning", "DL3041 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN go get a\n", &["DL3062 2:1 warning"]),
    (
        "",
        "FROM a:1\nRUN go install a@latest\n",
        &["DL3062 2:1 warning"],
    ),
    ("", "FROM a:1\nRUN go tool a\n", &[]),
    ("", "FROM a:1\nRUN yarn add a\n", &[]),
];

const CONFIGURATIONS: &[Case] = &[
    ("ignored: [DL3006]\n", "FROM a\n", &[]),
    (
        "override:\n  error: [DL3006]\n",
        "FROM a\n",
        &["DL3006 1:1 error"],
    ),
    (
        "override:\n  style: [DL3006]\n  error: [DL3066]\n",
        "FROM a\nUSER b\n",
        &["DL3006 1:1 style", "DL3066 2:1 error"],
    ),
    (
        "disable-ignore-pragma: true\n",
        "# hadolint ignore=DL3006\nFROM a\n",
        &["DL3006 2:1 warning"],
    ),
    (
        "trustedRegistries: [docker.io]\n",
        "FROM a:1\nFROM example.com/b:1\n",
        &["DL3026 2:1 error"],
    ),
    (
        "label-schema: {a: text}\n",
        "FROM a:1\n",
        &["DL3049 1:1 info"],
    ),
    (
        "label-schema: {a: text}\nstrict-labels: true\n",
        "FROM a:1\nLABEL b=c\n",
        &["DL3049 1:1 info", "DL3050 2:1 info"],
    ),
    ("ignored: [DL1000]\n", "FROM\n", &["DL1000 1:5 error"]),
    (
        "override:\n  warning: [DL1000]\n",
        "FROM\n",
        &["DL1000 1:5 error"],
    ),
];

const FORMS: &[Case] = &[
    (
        "",
        "FROM a:1\nCOPY a /b\nFROM b:1\nCOPY --from=1password/op /a /b\n",
        &[],
    ),
    (
        "",
        "FROM a:1\nCOPY --from=1password/op /a /b\n",
        &["DL3022 2:1 warning"],
    ),
    ("", "FROM a:1\nADD --x a /b\n", &["DL1000 2:5 error"]),
    (
        "",
        "FROM a:1\nADD --chown=q --x a /b\n",
        &["DL1000 2:15 error"],
    ),
    ("", "FROM a:1\nADD --linkx a /b\n", &["DL3020 2:1 error"]),
    ("", "FROM a:1\nADD --link=yes a /b\n", &["DL3020 2:1 error"]),
    ("", "FROM a:1\nADD --link--x a /b\n", &["DL1000 2:11 error"]),
    ("", "FROM a:1\nADD -x /b\n", &["DL3020 2:1 error"]),
    ("", "FROM a:1\nADD --=x a /b\n", &["DL1000 2:5 error"]),
    ("", "FROM a:1\nCOPY --x /b\n", &[]),
    ("", "FROM a:1\nCOPY --x= a /b\n", &["DL1000 2:11 error"]),
    (
        "",
        "FROM a:1\nCOPY --chown= --link a /b\n",
        &["DL1000 2:22 error"],
    ),
    (
        "",
        "FROM a:1\nCOPY --foo=1 --link=x a /b\n",
        &["DL1000 2:20 error"],
    ),
    (
        "",
        "FROM a:1\nCOPY --link --link=x /b\n",
        &["DL1000 2:19 error"],
    ),
    (
        "",
        "FROM a:1\nCOPY --link\\\n/a /b\n",
        &["DL1000 3:1 error"],
    ),
    ("", "FROM a:1\nCOPY --from=0 a /b\n", &[]),
    (
        "",
        "FROM a:1\nCOPY --from=1 a /b\n",
        &["DL3022 2:1 warning"],
    ),
    (
        "",
        "FROM a:1\nCOPY a /b\nFROM b:1\nCOPY --from=1 a /b\n",
        &[],
    ),
    (
        "",
        "COPY --from=0 a /b\n",
        &["DL3022 1:1 warning", "DL3061 1:1 error"],
    ),
    (
        "",
        "FROM a:1\nFROM --platform=x --chown=q a\n",
        &["DL1000 2:19 error"],
    ),
    (
        "",
        "FROM a:1\nHEALTHCHECK --x\\\n a b\n",
        &["DL1000 3:3 error"],
    ),
    ("", "FROM a:1\nEXPOSE 80 \\ 81\n", &["DL1000 2:13 error"]),
    ("", "FROM a:1\nCMD [\"a\"]\\ b\n", &["DL1000 2:12 error"]),
    ("", "FROM a:1\nCOPY <<E\na b c\n", &["DL1000 4:1 error"]),
    (
        "",
        "FROM a:1\nENV A=1 B=$A\\\n  C=2\n",
        &["DL3044 2:1 error"],
    ),
    ("", "FROM a:1\nENV A=1 B=$A\\\nC=2\n", &[]),
    ("", "FROM a:1\nENV A=1 B=x\\\n  C=2 D=$C\n", &[]),
    ("", "FROM a:1\nENV A=${x} =b\n", &["DL3044 2:1 error"]),
    ("", "# escape=`\nFROM a:1\nCMD [\"C:\\\", \"x\"]\n", &[]),
    ("", "# escape=`\nFROM a:1\nCMD [\"C:\\\\\", \"x\"]\n", &[]),
    (
        "",
        "# escape=`\nFROM a:1\nCMD [\"a\\\"b\"]\n",
        &["DL3025 3:1 warning"],
    ),
    ("", "# escape=`\nFROM a:1\nCMD [\"a`\"b\"]\n", &[]),
    ("trustedRegistries:\n  - a/b.c\n", "FROM a/b.c/d:1\n", &[]),
    ("trustedRegistries:\n  - a.b.c\n", "FROM a.b.c/d:1\n", &[]),
    ("trustedRegistries:\n  - a.b:5\n", "FROM a.b:5/c:1\n", &[]),
    (
        "trustedRegistries:\n  - b.c\n",
        "FROM a/b.c/d:1\n",
        &["DL3026 1:1 error"],
    ),
    ("trustedRegistries:\n  - docker.io\n", "FROM a./b:1\n", &[]),
    (
        "trustedRegistries:\n  - docker.io\n",
        "FROM a:5000/b\n",
        &[],
    ),
    (
        "trustedRegistries:\n  - localhost\n",
        "FROM localhost/a:1\n",
        &["DL3026 1:1 error"],
    ),
];

const RICH: &str = r#"# syntax=docker/dockerfile:1
# escape=\
ARG VERSION=12
FROM --platform=$BUILDPLATFORM example.com:5000/a/b:${VERSION:-12}@sha256:0a AS build
# hadolint global ignore=DL3059
SHELL ["/bin/bash", "-o", "pipefail", "-c"]
ENV A="b \" c" D='e' F=g\ h \
    I=$VERSION
LABEL one.two="three" \
  # inside
  "four five"=six
HEALTHCHECK --interval=5m --retries=3 CMD ["curl", "-f", "\u0041"]
# hadolint ignore=DL3008,DL3015
RUN --mount=type=cache,target=/var/cache/apt,sharing=locked --network=none \
    apt-get update \
 && if [ -f "$A" ]; then echo "${B:-$(cat < /c | sort)}"; fi; \
    for x in `ls`; do case $x in (a|b) c;; *) { d; } ;; esac; done
RUN <<-"END" bash
	#!/bin/bash
	pip install a==1 'b
	c' $((1 + 2))
END
COPY --from=build --chown=1:1 ["/a b", "/c/"]
COPY <<ONE <<TWO /d/
one
ONE
two
TWO
EXPOSE 80 90-91/udp $PORT
ONBUILD RUN a() { b || ! c; } > /d 2>&1; a
FROM scratch
USER é:漢
CMD exec "$0" \
"#;

fn rendered(findings: &[Finding]) -> Vec<String> {
    let mut lines: Vec<(usize, usize, String)> = findings
        .iter()
        .map(|finding| {
            let level = match finding.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Info => "info",
                Severity::Style => "style",
            };
            let text = format!(
                "{} {}:{} {level}",
                finding.rule, finding.line, finding.column
            );
            (finding.line, finding.column, text)
        })
        .collect();
    lines.sort();
    lines.dedup();
    lines.into_iter().map(|(_, _, text)| text).collect()
}

fn findings(config: &str, source: &str) -> Vec<String> {
    let config = Config::parse(config).unwrap();
    let analysis = analyse(source, &config);
    let issues = vec![Vec::new(); analysis.scripts().len()];
    let checked = analysis.finish(&issues);
    let mut lines = rendered(&checked.findings);
    lines.extend(checked.unchecked.iter().map(ToString::to_string));
    lines
}

fn check(cases: &[Case]) {
    let different: Vec<String> = cases
        .iter()
        .filter_map(|(config, source, expected)| {
            let found = findings(config, source);
            (found != *expected).then(|| {
                format!("{config:?} {source:?}\n  found {found:?}\n  expected {expected:?}")
            })
        })
        .collect();
    assert!(different.is_empty(), "{}", different.join("\n"));
}

#[cfg(unix)]
fn work_of(work: impl FnOnce()) -> Duration {
    let clock = nix::time::ClockId::CLOCK_THREAD_CPUTIME_ID;
    let start = clock.now().unwrap();
    work();
    Duration::from(clock.now().unwrap() - start)
}

#[cfg(not(unix))]
fn work_of(work: impl FnOnce()) -> Duration {
    let start = Instant::now();
    work();
    start.elapsed()
}

fn soon(source: &str) {
    let work = work_of(|| drop(findings("", source)));
    let shown: String = source.chars().take(40).collect();
    assert!(work < Duration::from_secs(5), "{shown:?} took {work:?}");
}

fn quickly(count: usize, source: impl Fn(usize) -> String) {
    let shown: String = source(count).chars().take(40).collect();
    growth::in_a_straight_line(&shown, count, source, |source| drop(findings("", source)));
}

#[test]
fn every_rule_reports_its_failing_case() {
    check(FAILING);
}

#[test]
fn no_rule_reports_its_clean_case() {
    check(CLEAN);
}

#[test]
fn continuations_inside_words_match() {
    check(CONTINUATION_IN_WORDS);
}

#[test]
fn escapes_match() {
    check(ESCAPES);
}

#[test]
fn white_space_matches() {
    check(WHITE_SPACE);
}

#[test]
fn heredocs_match() {
    check(HEREDOCS);
}

#[test]
fn commands_inside_shell_syntax_are_found() {
    check(SHELL_SYNTAX);
}

#[test]
fn the_shell_decides_about_pipefail() {
    check(SHELLS);
}

#[test]
fn files_without_from_match() {
    check(NO_FROM);
}

#[test]
fn durations_and_ports_match() {
    check(DURATIONS_AND_PORTS);
}

#[test]
fn pragmas_match() {
    check(PRAGMAS);
}

#[test]
fn copies_and_mounts_match() {
    check(COPIES);
}

#[test]
fn flags_registries_and_joined_values_match() {
    check(FORMS);
}

#[test]
fn package_commands_match() {
    check(PACKAGES);
}

#[test]
fn configurations_match() {
    check(CONFIGURATIONS);
}

#[test]
fn every_truncation_of_a_rich_file_is_read() {
    let whole = findings("", RICH);
    assert!(
        !whole.iter().any(|line| line.starts_with("DL1000")),
        "{whole:?}"
    );
    for (end, _) in RICH.char_indices() {
        let _ = findings("", &RICH[..end]);
        let _ = findings("", &RICH[end..]);
    }
}

#[test]
fn every_removed_character_and_line_is_read() {
    for (start, character) in RICH.char_indices() {
        let rest = &RICH[start + character.len_utf8()..];
        let _ = findings("", &[&RICH[..start], rest].concat());
        let _ = findings("", &[&RICH[..start], "\\\n", &RICH[start..]].concat());
    }
}

#[test]
fn deep_nesting_is_read_quickly() {
    const DEPTH: usize = 20_000;
    let pairs = [
        ("(", ")"),
        ("{ ", "; }"),
        ("$(", ")"),
        ("\"$(", ")\""),
        ("${a:-", "}"),
        ("\"${a:-", "}\""),
        ("$((", "))"),
        ("((", "))"),
        ("`", "`"),
        ("if ", "; then b; fi"),
        ("while ", "; do b; done"),
        ("case a in b) ", ";; esac"),
        ("a() { ", "; }"),
        ("! ", ""),
        ("time ", ""),
        ("a <(", ")"),
        ("[ ", " ]"),
        ("[[ ( ", " ) ]]"),
        ("cat <<A;", ""),
        ("a | ", ""),
        ("command ", ""),
    ];
    for (open, close) in pairs {
        quickly(DEPTH, |depth| {
            let (opened, closed) = (open.repeat(depth), close.repeat(depth));
            format!("FROM a:1\nRUN {opened}b{closed}\n")
        });
        quickly(DEPTH, |depth| {
            format!("FROM a:1\nRUN {}", open.repeat(depth))
        });
    }
    quickly(DEPTH, |depth| {
        format!("FROM a:1\n{}RUN b\n", "ONBUILD ".repeat(depth))
    });
    quickly(DEPTH, |depth| {
        format!("FROM a:1\nCMD {}\n", "[".repeat(depth))
    });
}

fn nested(depth: usize, open: &str, close: &str) -> String {
    (0..depth).fold(String::from("$(sudo b)"), |inner, level| {
        let name = format!("A{level}");
        format!(
            "{}{inner}{}",
            open.replace('A', &name),
            close.replace('A', &name)
        )
    })
}

#[test]
fn dots_inside_variables_name_no_registry() {
    for name in [
        "${A:-b.io/c}",
        "${A.x}/b",
        "${A:-b.io}/c",
        "\"${A:-b.io/c}\"",
        "${A:-${B:-b.io}/c}",
    ] {
        assert!(findings("", &format!("FROM {name}\n")).is_empty(), "{name}");
    }
    for name in ["$A.io/b", "${A}.io/c", "a${B:-d.io/c}"] {
        assert_eq!(
            findings("", &format!("FROM {name}\n")),
            ["DL3006 1:1 warning"],
            "{name}"
        );
    }
}

#[test]
fn commands_that_look_like_something_else_are_read_once() {
    let pairs = [
        ("a[$(", ")"),
        ("a[$(", ")]"),
        ("export a[$(", ")"),
        ("export a=$(export b=", ")"),
        ("a $(a ", ")"),
        ("a <(a ", ")"),
        ("echo $(($(cat <<A\n", "\nA\n) ) )"),
        ("(($(cat <<A\n", "\nA\n) ) )"),
        ("echo $(( $(", ") ) )"),
        ("((", ") )"),
    ];
    for (open, close) in pairs {
        for depth in [1, 6, 9] {
            let text = format!("FROM a:1\nRUN <<EOF\n{}\nEOF\n", nested(depth, open, close));
            soon(&text);
            assert_eq!(findings("", &text), ["DL3004 2:1 error"], "{text}");
        }
        for depth in (10..60).chain([400]) {
            soon(&format!(
                "FROM a:1\nRUN <<EOF\n{}\nEOF\n",
                nested(depth, open, close)
            ));
        }
    }
}

#[test]
fn commands_too_deep_to_read_are_reported() {
    let text = format!("FROM a:1\nRUN {}b{}\n", "$(".repeat(200), ")".repeat(200));
    let wanted = "the commands of 1 RUN take too much work to read, the first at line 2";
    for ignored in ["", "ignored: [DL1000]\n"] {
        assert_eq!(findings(ignored, &text), [wanted]);
    }
}

#[test]
fn long_inputs_are_read_quickly() {
    const COUNT: usize = 50_000;
    let units = [
        ("RUN ", "a "),
        ("RUN ", "a;"),
        ("RUN a", "\\\n"),
        ("RUN a", " \\\n # b\n"),
        ("RUN a ", "\\"),
        ("RUN a", " <<b"),
        ("RUN a", " <<"),
        ("RUN a ", "\"b\" "),
        ("RUN a ", "'"),
        ("RUN a=", "$b"),
        ("ENV a=b", " c=$a"),
        ("ENV a=b", " c=\"\\\""),
        ("LABEL a=b", " c=d"),
        ("COPY a", " b"),
        ("COPY <<A", " <<A"),
        ("CMD [\"a\"", ", \"b\""),
        ("EXPOSE 80", " 80"),
        ("FROM ", "${a"),
        ("FROM ", "a/"),
        ("USER ", "$a"),
        ("", "\n"),
        ("", "#\n"),
        ("", "# hadolint ignore=DL3000\n"),
        ("", "WORKDIR a\n"),
        ("RUN --mount=type=cache,target=/a", ",id=b"),
        ("HEALTHCHECK", " --retries=1"),
    ];
    for (start, unit) in units {
        quickly(COUNT, |count| {
            format!("FROM a:1\n{start}{}", unit.repeat(count))
        });
    }
}

#[test]
fn many_instructions_are_read_quickly() {
    const COUNT: usize = 3_000;
    for unit in [
        "FROM a:1 AS b\n",
        "FROM b\nCOPY --from=b a /c\n",
        "RUN a | b\n",
        "RUN apt-get install -y a=$b\n",
        "ENV A=b\n",
        "ARG a\nRUN $a\n",
        "COPY a.tar.gz /b/\nRUN tar -xf /b/a.tar.gz\n",
        "RUN a <<b\n",
        "RUN <<b\na\nb\n",
        "ENTRYPOINT [\"a\"]\nCMD [\"b\"]\n",
    ] {
        quickly(COUNT, |count| format!("FROM a:1\n{}", unit.repeat(count)));
    }
}

#[test]
fn many_stages_and_variables_do_not_multiply() {
    use std::fmt::Write as _;
    const STAGES: usize = 16_000;
    let stages = |count: usize| {
        let mut stages = String::from("FROM a:1 AS s0\n");
        for index in 0..count {
            writeln!(
                stages,
                "ENV abcdef{index}=1\nFROM s{index} AS s{}",
                index + 1
            )
            .unwrap();
        }
        writeln!(stages, "RUN sudo $abcdef0 $abcdef{} $other", count - 1).unwrap();
        (count, stages)
    };
    growth::in_a_straight_line("stages", STAGES, stages, |(count, stages)| {
        let found = analyse(stages, &Config::default());
        let script = &found.scripts()[0].text;
        for index in [0, count - 1] {
            assert!(script.contains(&format!("export abcdef{index}=1\n")));
        }
        assert!(*count < STAGES || !script.contains("export abcdef5=1\n"));
    });
    let runs = |count: usize| {
        let mut runs = String::from("FROM a:1\n");
        for index in 0..count {
            writeln!(runs, "ENV abcdef{index}=1\nRUN echo $abcdef{index}").unwrap();
        }
        (count, runs)
    };
    growth::in_a_straight_line("runs", 8_000, runs, |(count, runs)| {
        let found = analyse(runs, &Config::default());
        let bytes: usize = found.scripts().iter().map(|script| script.text.len()).sum();
        assert!(bytes < 4 << 20, "{bytes}");
        assert_eq!(found.scripts().len(), *count);
    });
}

#[test]
fn a_test_before_commands_too_deep_to_read_is_no_excuse() {
    let deep = nested(70, "$(", ")");
    let source = format!("FROM a:1\nRUN [ a ] > {deep} && sudo ls\n");
    let found = findings("", &source);
    assert!(
        found
            .iter()
            .any(|finding| finding.contains("too much work to read, the first at line 2")),
        "{found:?}"
    );
}

#[test]
fn a_dollar_before_a_quote_in_a_text_opens_no_quote() {
    for command in [
        r#"sed -i "s/foo/^a$'/" /etc/x && sudo ls"#,
        r#"sh -c "grep '^x$' y" && sudo ls"#,
        r#"echo "PS1='\u$'" >> f && sudo ls"#,
        r#"echo `echo "a$'"`; sudo ls"#,
        r#"echo ${a:-"$'"} && sudo ls"#,
        r"echo $'it\'s' && sudo ls",
        "<<EOF\ncat > x <<CONF\nlocation ~ '\\.php$' { }\nCONF\nsudo ls\nEOF",
    ] {
        let found = findings("", &format!("FROM a:1\nRUN {command}\n"));
        assert!(
            found.iter().any(|finding| finding.starts_with("DL3004")),
            "{command}: {found:?}"
        );
    }
}

#[test]
fn commands_of_coprocesses_and_tests_are_found() {
    for command in [
        "coproc x while true; do sudo ls; done",
        "coproc x if a; then sudo ls; fi",
        "coproc x case a in a) sudo ls;; esac",
        "coproc x function f { sudo ls; }",
        "coproc x f() { sudo ls; }",
        "coproc x-y { sudo ls; }",
        "coproc \"x y\" { sudo ls; }",
        "coproc time sudo ls",
        "time ! sudo ls",
        "time -p ! { sudo ls; }",
        "coproc a=1 sudo ls",
        "coproc time -p sudo ls",
        "coproc $x ( sudo ls )",
        "coproc { sudo ls; }",
        "coproc sudo ls",
        "coproc sudo [ ls ]",
        "coproc sudo $((1+2))",
        "coproc sudo $(ls)",
        "coproc sudo @(a|b)",
        "[[ $a < <(sudo ls) ]]",
        "[ $a = <(sudo ls) ]",
        "[[ a > >(sudo ls) ]]",
    ] {
        let found = findings("", &format!("FROM a:1\nRUN {command}\n"));
        assert!(
            found.iter().any(|finding| finding.starts_with("DL3004")),
            "{command}: {found:?}"
        );
    }
}

#[test]
fn many_braces_are_read_quickly() {
    quickly(250_000, |count| {
        format!("FROM a:1\nRUN echo {}\n", "{".repeat(count))
    });
    quickly(100_000, |count| {
        let braces = format!("a[$(echo {})]", "{".repeat(count));
        let braces = nested(28, "a[$(", ")]=1").replace("a[$()]", &braces);
        format!("FROM a:1\nRUN {braces}\n")
    });
}

#[test]
fn a_shell_named_after_the_heredoc_word_reads_the_script() {
    let source =
        |shell: &str, run: &str| format!("FROM a:1\n{shell}RUN <<EOF {run}\necho a\nEOF\n");
    for (shell, run, expected) in [
        ("", "bash", "bash"),
        ("", "/usr/local/bin/bash", "bash"),
        ("", "ksh", "ksh"),
        ("", "bash -e", "sh"),
        ("", "\n\nbash", "bash"),
        ("SHELL [\"/bin/bash\", \"-c\"]\n", "sh", "sh"),
        ("SHELL [\"/bin/bash\", \"-c\"]\n", "cat", "bash"),
        ("SHELL [\"/bin/pwsh\", \"-c\"]\n", "bash", "bash"),
    ] {
        let source = source(shell, run);
        let scripts = analyse(&source, &Config::default());
        let first = scripts
            .scripts()
            .first()
            .map_or_default(|script| script.text.to_string());
        let interpreter = first.lines().next().unwrap_or_default();
        assert!(
            interpreter.ends_with(&format!("/{expected}")),
            "{shell}{run}: {interpreter}"
        );
    }
}

#[test]
fn names_that_use_each_other_are_found_among_many() {
    let pairs = |count| {
        let pairs: Vec<String> = (0..count).map(|index| format!("k{index}=v")).collect();
        pairs.join(" ")
    };
    growth::in_a_straight_line("names", 5_000, pairs, |pairs| {
        let found = |last: &str| findings("", &format!("FROM a:1\nENV {pairs} {last}\n"));
        for last in ["a=$k7", "a=${k7}/bin", "a=x$k7.b", "a=1 a=$a"] {
            assert_eq!(found(last), ["DL3044 2:1 error"], "{last}");
        }
        for last in ["a=$k7x", "a=\\$k7", "a=$k7_", "a=$a", "a=${k7-x}", "a=$"] {
            assert_eq!(found(last), Vec::<String>::new(), "{last}");
        }
    });
}

#[test]
fn a_repeated_variable_takes_room_once() {
    let source = format!(
        "FROM a:1\n{}{}",
        "ENV a=1\n".repeat(20_000),
        "RUN a\n".repeat(4_000)
    );
    let found = findings("", &source);
    assert!(!found.iter().any(|finding| finding.starts_with("DL1000")));
}

#[test]
fn commands_after_a_redirected_compound_command_are_found() {
    for compound in [
        "{ a; }",
        "(a)",
        "if a; then b; fi",
        "while a; do b; done",
        "for i in a; do b; done",
        "case a in b) c;; esac",
        "[ a ]",
        "[[ a ]]",
        "((a))",
        "f() { a; }",
    ] {
        for redirect in [
            "2>/dev/null",
            "2>>x",
            "2>&1",
            "0<x",
            "2>&-",
            ">x 2>&1",
            "2>x 1>&2",
            "{fd}>x",
            "2<<<x",
        ] {
            for next in ["; sudo ls", " | sudo ls", " && sudo ls"] {
                let command = format!("{compound} {redirect}{next}");
                let found = findings("", &format!("FROM a:1\nRUN {command}\n"));
                assert!(
                    found.iter().any(|finding| finding.starts_with("DL3004")),
                    "{command}: {found:?}"
                );
            }
        }
    }
    for command in [
        "{ a; } 2; sudo ls",
        "{ a; } 2 >x; sudo ls",
        "(a) x>y; sudo ls",
    ] {
        let found = findings("", &format!("FROM a:1\nRUN {command}\n"));
        assert_eq!(found, Vec::<String>::new(), "{command}");
    }
}

#[test]
fn heredocs_without_an_end_are_read_quickly() {
    quickly(8_000, |count| "RUN <<E\n".repeat(count));
    quickly(35_000, |count| "RUN <<\n".repeat(count));
    quickly(8_000, |count| {
        let different = (0..count).map(|index| format!("COPY <<E{index} /a\n"));
        different.collect()
    });
}

#[test]
fn a_value_set_inside_a_package_name_is_no_version() {
    for name in ["${x:-$(a=b)}", "${x:-`echo a=b`}", "${x:-$((a=b))}"] {
        let found = findings(
            "",
            &format!("FROM a:1\nRUN apk add --no-cache \"{name}\"\n"),
        );
        assert_eq!(found, ["DL3018 2:1 warning"], "{name}");
    }
    for name in ["${x:-a=b}", "${x:-${y:-a=b}}", "${x:-'a=b'}", "$x=1"] {
        let found = findings(
            "",
            &format!("FROM a:1\nRUN apk add --no-cache \"{name}\"\n"),
        );
        assert_eq!(found, Vec::<String>::new(), "{name}");
    }
}

#[test]
fn package_groups_modules_and_reinstalls_are_known() {
    let cases: [(&str, &[&str]); 9] = [
        ("yum module install -y n:18 && yum clean all", &[]),
        ("yum module install -y n && yum clean all", &["DL3033"]),
        ("dnf group install -y tools && dnf clean all", &[]),
        ("dnf module install -y group && dnf clean all", &["DL3041"]),
        ("dnf reinstall -y a", &["DL3040"]),
        ("microdnf upgrade-minimal -y", &["DL3040"]),
        ("yum install -y a-`b`-1 && yum clean all", &["DL3033"]),
        ("apk add --no-cache a=1 {fd}>f", &[]),
        ("apk add --no-cache a=1 {1}>f", &["DL3018"]),
    ];
    for (command, rules) in cases {
        let found = findings("", &format!("FROM a:1\nRUN {command}\n"));
        let wanted: Vec<String> = rules
            .iter()
            .map(|rule| format!("{rule} 2:1 warning"))
            .collect();
        assert_eq!(found, wanted, "{command}");
    }
}

#[test]
fn an_empty_variable_name_is_a_variable_too() {
    let found = findings("", "FROM a:1\nENV \"\"=a b=$ c=1\n");
    assert_eq!(found, ["DL3044 2:1 error"]);
}

#[test]
fn a_script_exports_every_variable_unless_it_uses_only_known_ones() {
    let exports = |command: &str| {
        let source =
            format!("FROM a:1 AS b\nARG first\nFROM b\nENV second=1 c.d=2\nRUN {command}\n");
        let found = analyse(&source, &Config::default());
        let text = found.scripts()[0].text.clone();
        ["first", "second", "c.d"].map(|name| text.contains(&format!("export {name}=1\n")))
    };
    for command in ["a $first ${second}", "a ${first:-$second}"] {
        assert_eq!(exports(command), [true, true, true], "{command}");
    }
    assert_eq!(exports("a"), [false, false, true]);
    assert_eq!(exports("a $first$1"), [true, false, true]);
    assert_eq!(exports("a $fi\\\nrst"), [true, false, true]);
    for command in [
        "a $firsts",
        "a $first $other",
        "a $((b))",
        "[ $first ]",
        "let a=1",
    ] {
        assert_eq!(exports(command), [true, true, true], "{command}");
    }
}
