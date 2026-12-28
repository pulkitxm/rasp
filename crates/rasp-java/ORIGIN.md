# Origin of the Checkstyle modules

Checkstyle is licensed under the LGPL 2.1. rasp links this crate into an MIT binary, so the crate
must not hold Checkstyle code. What it takes from Checkstyle is the public interface: module,
property and token names, default values, and which findings the official tool reports.

The behaviour of a module is described on its documentation page and shown by what the official
14.5.0 tool reports. The table at the end names both for every module that rasp has. `PARITY.md` says
that the built-in Google style was written from the public description and from the output of the
official binary. There is no record of how the other modules were written. The audit below looked
for signs of translation and found none. It compares code and cannot show what was read while the
code was written.

## Audit

Compared on 2026-12-23: the Rust files in `src/lint/checkstyle` with the Java files in
`checkstyle-14.5.0-sources.jar` from Maven Central, without the generated parser and the GUI.
"Ports" below are the parts of this crate that are declared translations, the PMD rules and the
formatter, which show what the same measures give for translated code.

| Measure                                                                           | Checkstyle modules | Ports                                 |
| --------------------------------------------------------------------------------- | -----------------: | ------------------------------------- |
| Messages that repeat an upstream message, ignoring quotes, case and the last stop |           0 of 367 | PMD: 178 of 308                       |
| Names of two words or more that the upstream project has too                      |              13.8% | PMD: 18.2%, google-java-format: 37.3% |
| The same against an unrelated project                                             |          PMD 11.8% | PMD against Checkstyle: 7.8%          |
| Names of three words or more that the upstream project has too                    |           7 of 155 | PMD: 36 of 355                        |
| Names shared with the Java classes of the same modules, file by file              |               3.8% | google-java-format: 30%               |

- Messages are compared with every Rust string of three words or more.
- Names are those of functions, variables, fields, parameters and constants, compared in one
  spelling, without public names and without names that more than eight upstream files use.
- With classes picked at random in place of the class of the same module, 1.1% of the names are
  shared.
- The seven shared names of three words or more are `is_else_if`, `is_empty_loop`,
  `is_lambda_parameter`, `is_static_final`, `should_be_final`, `unused_catch_parameter` and
  `unused_lambda_parameter`. Each says what the module or the Java construct is.
- Two messages are close to an upstream one, both a single short sentence: `IllegalToken` and
  `AvoidDoubleBraceInitialization`.
- Shared string literals are words of Java, Javadoc and HTML, names of annotations, properties and
  document types, and default regular expressions, which the documentation states.
- In 26 modules with three or more properties, 62% of the pairs of properties are read in the order
  in which the Java class declares them, and 61% in alphabetical order. Chance gives 50%.

Nine modules were also read side by side with their Java classes. `FallThrough`,
`NPathComplexity`, `SuppressWarningsHolder` and `VariableDeclarationUsageDistance` are built
differently. `AbbreviationAsWordInName`, `CustomImportOrder`, `DeclarationOrder`,
`EqualsAvoidNull` and `HiddenField` follow the logic of the class with other names and types. The
results agree down to details that the documentation does not state, such as the values of
`@SuppressWarnings` that are read. Those show in the output of the official tool, so comparing
outputs explains them, and reading the source would explain them too.

## Data

- `data/modules.txt` holds module names, kinds, property names and token names.
- `src/lint/checkstyle/project/sun.rs` holds the configuration of the `sun_checks.xml` that
  Checkstyle ships: its modules, except `MultiFileRegexpHeader`, mostly in the same order, with its
  property values. The messages in it are worded anew.

## Modules

The documentation addresses follow the pages in `src/site/xdoc` of the Checkstyle repository at the
tag `checkstyle-14.5.0`, from which the site is built. "Official output in tests" counts the
findings of the official tool for the module that are kept in `tests/checkstyle` and
`tests/projects/checkstyle`. A module with "none" has no such record in this repository. The
comparison over the corpus that `PARITY.md` reports is not kept in it.

A test fails when a module that rasp has is missing here.

| Module                                         | Documentation                                                                            | Official output in tests          |
| ---------------------------------------------- | ---------------------------------------------------------------------------------------- | --------------------------------- |
| AbbreviationAsWordInName                       | https://checkstyle.org/checks/naming/abbreviationaswordinname.html                       | 364 findings                      |
| AbstractClassName                              | https://checkstyle.org/checks/naming/abstractclassname.html                              | 32 findings                       |
| AnnotationLocation                             | https://checkstyle.org/checks/annotation/annotationlocation.html                         | 730 findings                      |
| AnnotationOnSameLine                           | https://checkstyle.org/checks/annotation/annotationonsameline.html                       | 72 findings                       |
| AnnotationUseStyle                             | https://checkstyle.org/checks/annotation/annotationusestyle.html                         | 514 findings                      |
| AnonInnerLength                                | https://checkstyle.org/checks/sizes/anoninnerlength.html                                 | none                              |
| ArrayBracketNoWhitespace                       | https://checkstyle.org/checks/whitespace/arraybracketnowhitespace.html                   | 11 findings                       |
| ArrayTrailingComma                             | https://checkstyle.org/checks/coding/arraytrailingcomma.html                             | none                              |
| ArrayTypeStyle                                 | https://checkstyle.org/checks/misc/arraytypestyle.html                                   | none                              |
| AtclauseOrder                                  | https://checkstyle.org/checks/javadoc/atclauseorder.html                                 | 88 findings                       |
| AvoidDoubleBraceInitialization                 | https://checkstyle.org/checks/coding/avoiddoublebraceinitialization.html                 | none                              |
| AvoidEscapedUnicodeCharacters                  | https://checkstyle.org/checks/misc/avoidescapedunicodecharacters.html                    | 834 findings                      |
| AvoidInlineConditionals                        | https://checkstyle.org/checks/coding/avoidinlineconditionals.html                        | none                              |
| AvoidModuleImport                              | https://checkstyle.org/checks/imports/avoidmoduleimport.html                             | 8 findings                        |
| AvoidNestedBlocks                              | https://checkstyle.org/checks/blocks/avoidnestedblocks.html                              | none                              |
| AvoidNoArgumentSuperConstructorCall            | https://checkstyle.org/checks/coding/avoidnoargumentsuperconstructorcall.html            | none                              |
| AvoidStarImport                                | https://checkstyle.org/checks/imports/avoidstarimport.html                               | none                              |
| AvoidStaticImport                              | https://checkstyle.org/checks/imports/avoidstaticimport.html                             | 1 findings                        |
| BeforeExecutionExclusionFileFilter             | https://checkstyle.org/filefilters/beforeexecutionexclusionfilefilter.html               | none                              |
| BooleanExpressionComplexity                    | https://checkstyle.org/checks/metrics/booleanexpressioncomplexity.html                   | 14 findings                       |
| CatchParameterName                             | https://checkstyle.org/checks/naming/catchparametername.html                             | 6 findings                        |
| Checker                                        | https://checkstyle.org/config.html#Checker                                               | configured, no finding of its own |
| ClassDataAbstractionCoupling                   | https://checkstyle.org/checks/metrics/classdataabstractioncoupling.html                  | 209 findings                      |
| ClassFanOutComplexity                          | https://checkstyle.org/checks/metrics/classfanoutcomplexity.html                         | 1438 findings                     |
| ClassMemberImpliedModifier                     | https://checkstyle.org/checks/modifier/classmemberimpliedmodifier.html                   | 126 findings                      |
| ClassTypeParameterName                         | https://checkstyle.org/checks/naming/classtypeparametername.html                         | 8 findings                        |
| CommentsIndentation                            | https://checkstyle.org/checks/misc/commentsindentation.html                              | 67 findings                       |
| ConstantName                                   | https://checkstyle.org/checks/naming/constantname.html                                   | 50 findings                       |
| ConstructorsDeclarationGrouping                | https://checkstyle.org/checks/coding/constructorsdeclarationgrouping.html                | 29 findings                       |
| CovariantEquals                                | https://checkstyle.org/checks/coding/covariantequals.html                                | none                              |
| CustomImportOrder                              | https://checkstyle.org/checks/imports/customimportorder.html                             | 195 findings                      |
| CyclomaticComplexity                           | https://checkstyle.org/checks/metrics/cyclomaticcomplexity.html                          | 294 findings                      |
| DeclarationOrder                               | https://checkstyle.org/checks/coding/declarationorder.html                               | none                              |
| DefaultComesLast                               | https://checkstyle.org/checks/coding/defaultcomeslast.html                               | none                              |
| DescendantToken                                | https://checkstyle.org/checks/misc/descendanttoken.html                                  | 90 findings                       |
| DesignForExtension                             | https://checkstyle.org/checks/design/designforextension.html                             | none                              |
| EmptyBlock                                     | https://checkstyle.org/checks/blocks/emptyblock.html                                     | none                              |
| EmptyCatchBlock                                | https://checkstyle.org/checks/blocks/emptycatchblock.html                                | 11 findings                       |
| EmptyForInitializerPad                         | https://checkstyle.org/checks/whitespace/emptyforinitializerpad.html                     | none                              |
| EmptyForIteratorPad                            | https://checkstyle.org/checks/whitespace/emptyforiteratorpad.html                        | none                              |
| EmptyLineSeparator                             | https://checkstyle.org/checks/whitespace/emptylineseparator.html                         | 618 findings                      |
| EmptyStatement                                 | https://checkstyle.org/checks/coding/emptystatement.html                                 | 9 findings                        |
| EqualsAvoidNull                                | https://checkstyle.org/checks/coding/equalsavoidnull.html                                | none                              |
| EqualsHashCode                                 | https://checkstyle.org/checks/coding/equalshashcode.html                                 | none                              |
| ExecutableStatementCount                       | https://checkstyle.org/checks/sizes/executablestatementcount.html                        | none                              |
| ExplicitInitialization                         | https://checkstyle.org/checks/coding/explicitinitialization.html                         | none                              |
| FallThrough                                    | https://checkstyle.org/checks/coding/fallthrough.html                                    | 85 findings                       |
| FileLength                                     | https://checkstyle.org/checks/sizes/filelength.html                                      | none                              |
| FileTabCharacter                               | https://checkstyle.org/checks/whitespace/filetabcharacter.html                           | 24 findings                       |
| FinalClass                                     | https://checkstyle.org/checks/design/finalclass.html                                     | none                              |
| FinalLocalVariable                             | https://checkstyle.org/checks/coding/finallocalvariable.html                             | 125 findings                      |
| FinalParameters                                | https://checkstyle.org/checks/misc/finalparameters.html                                  | none                              |
| FinalPatternVariable                           | https://checkstyle.org/checks/coding/finalpatternvariable.html                           | 69 findings                       |
| GenericWhitespace                              | https://checkstyle.org/checks/whitespace/genericwhitespace.html                          | none                              |
| GoogleMethodName                               | https://checkstyle.org/checks/naming/googlemethodname.html                               | 206 findings                      |
| GoogleNonConstantFieldName                     | https://checkstyle.org/checks/naming/googlenonconstantfieldname.html                     | 1015 findings                     |
| GoogleRightCurly                               | https://checkstyle.org/checks/blocks/googlerightcurly.html                               | 976 findings                      |
| Header                                         | https://checkstyle.org/checks/header/header.html                                         | 389 findings                      |
| HiddenField                                    | https://checkstyle.org/checks/coding/hiddenfield.html                                    | none                              |
| HideUtilityClassConstructor                    | https://checkstyle.org/checks/design/hideutilityclassconstructor.html                    | none                              |
| IllegalCatch                                   | https://checkstyle.org/checks/coding/illegalcatch.html                                   | none                              |
| IllegalIdentifierName                          | https://checkstyle.org/checks/naming/illegalidentifiername.html                          | 534 findings                      |
| IllegalImport                                  | https://checkstyle.org/checks/imports/illegalimport.html                                 | none                              |
| IllegalInstantiation                           | https://checkstyle.org/checks/coding/illegalinstantiation.html                           | none                              |
| IllegalThrows                                  | https://checkstyle.org/checks/coding/illegalthrows.html                                  | none                              |
| IllegalToken                                   | https://checkstyle.org/checks/coding/illegaltoken.html                                   | none                              |
| IllegalTokenText                               | https://checkstyle.org/checks/coding/illegaltokentext.html                               | 32 findings                       |
| IllegalType                                    | https://checkstyle.org/checks/coding/illegaltype.html                                    | none                              |
| ImportControl                                  | https://checkstyle.org/checks/imports/importcontrol.html                                 | 51 findings                       |
| ImportOrder                                    | https://checkstyle.org/checks/imports/importorder.html                                   | 262 findings                      |
| Indentation                                    | https://checkstyle.org/checks/misc/indentation.html                                      | 1503 findings                     |
| InnerAssignment                                | https://checkstyle.org/checks/coding/innerassignment.html                                | none                              |
| InnerTypeLast                                  | https://checkstyle.org/checks/design/innertypelast.html                                  | none                              |
| InterfaceIsType                                | https://checkstyle.org/checks/design/interfaceistype.html                                | none                              |
| InterfaceMemberImpliedModifier                 | https://checkstyle.org/checks/modifier/interfacememberimpliedmodifier.html               | 145 findings                      |
| InterfaceTypeParameterName                     | https://checkstyle.org/checks/naming/interfacetypeparametername.html                     | 4 findings                        |
| InvalidJavadocPosition                         | https://checkstyle.org/checks/javadoc/invalidjavadocposition.html                        | 5 findings                        |
| JavaNCSS                                       | https://checkstyle.org/checks/metrics/javancss.html                                      | 283 findings                      |
| JavadocBlockTagLocation                        | https://checkstyle.org/checks/javadoc/javadocblocktaglocation.html                       | 35 findings                       |
| JavadocContentLocation                         | https://checkstyle.org/checks/javadoc/javadoccontentlocation.html                        | 19 findings                       |
| JavadocLeadingAsteriskAlign                    | https://checkstyle.org/checks/javadoc/javadocleadingasteriskalign.html                   | 62 findings                       |
| JavadocMethod                                  | https://checkstyle.org/checks/javadoc/javadocmethod.html                                 | 1463 findings                     |
| JavadocMissingLeadingAsterisk                  | https://checkstyle.org/checks/javadoc/javadocmissingleadingasterisk.html                 | 56 findings                       |
| JavadocMissingWhitespaceAfterAsterisk          | https://checkstyle.org/checks/javadoc/javadocmissingwhitespaceafterasterisk.html         | 8 findings                        |
| JavadocPackage                                 | https://checkstyle.org/checks/javadoc/javadocpackage.html                                | none                              |
| JavadocParagraph                               | https://checkstyle.org/checks/javadoc/javadocparagraph.html                              | 84 findings                       |
| JavadocRegexp                                  | https://checkstyle.org/checks/javadoc/javadocregexp.html                                 | 46 findings                       |
| JavadocTagContinuationIndentation              | https://checkstyle.org/checks/javadoc/javadoctagcontinuationindentation.html             | 634 findings                      |
| JavadocType                                    | https://checkstyle.org/checks/javadoc/javadoctype.html                                   | 13 findings                       |
| JavadocVariable                                | https://checkstyle.org/checks/javadoc/javadocvariable.html                               | 7 findings                        |
| LambdaBodyLength                               | https://checkstyle.org/checks/sizes/lambdabodylength.html                                | none                              |
| LambdaParameterName                            | https://checkstyle.org/checks/naming/lambdaparametername.html                            | 9 findings                        |
| LeftCurly                                      | https://checkstyle.org/checks/blocks/leftcurly.html                                      | 1362 findings                     |
| LineEnding                                     | https://checkstyle.org/checks/misc/lineending.html                                       | none                              |
| LineLength                                     | https://checkstyle.org/checks/sizes/linelength.html                                      | 9 findings                        |
| LocalFinalVariableName                         | https://checkstyle.org/checks/naming/localfinalvariablename.html                         | 27 findings                       |
| LocalVariableName                              | https://checkstyle.org/checks/naming/localvariablename.html                              | 80 findings                       |
| MagicNumber                                    | https://checkstyle.org/checks/coding/magicnumber.html                                    | none                              |
| MatchXpath                                     | https://checkstyle.org/checks/coding/matchxpath.html                                     | 86 findings                       |
| MemberName                                     | https://checkstyle.org/checks/naming/membername.html                                     | 96 findings                       |
| MethodCount                                    | https://checkstyle.org/checks/sizes/methodcount.html                                     | none                              |
| MethodLength                                   | https://checkstyle.org/checks/sizes/methodlength.html                                    | none                              |
| MethodName                                     | https://checkstyle.org/checks/naming/methodname.html                                     | 130 findings                      |
| MethodParamPad                                 | https://checkstyle.org/checks/whitespace/methodparampad.html                             | none                              |
| MethodTypeParameterName                        | https://checkstyle.org/checks/naming/methodtypeparametername.html                        | 4 findings                        |
| MissingCtor                                    | https://checkstyle.org/checks/coding/missingctor.html                                    | 28 findings                       |
| MissingDeprecated                              | https://checkstyle.org/checks/annotation/missingdeprecated.html                          | 2 findings                        |
| MissingJavadocMethod                           | https://checkstyle.org/checks/javadoc/missingjavadocmethod.html                          | 5 findings                        |
| MissingJavadocPackage                          | https://checkstyle.org/checks/javadoc/missingjavadocpackage.html                         | none                              |
| MissingJavadocType                             | https://checkstyle.org/checks/javadoc/missingjavadoctype.html                            | 12 findings                       |
| MissingOverride                                | https://checkstyle.org/checks/annotation/missingoverride.html                            | 87 findings                       |
| MissingOverrideOnRecordAccessor                | https://checkstyle.org/checks/annotation/missingoverrideonrecordaccessor.html            | 2 findings                        |
| MissingSwitchDefault                           | https://checkstyle.org/checks/coding/missingswitchdefault.html                           | 105 findings                      |
| ModifiedControlVariable                        | https://checkstyle.org/checks/coding/modifiedcontrolvariable.html                        | 178 findings                      |
| ModifierOrder                                  | https://checkstyle.org/checks/modifier/modifierorder.html                                | 2 findings                        |
| ModuleDirectiveOrder                           | https://checkstyle.org/checks/modules/moduledirectiveorder.html                          | 13 findings                       |
| MultiFileRegexpHeader                          | https://checkstyle.org/checks/header/multifileregexpheader.html                          | none                              |
| MultilineCommentLeadingAsteriskPresence        | https://checkstyle.org/checks/misc/multilinecommentleadingasteriskpresence.html          | 16 findings                       |
| MultipleStringLiterals                         | https://checkstyle.org/checks/coding/multiplestringliterals.html                         | none                              |
| MultipleVariableDeclarations                   | https://checkstyle.org/checks/coding/multiplevariabledeclarations.html                   | 172 findings                      |
| MutableException                               | https://checkstyle.org/checks/design/mutableexception.html                               | none                              |
| NPathComplexity                                | https://checkstyle.org/checks/metrics/npathcomplexity.html                               | 124 findings                      |
| NeedBraces                                     | https://checkstyle.org/checks/blocks/needbraces.html                                     | 65 findings                       |
| NestedForDepth                                 | https://checkstyle.org/checks/coding/nestedfordepth.html                                 | none                              |
| NestedIfDepth                                  | https://checkstyle.org/checks/coding/nestedifdepth.html                                  | none                              |
| NestedTryDepth                                 | https://checkstyle.org/checks/coding/nestedtrydepth.html                                 | none                              |
| NewlineAtEndOfFile                             | https://checkstyle.org/checks/misc/newlineatendoffile.html                               | none                              |
| NoArrayTrailingComma                           | https://checkstyle.org/checks/coding/noarraytrailingcomma.html                           | none                              |
| NoClone                                        | https://checkstyle.org/checks/coding/noclone.html                                        | none                              |
| NoCodeInFile                                   | https://checkstyle.org/checks/misc/nocodeinfile.html                                     | none                              |
| NoEnumTrailingComma                            | https://checkstyle.org/checks/coding/noenumtrailingcomma.html                            | none                              |
| NoFinalizer                                    | https://checkstyle.org/checks/coding/nofinalizer.html                                    | none                              |
| NoLineWrap                                     | https://checkstyle.org/checks/whitespace/nolinewrap.html                                 | none                              |
| NoWhitespaceAfter                              | https://checkstyle.org/checks/whitespace/nowhitespaceafter.html                          | none                              |
| NoWhitespaceBefore                             | https://checkstyle.org/checks/whitespace/nowhitespacebefore.html                         | 14 findings                       |
| NoWhitespaceBeforeCaseDefaultColon             | https://checkstyle.org/checks/whitespace/nowhitespacebeforecasedefaultcolon.html         | none                              |
| NonEmptyAtclauseDescription                    | https://checkstyle.org/checks/javadoc/nonemptyatclausedescription.html                   | 675 findings                      |
| OneStatementPerLine                            | https://checkstyle.org/checks/coding/onestatementperline.html                            | 994 findings                      |
| OneTopLevelClass                               | https://checkstyle.org/checks/design/onetoplevelclass.html                               | 23 findings                       |
| OperatorWrap                                   | https://checkstyle.org/checks/whitespace/operatorwrap.html                               | 3 findings                        |
| OrderedProperties                              | https://checkstyle.org/checks/misc/orderedproperties.html                                | none                              |
| OuterTypeFilename                              | https://checkstyle.org/checks/misc/outertypefilename.html                                | 10 findings                       |
| OuterTypeNumber                                | https://checkstyle.org/checks/sizes/outertypenumber.html                                 | none                              |
| OverloadMethodsDeclarationOrder                | https://checkstyle.org/checks/coding/overloadmethodsdeclarationorder.html                | none                              |
| PackageAnnotation                              | https://checkstyle.org/checks/annotation/packageannotation.html                          | none                              |
| PackageDeclaration                             | https://checkstyle.org/checks/coding/packagedeclaration.html                             | 37 findings                       |
| PackageName                                    | https://checkstyle.org/checks/naming/packagename.html                                    | 2 findings                        |
| ParameterAssignment                            | https://checkstyle.org/checks/coding/parameterassignment.html                            | none                              |
| ParameterName                                  | https://checkstyle.org/checks/naming/parametername.html                                  | 149 findings                      |
| ParameterNumber                                | https://checkstyle.org/checks/sizes/parameternumber.html                                 | none                              |
| ParenPad                                       | https://checkstyle.org/checks/whitespace/parenpad.html                                   | none                              |
| PatternVariableAssignment                      | https://checkstyle.org/checks/coding/patternvariableassignment.html                      | 136 findings                      |
| PatternVariableName                            | https://checkstyle.org/checks/naming/patternvariablename.html                            | 15 findings                       |
| RecordComponentName                            | https://checkstyle.org/checks/naming/recordcomponentname.html                            | 6 findings                        |
| RecordComponentNumber                          | https://checkstyle.org/checks/sizes/recordcomponentnumber.html                           | none                              |
| RecordTypeParameterName                        | https://checkstyle.org/checks/naming/recordtypeparametername.html                        | 4 findings                        |
| RedundantImport                                | https://checkstyle.org/checks/imports/redundantimport.html                               | 1 findings                        |
| RedundantModifier                              | https://checkstyle.org/checks/modifier/redundantmodifier.html                            | 8 findings                        |
| Regexp                                         | https://checkstyle.org/checks/regexp/regexp.html                                         | none                              |
| RegexpHeader                                   | https://checkstyle.org/checks/header/regexpheader.html                                   | 1464 findings                     |
| RegexpMultiline                                | https://checkstyle.org/checks/regexp/regexpmultiline.html                                | none                              |
| RegexpOnFilename                               | https://checkstyle.org/checks/regexp/regexponfilename.html                               | none                              |
| RegexpSingleline                               | https://checkstyle.org/checks/regexp/regexpsingleline.html                               | 33 findings                       |
| RegexpSinglelineJava                           | https://checkstyle.org/checks/regexp/regexpsinglelinejava.html                           | none                              |
| RequireEmptyLineBeforeBlockTagGroup            | https://checkstyle.org/checks/javadoc/requireemptylinebeforeblocktaggroup.html           | 529 findings                      |
| RequireThis                                    | https://checkstyle.org/checks/coding/requirethis.html                                    | 1171 findings                     |
| ReturnCount                                    | https://checkstyle.org/checks/coding/returncount.html                                    | none                              |
| RightCurly                                     | https://checkstyle.org/checks/blocks/rightcurly.html                                     | none                              |
| SeparatorWrap                                  | https://checkstyle.org/checks/whitespace/separatorwrap.html                              | none                              |
| SeverityMatchFilter                            | https://checkstyle.org/filters/severitymatchfilter.html                                  | none                              |
| SimplifyBooleanExpression                      | https://checkstyle.org/checks/coding/simplifybooleanexpression.html                      | none                              |
| SimplifyBooleanReturn                          | https://checkstyle.org/checks/coding/simplifybooleanreturn.html                          | none                              |
| SingleLineJavadoc                              | https://checkstyle.org/checks/javadoc/singlelinejavadoc.html                             | 56 findings                       |
| SingleSpaceSeparator                           | https://checkstyle.org/checks/whitespace/singlespaceseparator.html                       | 33 findings                       |
| StaticVariableName                             | https://checkstyle.org/checks/naming/staticvariablename.html                             | 42 findings                       |
| StringLiteralEquality                          | https://checkstyle.org/checks/coding/stringliteralequality.html                          | none                              |
| SummaryJavadoc                                 | https://checkstyle.org/checks/javadoc/summaryjavadoc.html                                | 645 findings                      |
| SuperClone                                     | https://checkstyle.org/checks/coding/superclone.html                                     | none                              |
| SuperFinalize                                  | https://checkstyle.org/checks/coding/superfinalize.html                                  | none                              |
| SuppressWarnings                               | https://checkstyle.org/checks/annotation/suppresswarnings.html                           | 267 findings                      |
| SuppressWarningsFilter                         | https://checkstyle.org/filters/suppresswarningsfilter.html                               | none                              |
| SuppressWarningsHolder                         | https://checkstyle.org/checks/annotation/suppresswarningsholder.html                     | none                              |
| SuppressWithNearbyCommentFilter                | https://checkstyle.org/filters/suppresswithnearbycommentfilter.html                      | none                              |
| SuppressWithNearbyTextFilter                   | https://checkstyle.org/filters/suppresswithnearbytextfilter.html                         | none                              |
| SuppressWithPlainTextCommentFilter             | https://checkstyle.org/filters/suppresswithplaintextcommentfilter.html                   | none                              |
| SuppressionCommentFilter                       | https://checkstyle.org/filters/suppressioncommentfilter.html                             | none                              |
| SuppressionFilter                              | https://checkstyle.org/filters/suppressionfilter.html                                    | none                              |
| SuppressionSingleFilter                        | https://checkstyle.org/filters/suppressionsinglefilter.html                              | none                              |
| SuppressionXpathFilter                         | https://checkstyle.org/filters/suppressionxpathfilter.html                               | none                              |
| SuppressionXpathSingleFilter                   | https://checkstyle.org/filters/suppressionxpathsinglefilter.html                         | configured, no finding of its own |
| TextBlockGoogleStyleFormatting                 | https://checkstyle.org/checks/coding/textblockgooglestyleformatting.html                 | 114 findings                      |
| ThrowsCount                                    | https://checkstyle.org/checks/design/throwscount.html                                    | none                              |
| TodoComment                                    | https://checkstyle.org/checks/misc/todocomment.html                                      | 69 findings                       |
| TrailingComment                                | https://checkstyle.org/checks/misc/trailingcomment.html                                  | 4 findings                        |
| Translation                                    | https://checkstyle.org/checks/misc/translation.html                                      | none                              |
| TreeWalker                                     | https://checkstyle.org/config.html#TreeWalker                                            | configured, no finding of its own |
| TypeName                                       | https://checkstyle.org/checks/naming/typename.html                                       | 160 findings                      |
| TypecastParenPad                               | https://checkstyle.org/checks/whitespace/typecastparenpad.html                           | 2 findings                        |
| UncommentedMain                                | https://checkstyle.org/checks/misc/uncommentedmain.html                                  | 2 findings                        |
| UniqueProperties                               | https://checkstyle.org/checks/misc/uniqueproperties.html                                 | none                              |
| UnnecessaryNullCheckWithInstanceOf             | https://checkstyle.org/checks/coding/unnecessarynullcheckwithinstanceof.html             | 89 findings                       |
| UnnecessaryParentheses                         | https://checkstyle.org/checks/coding/unnecessaryparentheses.html                         | none                              |
| UnnecessarySemicolonAfterOuterTypeDeclaration  | https://checkstyle.org/checks/coding/unnecessarysemicolonafteroutertypedeclaration.html  | none                              |
| UnnecessarySemicolonAfterTypeMemberDeclaration | https://checkstyle.org/checks/coding/unnecessarysemicolonaftertypememberdeclaration.html | none                              |
| UnnecessarySemicolonInEnumeration              | https://checkstyle.org/checks/coding/unnecessarysemicoloninenumeration.html              | none                              |
| UnnecessarySemicolonInTryWithResources         | https://checkstyle.org/checks/coding/unnecessarysemicolonintrywithresources.html         | none                              |
| UnusedCatchParameterShouldBeUnnamed            | https://checkstyle.org/checks/coding/unusedcatchparametershouldbeunnamed.html            | 8 findings                        |
| UnusedImports                                  | https://checkstyle.org/checks/imports/unusedimports.html                                 | 82 findings                       |
| UnusedLambdaParameterShouldBeUnnamed           | https://checkstyle.org/checks/coding/unusedlambdaparametershouldbeunnamed.html           | 22 findings                       |
| UnusedLocalVariable                            | https://checkstyle.org/checks/coding/unusedlocalvariable.html                            | none                              |
| UpperEll                                       | https://checkstyle.org/checks/misc/upperell.html                                         | 293 findings                      |
| VariableDeclarationUsageDistance               | https://checkstyle.org/checks/coding/variabledeclarationusagedistance.html               | 4 findings                        |
| VisibilityModifier                             | https://checkstyle.org/checks/design/visibilitymodifier.html                             | none                              |
| WhenShouldBeUsed                               | https://checkstyle.org/checks/coding/whenshouldbeused.html                               | 24 findings                       |
| WhitespaceAfter                                | https://checkstyle.org/checks/whitespace/whitespaceafter.html                            | 20 findings                       |
| WhitespaceAround                               | https://checkstyle.org/checks/whitespace/whitespacearound.html                           | 134 findings                      |
| WhitespaceBeforeEmptyBody                      | https://checkstyle.org/checks/whitespace/whitespacebeforeemptybody.html                  | 62 findings                       |
| WriteTag                                       | https://checkstyle.org/checks/javadoc/writetag.html                                      | 85 findings                       |
