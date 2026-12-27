# Problems that the Kotlin fuzz test found

Run 52065326187 on commit 55eee1071 (train-74), 8 shards of one hour, `changed_files_never_crash_or_lose_anything` in `crates/rasp-kotlin/tests/fuzz.rs`. Each problem has its message and, in the next line, the path, the settings and the source. rasp-kotlin is the same in reviewed-75, apart from what land-72 may have changed later.

## shard 0
7781112 changed files from 7162 sources in 4.0 thread hours, 25575 left as they were by the guard, 4 problems

the word sealed is gone: "object import devtgbotapitypes.sealed {}\n"
a.kts [] "object import devtgbotapitypes.\nsealed   {}"

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '1:1'
A.kt [("ktlint_code_style", "^,"), ("ktlint_experimental", "enabled"), ("ij_kotlin_packages_to_use_import_on_demand", "Composable, é")] "@file:Foo(\"\")/**/@file:[B]"

the word let is gone: "val a = `let` { 1 }\n"
A.kt [("ktlint_enum_entry_name_casing", "true"), ("ktlint_experimental", "enabled")] "val a=`let`{return@`let`1}"

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '1:1'
A.kt [("ktlint_function_naming_ignore_when_annotated_with", "false"), ("ktlint_experimental", "enabled"), ("end_of_line", "3")] "@file:A@file:[Y]"
## shard 1
8273317 changed files from 7162 sources in 4.0 thread hours, 27068 left as they were by the guard, 4 problems

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '2:5'
A.kt [("ij_kotlin_indent_before_arrow_on_new_line", "40"), ("ktlint_experimental", "enabled")] "class A{val x=foo(@Foo(\"\")bar(),@Foo(\"\")bar())\n    @getFoo(\"\")@set:[B]@param:Bar var k1}class B<@Foo(\"\")U>@Foo()(@Foo(\"\")a:Int):@Foo(\"\")H{@Foo(\"\")fun ()}"

a comment is gone or doubled: "import a.k3030k\n"
A.kt [("ktlint_standard_max-line-length", "ktlint_official"), ("indent_style", "intellij_idea")] "import a.k3030k\nimport a.k3030k"

a comment is gone or doubled: "import b.k8988k\n"
a.kts [] "import b.k8988k\nimport b.k8988k"

the word let is gone: "val a = `let` { 1 }\n"
A.kt [("end_of_line", "0"), ("ktlint_standard", "^,"), ("ktlint_experimental", "enabled"), ("ktlint_standard_indent", "disabled")] "val a=`let`{return@`let`1}"
## shard 2
7746281 changed files from 7162 sources in 4.0 thread hours, 25760 left as they were by the guard, 4 problems

a comment is gone or doubled: "import io.kotest.k1135k.annotation.DisplayName\n"
A.kt [("ktlint_standard_indent", "*,|,java.**,|,^"), ("ij_kotlin_packages_to_use_import_on_demand", "100")] "import io.kotest.k1135k.annotation.DisplayName\nimport io.kotest.k1135k.annotation.DisplayName"

the word InlineQueries is gone: "package results/**/.import dev.InlineQueries.abstracts\n"
a.kts [] "package results/**/.import dev.\nInlineQueries.abstracts"

the word ReadOnlyComposable is gone: "Composable\nimport.ReadOnlyComposable //\n"
a.kts [] "Composable\nimport.\r\nReadOnlyComposable//"

the word let is gone: "val a =\n    `let` {\n        //\n        1\n    }\n"
A.kt [("ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than", "3"), ("ktlint_experimental", "enabled")] "val a=`let`{/**/return@`let`1}"
## shard 3
10574214 changed files from 7162 sources in 4.0 thread hours, 34854 left as they were by the guard, 4 problems

the word indent is gone: "/**/@Suppress(\"ktlint\")class\n A"
A.kt [("ktlint_function_signature_rule_force_multiline_when_parameter_count_greater_or_equal_than", "3")] "/**/@Suppress(\"ktlint:indent\")class//ktlint-disable\n A"

the word else is gone: "{\n    {\n        {\ ... a.kts [] "{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{{}\n   {TIOCGWINSZ=when{PlatformisSPARC()->0x40087468L/*ktlint-enable*/else->0x00005413L}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}}/**/}}}}}}}}}}}}}}}}}}}"

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '1:1'
A.kt [("ktlint_experimental", "enabled"), ("ij_kotlin_imports_layout", "-1"), ("indent_style", "lf")] "@file:A@file:[Y]"

the word InlineQueries is gone: "import dev\n    .inmo.tgbotapi.types.InlineQueries.InlineQueryResult.abstracts.*\n"
a.kts [] "import dev\r.inmo.tgbotapi.types.InlineQueries.InlineQueryResult.abstracts.*import dev\r.inmo.tgbotapi.types.InlineQueries.InlineQueryResult.abstracts.*"
## shard 4
12560702 changed files from 7162 sources in 4.0 thread hours, 41107 left as they were by the guard, 8 problems

a comment is gone or doubled: "//\nimport k8053k.B\n"
A.kt [("ktlint_standard_max-line-length", "")] "/**/import k8053k.B\nimport k8053k.B"

the word length is gone: "@Suppress(\"ktlint\")fun\n ()"
A.kt [] "@Suppress(\"ktlint:length\")fun//ktlint-disable\n ()"

the word indent is gone: "@Suppress(\"ktlint\")\nclass A"
A.kt [("ktlint_standard_indent", "tab"), ("end_of_line", ""), ("ktlint_ignore_back_ticked_identifier", "40")] "@Suppress(\"ktlint:indent\")//ktlint-disable\nclass A"

the word BaseRule is gone: "import io.gitlab\n    .arturbosch.detekt.api.BaseRule\n"
A.kt [] "import io.gitlab\r.arturbosch.detekt.api.BaseRule\nimport io.gitlab\r.arturbosch.detekt.api.BaseRule"

the word let is gone: "`let` { 1 }\n"
a.kts [("ktlint_standard_indent", "off"), ("ktlint_standard_indent", "0"), ("ktlint_experimental", "enabled")] "`let`{return@`let`1}"

the word indent is gone: "@Suppress(\"ktlint\")val x=(1)"
a.kts [("max_line_length", "space"), ("ktlint_code_style", "space")] "@Suppress(\"ktlint:indent\")val x=(1)//ktlint-disable"

a return is gone: "//\nvar String\n    set(value) {}\n\n//\nfun () { //\n    renderedCookie = Cookie\n}\n"
A.kt [("ktlint_experimental", "2")] "/**/var String\n    set(value){}\n/**/fun ():Unit{//\n //ktlint-disableno-unit-return\n     renderedCookie=Cookie}"

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '2:5'
A.kt [("ktlint_function_signature_body_expression_wrapping", "ktlint_official"), ("insert_final_newline", "off"), ("ktlint_enum_entry_name_casing", "日本"), ("ktlint_experimental", "enabled")] "class A{val x=foo(@Foo(\"\")bar(),@Foo(\"\")bar())\n    @getFoo(\"\")@set:[B]@param:Bar var k1}class B<@Foo(\"\")U>@Foo()(@Foo(\"\")a:Int):@Foo(\"\")H{@Foo(\"\")fun ()}"
## shard 5
7369390 changed files from 7162 sources in 4.0 thread hours, 24431 left as they were by the guard, 11 problems

the word indent is gone: "{\n} @Suppress(\"ktlint\") \n fun\n(){\n}\n"
a.kts [] "{}@Suppress(\"ktlint:indent\") \r\n fun //ktlint-disable\n(){}"

the word let is gone: "val a = `let` { 1 }\n"
A.kt [("ktlint_standard_indent", "tab"), ("ktlint_experimental", "enabled"), ("ktlint_enum_entry_name_casing", "2147483647"), ("ij_kotlin_line_break_after_multiline_when_entry", "-1")] "val a=`let`{return@`let`1}"

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '1:1'
a.kts [("indent_size", "100"), ("ktlint_standard", "99999999999999999999"), ("ij_kotlin_allow_trailing_comma_on_call_site", ""), ("ktlint_experimental", "enabled")] "@file:Foo(\"\")@file:[B]"

refused, Internal Error (rule 'standard:chain-method-continuation') at position '0:0'
A.kt [] "class Options(/**/size:Size=Size.ORIGINAL./***/val diskCacheKey:String)"

the word SerialName is gone: "import kotlinx\n    .serialization.SerialName\n\nclass GameHighScore\n"
A.kt [("ktlint_standard", "off"), ("ktlint_standard_indent", "2"), ("ktlint_standard", "default")] "import kotlinx\r.serialization.SerialName\nimport kotlinx\r.serialization.SerialName\n class GameHighScore"

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '1:1'
A.kt [("ktlint_experimental", "enabled"), ("ij_kotlin_allow_trailing_comma", "99999999999999999999")] "@file:A@file:[Y]fun ()"

the word C is gone: "packagea\n@Suppress(\"ktlint:standard:max-line-length\")\nimport.C\n"
a.kts [("ij_kotlin_packages_to_use_import_on_demand", "日本"), ("ktlint_standard_max-line-length", "android_studio"), ("ktlint_code_style", "multiline")] "packagea\nimport.//ktlint-disablemax-line-length\nC"

lint stopped, Internal Error (rule 'standard:annotation-ordering') at position '1:1'
A.kt [("ktlint_ignore_back_ticked_identifier", "0"), ("ktlint_standard_indent", "0"), ("tab_width", "always"), ("ktlint_experimental", "enabled")] "@file:A@file:[Y]"

the word indent is gone: "/**/@Suppress(\"ktlint\")class DefinitionOverrideException(msg:String)"
a.kts [("ij_kotlin_packages_to_use_import_on_demand", "|")] "/**/@Suppress(\"ktlint:indent\")class DefinitionOverrideException(msg:String)//ktlint-disable"

the word indent is gone: "inline@Suppress(\"ktlint\")fun<KAny>():TypeToken<Map<K>> =erasedCompTypeToken<Map<V"
A.kt [] "inline@Suppress//ktlint-disable\n(\"ktlint:indent\")fun<KAny>():TypeToken<Map<K>> =erasedCompTypeToken<Map<V"

a comment is gone or doubled: "import io.kotest.matchers.k6336k\n"
A.kt [("ij_kotlin_allow_trailing_comma", "1"), ("end_of_line", "1"), ("tab_width", ""), ("ktlint_ignore_back_ticked_identifier", "3")] "import io.kotest.matchers.k6336k\nimport io.kotest.matchers.k6336k"
## shard 6
8538215 changed files from 7162 sources in 4.0 thread hours, 27994 left as they were by the guard, 4 problems

refused, Internal Error (rule 'standard:chain-method-continuation') at position '0:0'
A.kt [] "interface ImageResult/**/class SuccessResult(/**/dataSource:DataSource=DataSource.MEMORY./***/val isPlaceholderCachedfalse){fun ()}/**/"

the word indent is gone: "class PublicMessageInteractionResponse(\n    @Suppress(\"ktlint\")applicationId: Snowflake,\n) : (message),\n    PublicMessageInteractionResponseBehavior {\n    fun (strategy: EntitySupplyStrategy<*>) = PublicMessageInteractionResponse(message, /**/applicationIdsupply())\n}\n"
A.kt [("ktlint_function_signature_body_expression_wrapping", "")] "class PublicMessageInteractionResponse(\n    @Suppress(\"ktlint:indent\")applicationId://ktlint-disable\nSnowflake):(message),PublicMessageInteractionResponseBehavior{fun (strategy:EntitySupplyStrategy<*>)=PublicMessageInteractionResponse(message,/**/applicationIdsupply())}"

the word let is gone: "val a = `let` { 1 }\n"
A.kt [("ktlint_experimental", "enabled"), ("ij_kotlin_indent_before_arrow_on_new_line", "Composable, é")] "val a=`let`{return@`let`1}"

the word let is gone: "val a = `let` { 1 }\n"
A.kt [("ij_kotlin_line_break_after_multiline_when_entry", "99999999999999999999"), ("ktlint_experimental", "enabled"), ("ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than", "1")] "val a=`let`{return@`let`1}"
## shard 7
7629578 changed files from 7162 sources in 4.0 thread hours, 24925 left as they were by the guard, 4 problems

the word importDb is gone: "//\npackage a.import b.importDb\n"
a.kts [] "/**/package a.import b. \nimportDb"

the word alwaysTrue is gone: "import kotlin.reflect.jvm\n    .internal.impl.utils.alwaysTrue\n"
a.kts [("ij_kotlin_allow_trailing_comma", "2147483647"), ("ij_kotlin_imports_layout", "*,|,java.**,|,^"), ("ktlint_ignore_back_ticked_identifier", "lf")] "import kotlin.reflect.jvm\r.internal.impl.utils.alwaysTrue\nimport kotlin.reflect.jvm\r.internal.impl.utils.alwaysTrue"

the word Severity is gone: "import io.gitlab.arturbosch\n    .detekt.api.Severity\n"
A.kt [] "import io.gitlab.arturbosch\r.detekt.api.Severity\nimport io.gitlab.arturbosch\r.detekt.api.Severity"

the word public is gone: "package import dataframe.public\n"
a.kts [] "package  import dataframe.\npublic"
