# Kotlin parity with ktlint 2.0.0

Date: 2026-12-23

## State

Every compared file is identical, but for the differences listed below, which are bugs of the official tool. The crate is wired into rasp: `rasp fmt`, `rasp lint` and `rasp fix` handle Kotlin themselves, and the download of ktlint and the need for Java are gone.

| Part                                                                                     | State                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ---------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Lexer, parser and KDoc parser                                                            | same tree as the official parser for all 33,590 files, and for 31,000 truncated or mutated files                                                                                                                                                                                                                                                                                                                                                                           |
| `.editorconfig` reader                                                                   | same properties as the official reader for all 23,650 corpus files; 7,190 of 7,200 lookups in random files, see Differences                                                                                                                                                                                                                                                                                                                                                |
| All 107 rules, official command line with the config of each project                     | 23,650 files of 81 projects: lint and format identical                                                                                                                                                                                                                                                                                                                                                                                                                     |
| All 107 rules on published library sources, default settings                             | 9,940 files of 97 libraries: lint and format identical                                                                                                                                                                                                                                                                                                                                                                                                                     |
| All 107 rules, `ktlint_official`, `intellij_idea`, `android_studio` and unusual settings | 600 files each: lint and format identical                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| Synthetic files in `tests/kotlin_parity.rs`, 4 configs                                   | 5,568 files: lint identical, in files that crash ktlint compared with ktlint without the rule that crashes; format identical, but for 66 files that are refused, 52 that have the text ktlint reaches in a later run, 12 where ktlint removes a bar, 8 where it leaves a `;` before an accessor, 2 with a value in a string that stays as it was, 146 that are equal to ktlint without the rules that break them and 81 that keep a comment beside its item, see 31 and 32 |
| Stable result and unchanged meaning, corpus                                              | 12,665 files: 12,654 pass, 9 are not valid Kotlin, 2 crash the official tool too                                                                                                                                                                                                                                                                                                                                                                                           |
| Broken files, made from the corpus                                                       | 40,000 files: the same findings as ktlint, and for 34,798 that are not valid Kotlin the same place of the error. 100,000 files: no crash, none slower than 5 seconds, no result that a second run changes                                                                                                                                                                                                                                                                  |

| Measure                          | Value                                                                |
| -------------------------------- | -------------------------------------------------------------------- |
| Files of the first two sets      | 33,590                                                               |
| Identical (lint and format)      | 33,590                                                               |
| Different                        | 0                                                                    |
| Lint, 3,000 files, 374,798 lines | `rasp lint` 1.79 s, ktlint 53.9 s: 30 times as fast                  |
| Format, the same files           | `rasp fmt` 5.70 s, ktlint 385.5 s: 68 times as fast                  |
| Added binary size                | 770 KB, 0.8% of rasp, optimized build without link time optimization |

The speed is the whole command on 4 cores with an empty cache, in an optimized build without link time optimization, against `java -jar ktlint` with the default settings: the median of three runs of rasp and one run of ktlint on the same files and the same machine. In three such measurements ktlint took 53.7 to 57.2 s to lint and 385.5 to 447.1 s to format, so the factors vary by that much. Formatting includes the check that the result is stable and that the meaning did not change. The goal of 100 times as fast is not reached. The binary size is measured with `panic = "abort"` before and after. Unwinding after a crash, which every language uses, adds another 18,940 KB to such a build.

## How it is compared

The official tool is the released ktlint 2.0.0 jar, which CI pins by its checksum. Its lint report, its formatted text and the text after a second run are recorded for every file below, with the `.editorconfig` files the projects really use. Formatting must match byte for byte, linting must match in rule, line and column. The rules are also run with the `ktlint_official`, `intellij_idea` and `android_studio` styles, with experimental rules on, and with unusual option values.

The corpus is the Kotlin projects on GitLab with the most stars, because the work environment can read other repositories only from there: 81 projects, 23,650 files, at these commits.

| Repository                                              | Commit       | Files |
| ------------------------------------------------------- | ------------ | ----: |
| cable-mc/cobblemon                                      | b697a448cbc9 |  2897 |
| gtk-kn/gtk-kn                                           | 37717c983b2b |  2233 |
| 2009scape/2009scape                                     | 2b05f081f3f7 |  2016 |
| connect2x/trixnity/trixnity                             | 3a58c1ab349a |  1650 |
| mudlej_android/mj_pdf_reader                            | 0039d8556414 |  1381 |
| ravenfeld/baba                                          | 4a4f89726d79 |  1021 |
| ReVanced/revanced-patches                               | 015fe10a23ea |   783 |
| lucaapp/android                                         | fde2129619f4 |   667 |
| shosetsuorg/shosetsu                                    | f1036d2b177a |   655 |
| gtk-kt/gtk-kt                                           | f1a88621a044 |   577 |
| gitlab-org/editor-extensions/gitlab-jetbrains-plugin    | fc236e1c5865 |   560 |
| islandoftex/arara                                       | ad7da0b6a437 |   450 |
| fdroid/fdroidclient                                     | 811ce654316b |   449 |
| joshua.tee/wx                                           | 9127f0765d9b |   436 |
| Commit451/LabCoat                                       | 2db82453e361 |   415 |
| ultrasonic/ultrasonic                                   | 77388d8d0f99 |   395 |
| Atharok/BarcodeScanner                                  | 830807a4c9b8 |   380 |
| Hague/forkyz                                            | d3f1aaec26cc |   372 |
| AuroraOSS/AuroraStore                                   | 425156ec0f96 |   341 |
| cosmosapps/stealth                                      | c402198ed89e |   305 |
| terrakok/gitlab-client                                  | 1c503c5f737d |   284 |
| trixnity/uniffi-kotlin-multiplatform-bindings           | 844a8aee5f1e |   266 |
| ceno-app/ceno-android                                   | 84e3cb9c687a |   265 |
| AuroraOSS/gplayapi                                      | 5bca6968a1c9 |   248 |
| AuroraOSS/auroradroid                                   | 3dd81ae4c5ed |   247 |
| colorata/wallman                                        | c2a2f648d532 |   247 |
| cordite/cordite                                         | cb70aca14f82 |   221 |
| aossie/agora-android                                    | 1ce00981213a |   207 |
| techbeeat1/jtx                                          | a9f79b3f1f7b |   200 |
| beeper/android-sms                                      | 4d5fe823e719 |   197 |
| Stjin/anonaddy-android                                  | 4006cdb651cd |   190 |
| opensudoku/opensudoku                                   | 602060256b17 |   186 |
| commonsguy/cw-jetpack-kotlin                            | 3ad87bb66771 |   183 |
| diskord/diskord                                         | 502bc35fe412 |   182 |
| fmd-foss/fmd-android                                    | 39b8e0034484 |   175 |
| foodsharing-dev/foodsharing-android                     | 0d876d230357 |   171 |
| Atharok/BtRemote                                        | b37a3cf5b207 |   158 |
| agosto182/p2play                                        | a0516d2b5c00 |   147 |
| coolreader-ng/lxreader                                  | 966ae0b7f930 |   143 |
| Paresh-Maheshwari/paresh-patches                        | b6cbfa41e577 |   127 |
| guardianproject/tormobile/orbot                         | f7de56a76c57 |   108 |
| ayman707-ux/vysetv                                      | 29b5a4d8fc29 |   107 |
| crafts-records/columbiad-express/columbiad-express-back | fd68707b3be3 |   102 |
| storyteller-platform/storyteller                        | ad1eebcbb7d3 |    99 |
| crafts-records/talkadvisor/talkadvisor-back             | ccc27c3a5579 |    89 |
| kalilinux/nethunter/apps/kali-nethunter-term            | 9823b78fda9f |    78 |
| Atharok/ScreenTime                                      | ec95b220b036 |    74 |
| secure-system/Insular                                   | 2114d5113550 |    71 |
| modding-openmw/openmw-android-docker                    | 30f062fb5b1b |    71 |
| nkming2/nc-photos                                       | 51940180a503 |    67 |
| indicproject/indic-keyboard                             | 443c3d14406b |    67 |
| ironfox-oss/IronFox                                     | 31a921c93351 |    64 |
| inotia00/x-shim                                         | c17e4b8a5a58 |    52 |
| cryptocam/cryptocam                                     | e62aa7160618 |    49 |
| cuynu/VancedxMicroG                                     | 843497509c41 |    41 |
| mvysny/konsume-xml                                      | ee5ed5f306ce |    40 |
| DuarteSantos8/opengym                                   | 1160bc003c7f |    39 |
| juanitobananas/wave-up                                  | 3c056bf72549 |    38 |
| kunzisoft/android-hardware-key-driver                   | 0fa238c1794c |    38 |
| flxholle/quick-tiles                                    | c2c75bde3fbe |    34 |
| TrebleInfo/TrebleInfo                                   | c82bc183f9f4 |    34 |
| lp2p/thor                                               | a411bff75643 |    32 |
| juanitobananas/scrambled-exif                           | 3b03cc6a6f0d |    26 |
| BeoCode/weather                                         | a25dcb14f6d2 |    26 |
| SuperFreezZ/SuperFreezZ                                 | 267d0f7cf619 |    23 |
| AuroraOSS/AuroraServices                                | 91461b30ad93 |    21 |
| juanitobananas/auto-auto-rotate                         | 02511caf3486 |    20 |
| esaqa/psono/psono-app                                   | fb4a57bd49b8 |    19 |
| serebit/wraith-master                                   | 5cef0bcea552 |    18 |
| smoores/storyteller                                     | ec84b9c88a7c |    15 |
| twilio-flutter/programmable-video                       | 85508e670a0f |    14 |
| eneiluj/moneybuster                                     | fc5baeb334d0 |     7 |
| narektor/batt                                           | 58a27b0b6cdb |     7 |
| hydrargyrum/epistolaire                                 | eefe112e2467 |     7 |
| gitlab-org/project-templates/android                    | 76c7401488ca |     6 |
| TacoTheDank/APKMirror                                   | ad188b060dc2 |     6 |
| joleaf/nc-passwords-app                                 | b7cd23cad434 |     5 |
| HoraApps/LeafPic                                        | 428b9a328aca |     3 |
| panoramax/clients/mobile-app                            | 403d418b16ec |     3 |
| souch/SMP                                               | e28a6ac7052c |     2 |
| flauncher/flauncher                                     | 4930cd738a5a |     1 |

The broken files are made with a fixed seed: `cargo run --release -p rasp-kotlin --example kotlin_broken -- <file list> 100000 1 4 <directory>`. Each one is a real file that is cut off, has parts removed, doubled, swapped or taken from another file, or has a stray token in it. Files of 20,000 bytes or more are left out. With `0` instead of the number of threads, the command only writes the inputs, to compare them with `ktlint --reporter=json` and `kotlin_check`.

## Second set of files

9,940 more files come from the published source jars of 97 well known libraries at fixed versions (OkHttp, Okio, Ktor, kotlinx.coroutines, kotlinx.serialization, Koin, Coil, Arrow, Exposed, SQLDelight, detekt, Compose Multiplatform, Kotest, MockK, Apollo and others). These have no `.editorconfig`, so they are compared with the default settings.

## Third set of files, with the ktlint program

Date: 2026-12-23. `ktlint --reporter=json` and `ktlint --format` of the official 2.0.0 release ran in a copy of each of these 215 public repositories, with the `.editorconfig` files of the repository (122 have one). Every finding (line, column and rule) and the bytes of every formatted file are compared with `lint` and `format_once` of this crate.

- 19,311 files: no finding differs.
- 18 files are formatted differently, all because of difference 3 below: ktlint leaves a `;` before an accessor on its own line.
- 8 files crash ktlint, 3 of them already when it lints, and 6 are not valid Kotlin. The built-in tool names the same rule, and the same line and column for a crash in linting and for invalid code.

The full formatter of `rasp fmt` ran twice on 12,665 files of the corpus: 12,654 are formatted, the second run changes none of them, 9 are not valid Kotlin, and 2 crash the official tool and are left as they were.

| Repository                                                    | Commit       | Files | Own `.editorconfig` |
| ------------------------------------------------------------- | ------------ | ----: | ------------------- |
| 2009scape/09launcher                                          | 0893d624c689 |    15 | no                  |
| 2009scape/rt4-client                                          | 61b952d2b461 |    68 | no                  |
| agosto182/p2play                                              | a0516d2b5c00 |   147 | yes                 |
| alelec/navdy/display-rom                                      | e79a4d0fc25d |    67 | no                  |
| altair908/muscu                                               | 89a9b08020e5 |   373 | yes                 |
| andreas-mausch/exposed-migrations                             | 4bf853c18a24 |    15 | yes                 |
| aossie/agora-android                                          | 1ce00981213a |   207 | yes                 |
| Arcaryx/Cobblemon-Integrations                                | b47af3f57132 |    63 | yes                 |
| asarazan/kotlinconf18                                         | c9ff9fbba42d |    30 | no                  |
| ashutoshgngwr/noice                                           | e92501c45ac8 |   252 | yes                 |
| asqatasun/Asqatasun                                           | 4214419b67cd |    35 | yes                 |
| Atharok/ScreenTime                                            | ec95b220b036 |    74 | no                  |
| audreanne/friend-alert                                        | fac9cb811a0d |    25 | no                  |
| AuroraOSS/auroradroid                                         | 3dd81ae4c5ed |   247 | yes                 |
| AuroraOSS/AuroraServices                                      | 91461b30ad93 |    21 | no                  |
| AuroraOSS/AuroraStore                                         | 425156ec0f96 |   341 | yes                 |
| AuroraOSS/gplayapi                                            | 5bca6968a1c9 |   248 | yes                 |
| ayman707-ux/vysetv                                            | 29b5a4d8fc29 |   107 | no                  |
| bandev/buddha-quotes                                          | c1a9062f4bd8 |    59 | no                  |
| BeoCode/weather                                               | a25dcb14f6d2 |    26 | no                  |
| Bettehem/ts3-musicbot                                         | 0d35bf68ef2e |    29 | yes                 |
| bluewisp7/keepsake                                            | 9e77e5bff439 |   266 | yes                 |
| brume-cloud/balise                                            | 8bd4be188918 |   118 | yes                 |
| CalyxOS/platform_packages_apps_Seedvault                      | 968e22be16c4 |   349 | yes                 |
| candrew22/fdroidclient-deletion_scheduled-90597837            | 811ce654316b |   449 | yes                 |
| carstenhag/regex-crossword-kotlin                             | e60035116f47 |    25 | no                  |
| cascadiacollections/sir-android                               | 060fa4cd36de |   446 | yes                 |
| cellini.ingegnere/classepiu                                   | bf0c63bae264 |    85 | yes                 |
| chromaway/core/postchain-eif                                  | 566fd4d27222 |   117 | yes                 |
| claysolutions/public/clay-sdk                                 | 82c320df9246 |    55 | no                  |
| codingJWilliams/postern                                       | 30c784efe4a1 |    27 | yes                 |
| commonsguy/cw-android-q                                       | eb0bae4d1569 |    43 | no                  |
| components/dependency-scanning                                | 182e3b89eb01 |    57 | no                  |
| connect2x/sysnotify                                           | 4812ea0afc5c |    83 | yes                 |
| connect2x/tammy                                               | 45b4cef22b69 |    38 | no                  |
| cordite/network-map-service                                   | ba080f7cb1df |    83 | no                  |
| corthx/openapi-generator-kotlintoolchain-plugin               | 322f64bc0bdf |    61 | yes                 |
| cosmosapps/candle                                             | fbf7c35a8f5d |    96 | no                  |
| crafts-records/columbiad-express/columbiad-express-back       | fd68707b3be3 |   102 | no                  |
| crafts-records/talkadvisor/talkadvisor-back                   | ccc27c3a5579 |    89 | no                  |
| cromefire/detekt-gitlab-report                                | 20e0939676cf |     8 | yes                 |
| cryptocam/cryptocam                                           | e62aa7160618 |    49 | no                  |
| cuynu/VancedxMicroG                                           | 843497509c41 |    41 | no                  |
| danie1net0/window-tabs                                        | 587562afde1f |    66 | yes                 |
| dessalines/torrents-csv-android                               | 72e3301244b9 |    14 | yes                 |
| dh6k.vip/morphe-patches                                       | 5a31a3c30d92 |    12 | yes                 |
| dicsoito-dalok/dicsoito-dalok                                 | 38e5e6f40b93 |     2 | yes                 |
| digilab.overheid.nl/research/uit-betrouwbare-bron/effectively | 7640027684ed |   287 | yes                 |
| DKFZ-ODCF/guide-team/odcf-guide                               | fd831e542485 |   265 | yes                 |
| dpgraham/appium-espresso-driver                               | 8ed0531c1ba6 |   304 | yes                 |
| DuarteSantos8/opengym                                         | 1160bc003c7f |    39 | no                  |
| dylanmurzello/nhterm-magisk-cli-patched                       | a69d78656bdb |    73 | yes                 |
| E-Gurl/dns-mns                                                | f10d4cf1cd89 |    83 | no                  |
| early.egg3707/ee-morphe-patches                               | a9deb3a12cf0 |    36 | yes                 |
| Elyrian/prismglass                                            | 788ddf70d85b |     2 | yes                 |
| enjoyingfoss/feeel-legacy                                     | 2d1611108309 |    22 | no                  |
| esaqa/psono/psono-app                                         | fb4a57bd49b8 |    19 | no                  |
| fdroid/fdroidclient                                           | 811ce654316b |   449 | yes                 |
| flxholle/quick-tiles                                          | c2c75bde3fbe |    34 | no                  |
| foodsharing-dev/foodsharing-android                           | 0d876d230357 |   171 | yes                 |
| futo-org/fcast                                                | 997638956d18 |    44 | no                  |
| gaiado/lucida-native                                          | 03a52f568d2d |   309 | yes                 |
| gandrewstone/android                                          | b421fba4cc64 |    25 | yes                 |
| gardenappl/mitch                                              | 7e57baabeef9 |    93 | no                  |
| gbygrave/styncynotes                                          | 5c8a8d9d8ce0 |    38 | no                  |
| georgewoodall82/songsterr-patches                             | 7c0debbfbe3b |     8 | yes                 |
| GISCollective/frontend/gis-collective-rn                      | 70314907a9d0 |     2 | yes                 |
| gitlab-org/security-products/sast-rules                       | 33f1b38cd66c |    59 | no                  |
| glab-forks/other/tutanota                                     | c1d24b084797 |   298 | yes                 |
| glycoinfo/wurcsgraphsearch-service                            | 81196181de30 |    71 | yes                 |
| godisch/potillus                                              | 4bc313b1191a |   163 | yes                 |
| grote/fdroidclient                                            | a99b0506d0ea |   116 | yes                 |
| gtk-kt/gir-kt                                                 | 84fb6133fe08 |    77 | yes                 |
| gtk-kt/libadwaita-kt                                          | ef0bb006f76d |    27 | no                  |
| guardianproject/tormobile/orbot                               | f7de56a76c57 |   108 | no                  |
| gwave_mobile_public/platform-kiki-rtn                         | 0fae49f6dd4a |    10 | yes                 |
| Hague/forkyzscanner                                           | e385fcd7a326 |    38 | yes                 |
| hasandramali/resvenclient                                     | 8002cb11bc8b |    32 | yes                 |
| hasankayra04-org/Geyser                                       | a96cd1c603bd |    25 | yes                 |
| hasankayra04-org/Grim                                         | 09e1676ca318 |    24 | yes                 |
| hereliesaz/otherwise                                          | 28b4109e80ea |    39 | yes                 |
| hobd2/hobd2-app                                               | f725f6f714a8 |   233 | yes                 |
| hoptodesk/hoptodesk                                           | 81dd17fb19ae |    24 | no                  |
| hydrargyrum/epistolaire                                       | eefe112e2467 |     7 | yes                 |
| IMXEren/mix-patches                                           | 1fcc278598dc |   154 | yes                 |
| indicproject/indic-keyboard                                   | 65b513adb05e |    67 | no                  |
| IndiDevs/VirtuMic                                             | 416e859cd3a5 |    77 | yes                 |
| ingenieure-ohne-grenzen/feather                               | 02aef1f69ac0 |   444 | yes                 |
| inotia00/proguard-patches                                     | e8ff8d72af80 |     7 | yes                 |
| inotia00/x-shim                                               | c17e4b8a5a58 |    52 | yes                 |
| intem-oss/crypto-support                                      | c84b4a9fdcd6 |     8 | yes                 |
| intem-oss/spring-web-ext                                      | 0b90a03ce60e |    16 | yes                 |
| ironfox-oss/IronFox                                           | 31a921c93351 |    64 | yes                 |
| ironfox-oss/unifiedpush-ac                                    | 50570c3b9f0e |    14 | yes                 |
| islandoftex/arara                                             | ad7da0b6a437 |   450 | yes                 |
| islandoftex/bermuda/texplate                                  | be5933cbc641 |    23 | no                  |
| islandoftex/images/texdoc-online                              | 1faf47a34832 |    64 | no                  |
| JakubNeukirch/progress-tracker                                | 82ce0208e2c8 |    63 | no                  |
| Javaru/frc-intellij-idea-plugin                               | b9848ab58cf6 |   174 | yes                 |
| jnda/FlashAlert                                               | aaf047e5b0a9 |    67 | no                  |
| JOSM/gradle-josm-plugin                                       | 15e351ca9d0f |   114 | yes                 |
| JOSM/plugin/Mapillary                                         | 3a38ab835c17 |     1 | yes                 |
| jsass/jsass                                                   | ea40d6137722 |    44 | yes                 |
| juanitobananas/auto-auto-rotate                               | 02511caf3486 |    20 | yes                 |
| juanitobananas/drowser                                        | 502fe7d492f6 |    24 | yes                 |
| juanitobananas/magnifica                                      | 307ea9130375 |    19 | yes                 |
| juanitobananas/scrambled-exif                                 | 3b03cc6a6f0d |    26 | yes                 |
| juanitobananas/wave-up                                        | 3c056bf72549 |    38 | yes                 |
| julien.cardoux/openwol                                        | 08cbf7ef59ea |    17 | no                  |
| kalilinux/nethunter/apps/kali-nethunter-term                  | 8f9ff0793d30 |    78 | yes                 |
| Kanedias/archforums-android                                   | 91d1d4def242 |    57 | no                  |
| kmru/nai64patches-deletion_scheduled-87212140                 | 1ce9949e974d |    16 | yes                 |
| kunzisoft/android-hardware-key-driver                         | 0fa238c1794c |    38 | no                  |
| LaBaude32/bob                                                 | 256e906364c3 |    69 | no                  |
| lenchan139/NCBookmark                                         | ddcf1959a41a |    20 | no                  |
| librespacefoundation/sdrmakerspace/sdr-mobile                 | e60f4fefcfa7 |    33 | no                  |
| lorsupra/tabi                                                 | 61c40ff31121 |    74 | no                  |
| lp2p/thor                                                     | a411bff75643 |    32 | no                  |
| luckyretriever_oss/androidci                                  | 5f7b5e4b8108 |     8 | yes                 |
| madhead/aws-junit5                                            | 1dc995e64620 |    16 | yes                 |
| mahc9kez/shadowsocks-android-foss                             | 093bc328c357 |   110 | no                  |
| mak7imyss/geocoding-cache                                     | 2f287b3931a0 |    12 | yes                 |
| manimaran/website-monitor                                     | af7bdfc30012 |    32 | no                  |
| marcomorosi.dev/wifiaudiostreaming-android                    | ee54cbc8da29 |    84 | no                  |
| matsievskiysv/bookreader                                      | b128b70da545 |    84 | yes                 |
| McSnowflake/worktimer                                         | 329e75617cb3 |    82 | yes                 |
| michaelziray/2019-cs402-android                               | 3e92cf8775df |    28 | no                  |
| midori-browser/midori-android                                 | ba2927a03f2c |    31 | no                  |
| modding-openmw/openmw-android-docker                          | 30f062fb5b1b |    71 | no                  |
| muntasimulhaque/hadith                                        | ffe1a3ec423b |   129 | yes                 |
| Munzzyy/starling                                              | 494335fed118 |    81 | no                  |
| mvysny/konsume-xml                                            | ee5ed5f306ce |    40 | no                  |
| mzggr0914/simhide                                             | 0f3934cd79f4 |    35 | yes                 |
| Namnodorel/crossandroid                                       | 6b5abdbc4e3d |    31 | no                  |
| narektor/disconnect                                           | c03bfa0a3104 |    18 | no                  |
| narektor/gugal                                                | af0d7cf0f1d9 |   101 | no                  |
| neil3000/counters                                             | 41c98f3a2271 |   258 | yes                 |
| neptune-ps/jagintellig                                        | 10f306c9e5f4 |    25 | yes                 |
| nexa/nexawebtemplate                                          | c8f9e6979a46 |    58 | yes                 |
| nexa/npl                                                      | 9b933583ab23 |    48 | yes                 |
| nickw1/Hikar                                                  | ccf690963fbb |    52 | no                  |
| nieven-oss/home-automation/akari-api                          | b7a675399343 |   361 | yes                 |
| nineworlds1/serenity                                          | 96fc408523d3 |   199 | yes                 |
| nishtahir/linkbait                                            | 30241f8a2ac6 |    83 | no                  |
| nkming2/nc-photos                                             | 51940180a503 |    67 | no                  |
| Nordgedanken/simplematrix/SimpleMatrix                        | f114a5d59657 |    98 | no                  |
| ohspl/oss/spring-demo-k8s                                     | c8f5ac1c3b7f |    19 | yes                 |
| omnichat1/kognition                                           | fdd0f25098ca |    38 | yes                 |
| opensavvy/automation/gitlab-ci.kt                             | 58a707c45105 |    49 | no                  |
| opensavvy/automation/kotlin-vite-showcase-mui                 | bee0fb2f261c |    79 | yes                 |
| opensavvy/automation/kotlin-vite                              | 25882eb42730 |    46 | no                  |
| opensavvy/groundwork/prepared                                 | 5cea6d90c4a2 |    93 | no                  |
| opensudoku/opensudoku                                         | a3b0560e416d |   222 | yes                 |
| paolobenve/duetto                                             | 64389c38495c |    45 | no                  |
| pardomi/paseo                                                 | e4c6039f6308 |    28 | no                  |
| parfenovvs/g-base                                             | 08410b25c371 |    88 | no                  |
| pawabot/pawa                                                  | f9ec4173b0ea |    68 | yes                 |
| piece-of-a-dream/dolphin                                      | e35e3d419d95 |   193 | yes                 |
| pierreduchemin/smsforward                                     | 55064e0aaa9c |    35 | no                  |
| piveau/hub/piveau-hub-repo                                    | 1f45dd6b11db |   188 | yes                 |
| pncls/bily                                                    | 27a333f576fc |    48 | no                  |
| pokkst/crescentcash                                           | f67dd1d01e39 |    37 | no                  |
| ProfoundBandit86/lust-mobile                                  | ba1cfcdad636 |   100 | no                  |
| ProfoundBandit86/lust                                         | d593ccea277d |    83 | no                  |
| project-pris/recovery                                         | bd8f127650a1 |    40 | no                  |
| PushFish/PushFish-Android                                     | 8206f2c547aa |    33 | no                  |
| rajiff/spring-security                                        | 32ac31c10180 |   138 | yes                 |
| re-pesk/scripting                                             | a89481adfb31 |     3 | yes                 |
| RemixDev/deemix-android                                       | beff72b38040 |    18 | no                  |
| rich1001204/yrq-s-patches                                     | 168df5209722 |     8 | yes                 |
| rluna-open-source/file-management/nextcloud/android           | 66c617828ab2 |   361 | yes                 |
| rluna-open-source/serverless/serverless/serverless            | bf79934e9b43 |    18 | yes                 |
| RmMsr/relagent                                                | cdb87458a508 |     7 | yes                 |
| rug-digitallab/resources/digital-lab-gradle-plugin            | d70462adedaf |    56 | yes                 |
| rug-digitallab/resources/docker-kotlin                        | 5344ac5e3723 |     3 | yes                 |
| rug-digitallab/resources/quarkus-signalr                      | f49ca3dcaea6 |     5 | yes                 |
| sammel-app/single-sammel-app                                  | 90908551db23 |    86 | no                  |
| sargunv-mc-mods/auto-config                                   | 3b8976f2ff8a |     2 | yes                 |
| secure-system/Insular                                         | 2114d5113550 |    71 | no                  |
| sefflex/GameTranslator                                        | 70e12ef2e3a0 |    40 | no                  |
| serebit/strife                                                | 07c4920c3381 |   111 | no                  |
| serebit/wraith-master                                         | 5cef0bcea552 |    18 | no                  |
| shosetsuorg/extension-tester                                  | be8297af03ed |    15 | yes                 |
| shosetsuorg/kotlin-lib                                        | 2d2a014c63a9 |    32 | yes                 |
| siavash.abdoli/dott-test                                      | f4226b9b0477 |    81 | yes                 |
| sidekar/orbit-companion                                       | 10a52c0e0621 |   148 | yes                 |
| SistachReinoso/advent-of-code                                 | 67dab3707ce4 |   377 | yes                 |
| slyakot/slyakot-patches                                       | 58c154c5aea9 |    32 | yes                 |
| smoores/storyteller-mobile                                    | c4422b61bacf |    15 | no                  |
| smoores/storyteller                                           | ec84b9c88a7c |    15 | no                  |
| soapbox-pub/armada-deletion_scheduled-83267756                | 5ed9e07b35c6 |    82 | no                  |
| sosy-lab/software/distributed-summary-synthesis               | 0e7bf5817986 |    67 | yes                 |
| Star95/keepass-deltasync                                      | 31b06ea9ea99 |    52 | no                  |
| storyteller-platform/storyteller                              | 35b8616d9864 |    99 | no                  |
| SuperFreezZ/SuperFreezZ                                       | 267d0f7cf619 |    23 | no                  |
| TacoTheDank/APKMirror                                         | ad188b060dc2 |     6 | yes                 |
| telekram/telekram                                             | f31db549bda0 |    83 | no                  |
| terokarvinen/x54ask                                           | c72daa3620fa |    69 | no                  |
| terrakok/gitlab-client                                        | 1c503c5f737d |   284 | yes                 |
| tessera-foss/tessera                                          | 31b2b02ca4b5 |   323 | yes                 |
| teveu/teveu                                                   | bb9dd8ef3e1e |    75 | yes                 |
| thomas.pedot1/gitlalchemy                                     | d4843707ce70 |    15 | no                  |
| TIBHannover/orkg/orkg-triplestore                             | 225250cea2c3 |    36 | yes                 |
| timvisee/send                                                 | 7d39b55dbbce |     1 | yes                 |
| TrebleInfo/TrebleInfo                                         | c82bc183f9f4 |    34 | no                  |
| twilio-flutter/programmable-chat                              | 9860f8cf6a5f |    17 | no                  |
| ultrasonic/ultrasonic                                         | 77388d8d0f99 |   395 | yes                 |
| vidaloop/votingapp/data-definitions                           | 73b988b25ae2 |   118 | yes                 |
| vitSkalicky/lepsi-rozvrh                                      | aa3d8d71047a |    89 | no                  |
| wallywallet/wallet                                            | f6699c5b1e2c |   221 | yes                 |
| web-development-group7/server                                 | 6042c9062ec3 |    68 | yes                 |
| weblate/opensudoku                                            | 70546a5a756d |    81 | yes                 |
| wizardchat/wizardchat                                         | 620878d349a0 |   139 | yes                 |
| wuapps/moredays                                               | d93fc1671f47 |    98 | no                  |
| xte/openjoystickdriver/OpenJoystickDriver                     | d79346db8bc6 |    54 | yes                 |

## Differences

These are bugs of the official tool. The numbers above compare one run of both tools; the points below are what the built-in formatter does on top to keep files safe.

1. After a syntax error in one `.editorconfig` the official reader keeps a stale flag, and the next `.editorconfig` it reads loses its first `root = true` line. The built-in reader has no such state.
2. A comment between `try { }` and `catch` swallows the `catch`: `} // Why catch (e: Exception) {`. The result is not valid Kotlin. Found in 5 files of 2 projects. rasp formats such a file without `try-catch-finally-spacing`, so the comment and the `catch` keep their lines. `fun f() // Why` with `= 1` on the next line has the same problem, and rasp formats it without `function-start-of-body-spacing`.
3. `var value: Int = 1; private set` on one line becomes `var value: Int = 1;` and `private set` on the next line, which is not valid Kotlin. Found in 8 files. rasp drops the `;` and formats the file.
4. `when-entry-bracing` runs `trimMargin()` on the code of a branch, so a line that starts with `||` starts with `|` afterwards, and a line in a raw string loses its `|`. Found in 6 files, for example `it is A` with `|| it is B` on the next line in a branch of `when`. The built-in formatter formats such a file without this rule first, adds the braces to that result when every `|` stays, and otherwise leaves the branches without new braces.
5. `function-expression-body` turns `fun(): Int { return 1 } to x` into `fun(): Int = 1 to x`, where `to x` is now part of the function. Found in 1 file.
6. A `when` branch with an annotated block, `x -> @OptIn(A::class) { f() }`, gets braces around the annotation and the block, and the block is now a lambda that is never called. Found in 3 files.
7. `annotation-ordering` deletes an annotation: `@[Z("x")Y]` becomes `@[Z("x")]`. Synthetic. rasp formats such a file without this rule.
8. `no-unused-imports` joins two tokens: `import b.C;class X` after `import b.B` becomes `import b.Bclass X`. Synthetic.
9. Two rules undo each other, so every official run changes the file again. Example with `max_line_length = 55`: `items.forEach { (name: String, second: List<Pair<Long, Long>>) ->` inside a function. The built-in formatter gives the text of the first official run and does not change it again.
10. Files that need more than one official run to settle. The built-in formatter gives the settled text at once. A few broken files never settle: a lone `'` as an argument gets one more comma with every official run. The built-in formatter leaves them as they were and says so.
11. An `indent_size` that is not a whole number above 0 crashes the official tool for every file, and so does an invalid count in one of the four options that end in `_greater_or_equal_than`. The built-in one names the option and the value in its message, and it also refuses an `indent_size` above 100, because a huge one needs gigabytes of memory for each line.
12. `string-template-indent` reports the same finding many times. `rasp lint` gives each finding once.
13. The internal rule that turns `ktlint-disable` comments into annotations can write `@Suppress` twice on one expression or declaration, which does not compile. It can also write it before the first operand of a longer expression, delete a directive in front of a class member without a new annotation, put it on the next argument when the comment follows a comma, or delete the comments inside an `@Suppress` that is already there. Found in 4 files. rasp leaves such a file as it was and says why, because the code next to a directive that stays would lose its protection.
14. `string-template-indent` turns the tabs inside a string before `.trimIndent()` into spaces, so the string has another value. Found in 3 of 6,333 files.
15. `annotation` moves a value to the line below its `return`: `return (@Suppress("A") (a as B))`. The function then returns nothing. Found in 1 file.
16. An `else` with an annotated block, `else @Suppress("A") { f() }`, gets braces around the annotation and the block, and the block is now a lambda that is never called. Found in 1 file.
17. `no-unused-imports` removes an import together with the comment behind it, where rasp keeps both. It also removes the imports of `next`, `hasNext` and `remAssign` that a `for` loop or `%=` needs, and the import of an extension that has the name of a static call.
18. `lambda-return` removes a `return@run` in a lambda inside of the lambda it leaves.
19. The words after a `ktlint-disable` comment that are not rules, such as the reason, are deleted together with the comment. rasp leaves such a file as it was, says why and still reports the comment.
20. `function-expression-body` turns `{ return x }` into `= x` in a function that returns `Unit` and drops the type, so `open fun a(): Unit { return TODO() }` returns `Nothing` and does not compile. rasp leaves such a function and a `return` with a label as they are, and `rasp lint` reports them as findings that cannot be auto-corrected.
21. `string-template-indent` moves the text around a value inside a string before `.trimIndent()`. A value of several lines sets another smallest indent at run time, so the string changes. `rasp fmt` leaves strings with a value alone. `rasp lint` still reports them, but not as findings it can fix.
22. `unary-op-spacing` turns `- -a` into `--a`, `class-signature` changes `expect class A()`, and it moves the `{` of a class into a comment before it.
23. `ktlint-suppression` crashes on a `ktlint-disable` between `object` and its name, `multiline-if-else` crashes on a branch that is only a comment, `then-spacing` crashes on `if (a) else b`, `function-signature` crashes on a parameter list that holds only a KDoc, `argument-list-wrapping` and `parameter-list-wrapping` crash on a line that is indented with a form feed, `string-template` crashes on `"${1.toString()}"`, `comma-spacing` crashes on a comma that starts a line of a KDoc above which there is no code, `kdoc-delimiter` crashes on `/***/` inside an `if`, `import-ordering` can crash on `/***/` inside an import, `annotation-ordering` crashes on `@file:A @file:[B]` and on `@set:[B] @get:A`, `chain-method-continuation` crashes on a comment between the last dot of a default value and the next parameter, `max-line-length` crashes on a first line that starts with a name in backticks when `ktlint_ignore_back_ticked_identifier` is on, `trailing-comma-on-declaration-site` can crash on a file that the official tool formatted just before, and `wrapping`, `if-else-wrapping`, `indent`, `when-entry-bracing`, `string-template-indent`, `binary-expression-wrapping`, `spacing-between-declarations-with-annotations` and `spacing-between-declarations-with-comments` crash on some files. The official tool then says nothing else about the file. `rasp lint` names the rule that crashed, and the other rules still run. `rasp fmt` leaves the file as it was, like the official tool, and names the rule.
24. `no-unit-return` removes `: Unit` also when `Unit` is a class of the project, and the code does not compile when the body returns one. rasp keeps the type when the body returns a value.
25. `string-template` turns `"${a.toString()}"` into `"$a"`. When `a` is null and a `toString` extension for a nullable type is in scope, the string is another one. The extension can come from the same package or a star import, so one file does not show it. rasp removes the call only from a value that is never null by its syntax, such as `a!!`, a string, a class literal or a comparison. `rasp lint` reports every other call like ktlint, but not as a finding it can fix. The same holds for `string-template-indent` in a string with a value, see 21.
26. `no-empty-class-body` removes the `{}` of a class before a line that starts with `(`, which is then read as its constructor.
27. `string-template` deletes a comment between a value and its `.toString()`. rasp keeps the call and the comment.
28. `when-entry-bracing` puts the next branches into the braces of the first one when `;` stands between them on one line. rasp moves the branches to their own lines first and adds the braces then.
29. `curly-spacing` and `function-start-of-body-spacing` move a `{` on its own line into the comment at the end of the line above. rasp leaves the braces of such a file where they are.
30. A rule can move a comment to other code: `colon-spacing` when it swaps two comments between a name and its value. rasp formats such a file without the rule. A comment may only pass punctuation, such as a comma, a brace, `=` or an operator at the end of a line, and the type of its own property. A file with a comment on its own line between the modifier and the `val` of a constructor parameter, or between `)` and a return type, is left as it was with a message.
31. A comment at the end of the line of an item ends on its own line above the next item. `string-template-indent` does it after a multiline string, as in `""".trimIndent() // about s`, `multiline-expression-wrapping` after the comma of such an argument or parameter, and `semicolon` with `val r = 1; /* j */`. rasp keeps the comment behind its item. `rasp lint` reports the first of them, but not as a finding it can fix.
32. A block comment before an argument, parameter or entry on the same line ends behind the item before it: `foo(INTERFACE, /* isInner = */ false)` becomes `INTERFACE, // isInner =` with `false` on the next line. Found in 4 of 9,387 files. rasp puts the comment on its own line above its item, with the indent of that line.
33. Some rules reorder or remove code and leave its comment at other code. `class-signature` moves the call to the front of the super types, so `class A : B, /* about C */ C() {` becomes `C(), B /* about C */ {`. `modifier-order` and `annotation-ordering` do the same with a comment in or behind their list. `annotation-spacing` moves the comment above `@B` to the line above `@A`. `import-ordering` puts another import below a comment that stands directly above the first one, and `no-unused-imports` removes the import below a comment. rasp leaves the code at such a place as it is, applies the rule everywhere else, and `rasp lint` reports the finding as one it cannot fix. A comment with a blank line below it belongs to the file, not to the import. `no-empty-class-body` keeps the `{}` of such a class below a comment. A comment on its own line below a class without a body belongs to the code after it, not to the super types. `blank-line-before-imports` does not add that blank line below a comment at the start of a file.
34. A reason behind a directive, as in `/* ktlint-disable parameter-list-wrapping */ // TODO` on its own line below `@Stable`, ends as `@Stable // TODO`. Found in 2 of 9,387 files. rasp puts it on its own line above the annotations.
35. `no-single-line-block-comment` turns `/* ktlint-disable indent */` into a comment that ends with its line, which no longer disables anything. rasp keeps the comment, and `rasp lint` reports the finding as one it cannot fix.
36. ktlint replaces a `ktlint-disable` that covers a part of a file, such as one behind an import or `/* ktlint-disable indent */` with a later `/* ktlint-enable indent */`, by a `@file:Suppress` for the whole file. rasp keeps the comments, reports them, and does not change the code that they cover: the import, or everything up to the `ktlint-enable` or the end of the file. The rest of the file is formatted. Found in 1 of 98,000 files.
37. `comma-spacing` adds and removes spaces around a comma in the text of a KDoc. rasp reports it and leaves the comment as it is. Found in 13 of 98,000 files.
38. `indent` drops an empty line at the end of a raw string when the closing quotes stand at the start of their line: `"""`, `x`, an empty line and `""".trimIndent()`. The string then loses the line break at its end. rasp keeps the line and moves the quotes only.
39. ktlint does not see a section such as `[*.kt]` that stands directly behind a byte order mark at the start of `.editorconfig`, and uses its defaults. rasp reads the section.
40. `ktlint-suppression` removes a directive between a literal and a word together with the space before it, so `1L /* ktlint-enable */else` becomes `1Lelse`, which the Kotlin compiler refuses. rasp leaves a space there, and never writes a file in which any other rule joined the two.

When the result of all rules would change what a file means, rasp turns these rules off and then on again group by group, until only the rules that break the file are off: `string-template-indent`, `function-expression-body`, `multiline-expression-wrapping`, `annotation`, `multiline-if-else`, `if-else-bracing`, `no-unused-imports`, `lambda-return`, `unary-op-spacing`, `class-signature`, `no-unit-return`, `no-empty-class-body`, `string-template`, `curly-spacing`, `function-start-of-body-spacing`, `modifier-order`, `annotation-ordering`, `colon-spacing` and `when-entry-bracing`. `rasp lint` goes on reporting what such a rule would fix, with the note of ktlint that it can be corrected, although rasp leaves it. The result is formatted again until it stays the same. When nothing helps, the file is left as it was with a message.

Two effects of the official rules lose something and are the same in rasp:

- The annotation that replaces a `ktlint-disable` comment covers the whole statement or declaration. Code next to the comment that was reported before is then suppressed too. The annotation is visible in the diff.
- `indent` gives every line of a KDoc text without leading asterisks the same indent, so a code sample in such a comment loses its inner indent.

## Checks of the whole project

Formatting, both clippy runs, `rasp fmt --check` and `rasp --deny-warnings` pass. In the full test suite some tests of 4 files fail in the work environment, and the same tests fail there without this port:

- `grep_parity`, 4 tests: the ripgrep there is 14.1, the tests need 16.0.
- `oxlint_parity`, 2 tests: oxlint comes from npm there, and its help text names the program differently.
- `hostile_trees`, 1 test: it runs as root, so no file is unreadable.
- `helper_memory_limit`, 1 test: the stopped helper stays in the process list for about a second there.

Parity tests for other tools that are not installed there, such as SwiftLint and hadolint, return at once. They need a run in CI.

## Next

- `rasp lint` and `rasp fmt` are not yet 100 times as fast as ktlint.
- Thousands of chained operators, calls or lambdas in one expression take quadratic time: 2 to 4 seconds to format 8,000 of them. The limit on nesting refuses much longer ones at once.
- Custom rule sets, given to ktlint as jar files, are not supported.
