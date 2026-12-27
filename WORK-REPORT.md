NOT SAFE yet: the review still runs. The repairs below are done, their tests pass, and each test fails without its repair.

# RV74: review of land-74

## Repairs on this branch, one commit each

1. `src/deep_json.rs`: a `//` comment also ends at U+2028 and U+2029. Before, `//` and U+2028 in front of many brackets in biome.json hid them from the count of the depth, and the run ended with a stack overflow.
2. `src/env/mod.rs`: references of a .env file that multiply each other stop at 1 MiB for the whole file. Before, a file of 60 short lines filled the memory.
3. `src/env/dotenv.rs`: a value without quotes ends at its first ` #`, also after a tab. Before, `A=1<tab># one #two` was read as a longer value.
4. `src/i18n/splice.rs`: the comment behind a YAML value stays when the value is filled in. Before, it was deleted.
5. `src/i18n/write.rs`: only whole, valid tags are written raw into Android strings, and `&` in an address becomes `&amp;`. Before, the file could become invalid XML.
6. `src/schema/yaml.rs`: a YAML file without any text holds nothing to check, as on main. The batch reported `null` against the schema.
7. `src/migrate/mod.rs`: names and lines of the project reach the terminal with their control characters shown. Before, they were sent raw.
8. `src/pipeline/init.rs`: the branch in the workflow of `rasp init --ci github` is written so that YAML and the patterns of GitHub read exactly that branch. Before, a name with an unusual sign gave a workflow that does not parse, and `+` or a leading `!` meant something else.
9. `crates/rasp-oxc-formatter-css/src/format.rs`: an unclosed bracket is named at once, also when comments or texts hold closing brackets. Before, 401 times `/*)*/(` in SCSS never ended.
