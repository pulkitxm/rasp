# strict-finds-what-biome-finds

Planned for 0.3.0, released earlier if it is proven in time. On 16 public projects Biome 2.6.4 finds 5,479 things that rasp's strict preset (branch strict-means-strict-3, fcac868fe; build on it, or on strict-and-clean-2 once origin has it) does not: noUnusedVariables (1,974 places, 654 of them in files where rasp finds nothing), useImportType (1,050), noShadowRestrictedNames (163), noStaticOnlyClass (129), and smaller ones. 1,883 are ESLint comments that rasp obeys on purpose.
1. Repeat the comparison as eval and the branch do it, group by rule, and close the gaps from the largest down. Biome is MIT and Apache 2.0: its rules may be taken over with the licence notice, as the other copied rules in crates/rasp-oxc-linter are.
2. A name that begins with an underscore stays silent. False alarms are worse than a gap: read at least 30 findings of each new rule by hand.
3. Reading tags faster: src or crates, tags.rs reads attributes and text of tsx files byte by byte; with both comment rules on, react-admin needs 8 percent more than 0.1.9. Get below 0.1.9 with the same findings (bench row "check tsx cold").
4. lint in strict takes 1.6 to 4.6 times as long as without it: make a profile and repair the largest costs.
