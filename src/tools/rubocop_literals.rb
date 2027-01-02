require 'strscan'

module Shape
  TEXTS = { str: :str, dstr: :str, xstr: :xstr, regexp: :regexp, sym: :sym, dsym: :sym }.freeze
  CONTROL = /(?:\\(?:c|C-|M-))+(?:\\[^\n]|[^\\\n])/.freeze
  OUTSIDE = /[^\\\[#(]+|#{CONTROL}|\\.|\(\?#(?:\\.|[^)\\])*\)|#[^\n]*/m.freeze
  INSIDE = /[^\\\[\]\n]+|#{CONTROL}|\\[^\n]/.freeze

  class << self
    def whole(source)
      [of(source.ast), Dedent.told(source.ast)]
    end

    def of(node)
      return node unless node.is_a?(Parser::AST::Node)
      return :int if node.type == :int
      return [TEXTS[node.type], *joined(node)] if TEXTS.key?(node.type)
      return [:str, *joined(node)] if sum?(node)
      return [:squish, *squished(node.children.first)] if squish?(node)

      [node.type, *node.children.map { |child| of(child) }]
    end

    def free_space?(node)
      node.type == :regexp && node.extended? && !space_counts?(node)
    end

    def squish?(node)
      node.type == :send && %i[squish squish!].include?(node.children[1]) && %i[str dstr].include?(node.receiver&.type)
    end

    private

    def space_counts?(node)
      parts = node.children[0...-1].flat_map { |part| pieces(part) }
      text = parts.map { |part| part.is_a?(String) ? part : 'x' }.join
      text.gsub(/\\./m, '').match?(/\(\?[a-z]*-[a-z]*x/) || class_over_lines?(StringScanner.new(text))
    end

    def class_over_lines?(text)
      depth = 0
      until text.eos?
        next if text.skip(depth.zero? ? OUTSIDE : INSIDE)
        return true if text.match?(/\[\^?\]/) || (depth.positive? && text.match?(/\\?\n/))

        sign = text.getch
        depth += 1 if sign == '['
        depth -= 1 if sign == ']' && depth.positive?
      end
      false
    end

    def joined(node)
      parts = pieces(node).reject { |part| part == '' }
      parts = parts.slice_when { |left, right| !left.is_a?(String) || !right.is_a?(String) }
      parts = parts.map { |part| part.first.is_a?(String) ? part.join : part.first }
      return parts unless free_space?(node)

      parts.map { |part| part.is_a?(String) ? part.gsub(/\n[ \t]+/, "\n") : part }
    end

    def pieces(node)
      case node.type
      when :str, :sym then [node.children.first.to_s.b]
      when :dstr, :dsym, :xstr, :regexp then node.children.flat_map { |child| pieces(child) }
      when :begin then text?(node.children) ? pieces(node.children.first) : [of(node)]
      when :send then pieces(node.children.first) + pieces(node.children.last)
      else [of(node)]
      end
    end

    def sum?(node)
      return false unless node.is_a?(Parser::AST::Node)
      return true if %i[str dstr].include?(node.type)

      left, name, right = node.children
      node.type == :send && name == :+ && sum?(left) && sum?(right)
    end

    def text?(children)
      children.size == 1 && %i[str dstr].include?(children.first.type)
    end

    def squished(text)
      parts = joined(text).map { |part| part.is_a?(String) ? part.gsub(/\s+/, ' ') : part }
      parts[0] = parts[0].lstrip if parts[0].is_a?(String)
      parts[-1] = parts[-1].rstrip if parts[-1].is_a?(String)
      parts.reject { |part| part == '' }
    end
  end
end

module Dedent
  CONTINUED = /(?<!\\)(?:\\\\)*\\\z/.freeze
  CODE = /\#\{[^}]*\}/.freeze
  ESCAPED = /\A\\([ \t]+)/.freeze
  WRITTEN_OUT = /\A\#\{'([ \t]*)[[:space:]]*'\}\z/.freeze
  READS_AS_BLANK = /\A[[:space:]]*(?:\\(?:[fnrstv]|x\h+|u(?:\h+|\{[\h ]*\})|[0-7]+|[[:space:]])[[:space:]]*)*\z/.freeze

  class << self
    def told(ast, without_code: false)
      heredocs = ast ? ast.each_node(:str, :dstr, :xstr).select(&:heredoc?) : []
      heredocs = heredocs.reject { |node| node.parent && Shape.squish?(node.parent) }.map { |node| kept(node) }
      without_code ? heredocs.map { |parts| masked(parts) } : heredocs
    end

    def misread?(ast)
      heredocs = ast ? ast.each_node(:str, :dstr, :xstr).select(&:heredoc?) : []
      heredocs.any? do |node|
        mark = node.source[/\A<<[~-]?(["'`]?)(.*)\1\z/m, 2].strip
        raw = inner_lines(node) { |text| raw?(text) }
        node.each_child_node(:begin).any? { |part| raw.include?(part.first_line) } ||
          (code_lines(node) + inner_lines(node)).any? do |line|
            node.source_range.source_buffer.source_line(line).strip == mark
          end
      end
    end

    def lost?(before, after)
      (before - after).any? { |parts| parts.first != [] }
    end

    def counts_blank_lines?(node)
      lines = text_lines(node)
      texts = lines.reject { |line| blank?(line) }
      without = lines.map { |line| blank?(line) ? '' : line }
      texts.empty? || texts.any?(CONTINUED) || widths(lines) != widths(without)
    end

    def body(node)
      body = node.loc.heredoc_body
      buffer = body.source_buffer
      first = body.line
      first -= 1 while first - 1 > node.first_line && buffer.source_line(first - 1).match?(CONTINUED)
      first == body.line ? body : buffer.line_range(first).join(body)
    end

    def reads_as_blank?(line)
      line.match?(READS_AS_BLANK)
    end

    def joins_a_literal?(node)
      node.parent&.dstr_type? || false
    end

    private

    def masked(part)
      return part.map { |inner| masked(inner) } if part.is_a?(Array)

      part.is_a?(String) ? part.gsub(CODE, "\#{}") : part
    end

    def kept(node)
      lines = text_lines(node)
      parts = indentation(node, lines)
      parts += [lines.map(&:lstrip)] if raw?(node)
      parts += [node.source, body(node).source] if joins_a_literal?(node)
      node.source.match?(/\s/) ? [node.source, *parts] : parts
    end

    def indentation(node, lines)
      whole = lines.map { |line| rest(line, 0) }
      return [whole, last_line(node)[/\A[ \t]*/]] if node.source.match?(/\A<<[^~-]/)
      return [whole, ''] if node.source.start_with?('<<-')

      is_raw = node.source.start_with?("<<~'")
      return [:continued, whole, *widths(lines)] if !is_raw && lines.any?(CONTINUED)

      old, new = widths(lines)
      limits = is_raw ? [new] : [old, new]
      limits.map { |limit| lines.map { |line| rest(line, limit) } }.uniq + ['']
    end

    def rest(line, limit)
      indent = line[/\A[ \t]*/]
      text = line[indent.size..-1]
      written = text[WRITTEN_OUT, 1]
      left = indent[cut(indent, limit)..-1] + written.to_s + text[ESCAPED, 1].to_s
      column = width(indent, 0)
      missing = limit - column
      return left unless text.start_with?('\\')

      is_blank = reads_as_blank?(text)
      tab_stop = column % 8 if missing.positive? && text.match?(/\A\\[tux0-7]/)
      missing.positive? || is_blank ? [left, missing, is_blank, tab_stop] : left
    end

    def last_line(node)
      node.source_range.source_buffer.source_line(node.loc.heredoc_end.line)
    end

    def blank?(line)
      line.match?(/\A[ \t]*\z/)
    end

    def code_lines(node)
      node.each_descendant(:begin).flat_map { |part| ((part.first_line + 1)..part.last_line).to_a }
    end

    def raw?(node)
      node.source.match?(/\A<<[~-]?'/)
    end

    def inner_lines(node, &wanted)
      inner = node.each_descendant(:str, :dstr, :xstr).select(&:heredoc?)
      inner = inner.select(&wanted) if wanted
      inner.flat_map { |text| (text.loc.heredoc_body.line..text.loc.heredoc_end.line).to_a }
    end

    def text_lines(node)
      lines = (body(node).line...node.loc.heredoc_end.line).to_a - code_lines(node) - inner_lines(node)
      lines.map { |line| node.source_range.source_buffer.source_line(line) }
    end

    def widths(lines)
      carried = 0
      found = lines.map do |line|
        indent = line[/\A[ \t]*/]
        whole = width(indent, carried)
        carried = blank?(line) ? whole : 0
        [whole, width(indent, 0)] unless blank?(line)
      end
      found.compact.transpose.map(&:min).then { |both| both.empty? ? [Float::INFINITY] * 2 : both }
    end

    def width(indent, start)
      indent.each_char.reduce(start) { |width, char| wider(width, char) }
    end

    def cut(indent, limit)
      width = 0
      indent.each_char.take_while { |char| (width = wider(width, char)) <= limit }.size
    end

    def wider(width, char)
      char == "\t" ? ((width / 8) + 1) * 8 : width + 1
    end
  end
end

module PlainHeredocs
  def delimiter?(delimiter)
    super && (!heredoc? || @indent != false || @end_delim == delimiter)
  end
end

module KeepLiteralText
  LITERALS = Shape::TEXTS.keys.freeze

  class << self
    def insides(ast)
      return [] unless ast

      nodes = ast.each_node(:regexp, :sym, :dsym, :xstr).select do |node|
        node.loc.respond_to?(:begin) && node.loc.begin && node.loc.end
      end
      nodes.reject! { |node| Shape.free_space?(node) }
      nodes.map { |node| node.loc.begin.end.join(node.loc.end.begin) }
    end
  end

  module Alignment
    private

    def inside_string_ranges(node)
      return super unless node.is_a?(Parser::AST::Node)

      heredocs = node.each_node(:str, :dstr, :xstr).select(&:heredoc?)
      super + KeepLiteralText.insides(node) + heredocs.map { |text| Dedent.body(text) }
    end
  end

  module IndentationStyle
    private

    def string_literal_ranges(ast)
      commands = ast ? ast.each_node(:xstr).select(&:heredoc?) : []
      super.to_a + KeepLiteralText.insides(ast) + commands.map { |node| node.loc.heredoc_body }
    end
  end

  module TrailingWhitespace
    def add_offense(range, **options, &correction)
      return super unless correction

      super(range, **options) do |corrector|
        correction.call(corrector) unless text?(range)
      end
    end

    private

    def text?(range)
      heredoc = find_heredoc(range.line)
      escaped?(range) || (heredoc ? blank_text?(range, heredoc) : in_literal?(range))
    end

    def escaped?(range)
      return false unless range.source_line[range.column - 1] == '\\'

      processed_source.comments.none? { |comment| comment.loc.expression.contains?(range) }
    end

    def blank_text?(range, heredoc)
      return true if Dedent.joins_a_literal?(heredoc)

      line = range.source_line
      return Dedent.reads_as_blank?(line) && Dedent.counts_blank_lines?(heredoc) if heredoc.source.start_with?('<<~')
      return false unless line.strip.empty?

      whitespace_is_indentation?(range, indent_level(heredoc.loc.heredoc_body.source))
    end

    def in_literal?(range)
      nodes = processed_source.ast ? processed_source.ast.each_node(*LITERALS) : []
      around = nodes.select do |node|
        node.loc.respond_to?(:begin) && node.loc.begin && node.source_range.contains?(range)
      end
      literal = around.min_by { |node| node.source_range.size }
      literal&.each_child_node(:begin)&.none? { |code| code.source_range.contains?(range) }
    end
  end

  module HeredocIndentation
    def add_offense(range, **options, &correction)
      return super unless correction

      super(range, **options) do |corrector|
        attempt = RuboCop::Cop::Corrector.new(processed_source)
        correction.call(attempt)
        correction.call(corrector) if same_text?(attempt.process)
      end
    end

    private

    def same_text?(code)
      Shape.whole(parse(code, processed_source.path)) == Shape.whole(processed_source)
    end

    def indented_body(node)
      lines = super.lines.zip(node.loc.heredoc_body.source.lines)
      lines.map { |line, before| before.chomp.empty? ? before : line }.join
    end
  end
end

module KeepBlockLocals
  module Spaces
    def on_block(node)
      super unless node.arguments.first&.shadowarg_type?
    end
  end

  module Lines
    private

    def args_on_beginning_line?(node)
      super || node.arguments.any?(&:shadowarg_type?)
    end

    def autocorrect(corrector, node)
      super unless comment_before_body?(node)
    end

    def comment_before_body?(node)
      return false unless node.arguments?

      head = node.loc.begin.join(node.arguments.source_range.end)
      processed_source.comments.any? { |comment| head.contains?(comment.source_range) }
    end
  end
end

module SourceOnly
  class << self
    attr_accessor :target, :data

    def with_data(text)
      written = data.to_s.b
      saved = written
      until text.b.end_with?(saved)
        shorter = saved.gsub("\r\n", "\n")
        raise 'RuboCop changed the data below __END__' if shorter == saved

        saved = shorter
      end
      (text.b.delete_suffix(saved) + written).force_encoding(text.encoding)
    end
  end

  module Run
    def run(*)
      before = $stdout
      SourceOnly.target = before
      SourceOnly.data = nil
      $stdout = $stderr
      super
    ensure
      $stdout = before
    end
  end

  module Print
    private

    def maybe_print_corrected_source
      return unless @options[:stdin]

      text = @options[:stdin]
      text = SourceOnly.with_data(text) if text.is_a?(String)
      $stderr.puts '', '=' * 20
      SourceOnly.target.print text
    end
  end

  module OneProcess
    private

    def warm_cache(*); end
  end
end

module NewerRuby
  class << self
    attr_accessor :read_as

    def newer(source)
      versions = RuboCop::TargetRuby.supported_versions.select { |version| version > source.ruby_version }
      known = versions.to_h { |version| [version, valid?(source, version)] }.compact
      known.key(true) || known.keys.last
    end

    def valid?(source, version)
      source.class.new(source.raw_source, version, source.path).valid_syntax?
    rescue ArgumentError, LoadError
      nil
    end
  end

  module Version
    def target_ruby_version
      NewerRuby.read_as || super
    end
  end

  module Inspect
    private

    def get_processed_source(file, *, **)
      source = super
      return source if source.valid_syntax? || !@options[:fix_layout] || NewerRuby.read_as

      config = @config_store.for_file(file)
      return source unless RuboCop::TargetRuby.new(config).source.name == 'default'

      NewerRuby.read_as = NewerRuby.newer(source)
      return source unless NewerRuby.read_as

      @mobilized_cop_classes = nil
      super
    end
  end
end

SourceOnly.target = $stdout
$stdout = $stderr
Parser::Lexer::Literal.prepend(PlainHeredocs)
RuboCop::CLI.prepend(SourceOnly::Run)
RuboCop::Runner.prepend(NewerRuby::Inspect)
RuboCop::Config.prepend(NewerRuby::Version)
RuboCop::CLI::Command::ExecuteRunner.prepend(SourceOnly::Print)
RuboCop::Runner.prepend(SourceOnly::OneProcess)
RuboCop::Cop::Layout::SpaceAroundBlockParameters.prepend(KeepBlockLocals::Spaces)
RuboCop::Cop::Layout::MultilineBlockLayout.prepend(KeepBlockLocals::Lines)
RuboCop::Cop::AlignmentCorrector.singleton_class.prepend(KeepLiteralText::Alignment)
RuboCop::Cop::Layout::IndentationStyle.prepend(KeepLiteralText::IndentationStyle)
RuboCop::Cop::Layout::TrailingWhitespace.prepend(KeepLiteralText::TrailingWhitespace)
RuboCop::Cop::Layout::HeredocIndentation.prepend(KeepLiteralText::HeredocIndentation)

module KeepEscapedInterpolation
  def add_offense(range, **options, &correction)
    before = range.source_buffer.source[range.begin_pos - 1]
    return super unless correction && before == '#'

    super(range, **options) { |corrector| corrector }
  end
end

module KeepAssertions
  def add_offense(range, **options, &correction)
    place = range.respond_to?(:source_range) ? range.source_range : range
    before = place.source_buffer.source[0...place.end_pos]
    asserts = before.match?(/\b(?:should|should_not|be)\s*(?:={2,3}|!=)(?:\s*nil)?\z/)
    return super unless correction && asserts

    super(range, **options) { |corrector| corrector }
  end
end

module KeepReturnedCalls
  VALUES = %i[array const dstr dsym false float hash int ivar lvar nil pair str sym true].freeze

  def add_offense(node, **options, &correction)
    return super if !correction || node.each_descendant.all? { |part| VALUES.include?(part.type) }

    super(node, **options) { |corrector| corrector }
  end
end

module KeepCode
  WRONG = %w[
    Lint/LiteralInInterpolation
    Lint/RedundantSplatExpansion
    Lint/UselessAccessModifier
    Lint/UselessAssignment
    Lint/Void
    Style/EvalWithLocation
    Style/FormatString
    Style/ParallelAssignment
  ].freeze

  def autocorrect_enabled?
    return super if cop_name.start_with?('Layout/')

    super && !WRONG.include?(cop_name) && cop_config['AutoCorrect'].to_s != 'contextual'
  end
end

module SyntaxErrors
  MARK = 'rasp-syntax-error: '.freeze
  OTHER = 'needs Ruby '.freeze
  UNREADABLE = 'unreadable: '.freeze
  CRASHED = 'crashed: '.freeze
  LOOPED = 'looped: '.freeze
  NESTED = 'a heredoc inside another one'.freeze

  class << self
    attr_accessor :first

    def note(source)
      return if first
      return note_text(NESTED) if Dedent.misread?(source.ast)
      return if source.valid_syntax?

      error = source.diagnostics.find { |found| %i[error fatal].include?(found.level) }
      place = error&.location
      message = (error || source.parser_error).message.gsub(/\s+/, ' ')
      version = version_of(source)
      self.first = if !error
                     "#{UNREADABLE}#{message}"
                   elsif version
                     "#{OTHER}#{version}"
                   else
                     [place.line, place.column + 1, " #{message}"].join(':')
                   end
      $stderr.puts "#{MARK}#{first}"
    end

    def note_crash(error)
      return if first || error.nil?

      message = error.to_s.gsub(/\s+/, ' ')
      self.first = if error.is_a?(RuboCop::Runner::InfiniteCorrectionLoop)
                     "#{LOOPED}#{message[/.* caused by (.+)/, 1] || 'a cop'}"
                   else
                     "#{CRASHED}#{message[/while (\S+) cop/, 1] || 'a cop'}"
                   end
      $stderr.puts "#{MARK}#{first}"
    end

    private

    def note_text(reason)
      self.first = "#{UNREADABLE}#{reason}"
      $stderr.puts "#{MARK}#{first}"
    end

    def version_of(source)
      older, newer = RuboCop::TargetRuby.supported_versions.partition do |version|
        version <= source.ruby_version
      end
      (newer + older.reverse).find do |version|
        version != source.ruby_version &&
          source.class.new(source.raw_source, version, source.path).valid_syntax?
      rescue StandardError, LoadError
        false
      end
    end
  end
end

module NoteSyntaxErrors
  def run(*)
    result = super
    SyntaxErrors.note_crash(errors.first) if @options[:fix_layout]
    result
  rescue RuboCop::Runner::InfiniteCorrectionLoop => e
    SyntaxErrors.note_crash(e)
    raise
  end

  private

  def inspect_file(processed_source, *)
    SyntaxErrors.note(processed_source)
    super
  end
end

module KeepValidSyntax
  def collate_corrections(report, **options)
    return RuboCop::Cop::Corrector.new(report.processed_source) if Dedent.misread?(report.processed_source.ast)

    @corrections_on_their_own = false
    corrector = super
    return corrector unless breaks?(report.processed_source, corrector)

    @corrections_on_their_own = report.processed_source
    corrector = super
    return corrector unless breaks?(report.processed_source, corrector)

    RuboCop::Cop::Corrector.new(report.processed_source)
  end

  private

  def each_corrector(report)
    source = @corrections_on_their_own
    return super unless source

    super { |corrector| yield corrector unless breaks?(source, corrector) }
  end

  def breaks?(source, corrector)
    return false if corrector.empty?
    return false if corrector.source_buffer.source != source.raw_source.gsub("\r\n", "\n")

    text = corrector.rewrite
    return true if encoding(text) != encoding(source.raw_source) || !text.b.end_with?(kept_data(source))

    corrected = source.class.new(text, source.ruby_version, source.path)
    return true if !corrected.valid_syntax? || data(corrected).bytesize > data(source).bytesize

    changes_text?(source, corrected)
  end

  def changes_text?(source, corrected)
    return Shape.whole(corrected) != Shape.whole(source) if @options[:fix_layout]

    before, after = [source, corrected].map { |code| Dedent.told(code.ast, without_code: true) }
    before.size == after.size ? before != after : Dedent.lost?(before, after)
  end

  def kept_data(source)
    kept = data(source)
    SourceOnly.data ||= kept if @options[:fix_layout]
    kept.gsub("\r\n", "\n")
  end

  def encoding(text)
    Parser::Source::Buffer.recognize_encoding(text.b) || Encoding::UTF_8
  rescue ArgumentError
    nil
  end

  def data(source)
    ends = source.tokens.map { |token| [token.pos.end_pos - 1, token.pos.begin_pos].max }
    code = ends.empty? ? 0 : source.buffer.line_for_position(ends.max)
    lines = source.raw_source.b.lines.drop(code)
    lines.drop_while { |line| !line.match?(/\A__END__\r?\n?\z/) }.join
  end
end

module OwnOptions
  OTHERS = %i[
    autocorrect_all auto_correct_all disable_uncorrectable fail_fast regenerate_todo
    auto_gen_config exclude_limit offense_counts auto_gen_timestamp auto_gen_enforced_style
    auto_gen_only_exclude
    display_only_fail_level_offenses display_only_correctable display_only_safe_correctable
  ].freeze

  def validate_compatibility
    OTHERS.each { |name| @options.delete(name) }
    if @options[:fix_layout]
      @options[:only] = ['Layout']
      @options.delete(:safe_autocorrect)
    end
    super
  end
end

RuboCop::OptionsValidator.prepend(OwnOptions)
RuboCop::Cop::Base.prepend(KeepCode)
RuboCop::Cop::Lint::TopLevelReturnWithArgument.prepend(KeepReturnedCalls)
RuboCop::Cop::Style::NilComparison.prepend(KeepAssertions)
RuboCop::Cop::Style::NonNilCheck.prepend(KeepAssertions)
RuboCop::Cop::Style::RedundantRegexpEscape.prepend(KeepEscapedInterpolation)
RuboCop::Cop::Team.prepend(KeepValidSyntax)
RuboCop::Runner.prepend(NoteSyntaxErrors)
