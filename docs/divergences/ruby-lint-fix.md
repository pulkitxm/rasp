# Ruby: `lint --fix` leaves out corrections that change the program

Some corrections that RuboCop 1.93.0 calls safe delete code or change what it does. rasp reports these findings and leaves the code as written.

The specification below loses its assertion, and the settings file for Compass, which reads the local variables, loses its settings:

```ruby
result.should == 2
css_dir = "public/stylesheets"

# rubocop --autocorrect
result.should
"public/stylesheets"
```

- rasp applies no correction of a cop with `AutoCorrect: contextual`, such as `Lint/Void`, `Lint/UselessAssignment` or `Lint/UselessAccessModifier`. RuboCop itself holds these back in editors. The last one removes a whole line, and so empties the file `class A; private; X = 1; end`.
- `Style/EvalWithLocation` replaces the file name and the line that the code passes to `eval`. `Style/FormatString` turns `'%s %s' % %w[a b]` into a call with the variables `a` and `b`. `Lint/RedundantSplatExpansion` turns `1, *[2, 3]` into `1, [2, 3]`. `Style/ParallelAssignment` assigns the whole list to `a` in `(a,), b = [1, 2], 3`. rasp applies none of these.
- `Style/NilComparison` and `Style/NonNilCheck` turn `result.should == nil` into `result.should.nil?`, which checks nothing. rasp keeps a comparison after `should`, `should_not` and `be`.
- `Style/RedundantRegexpEscape` turns `/[^#\{b}]/` into `/[^#{b}]/`, where `#{` starts an interpolation. rasp keeps that backslash.
- When the corrections of a run would turn a file with valid syntax into one with a syntax error, rasp applies only those that keep the syntax valid.
