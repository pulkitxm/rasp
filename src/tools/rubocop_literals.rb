module KeepLiteralText
  LITERALS = %i[str dstr xstr regexp sym dsym].freeze

  module TrailingWhitespace
    def add_offense(range, **options, &correction)
      return super unless correction

      super(range, **options) do |corrector|
        correction.call(corrector) unless in_literal?(range)
      end
    end

    private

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
      return super unless correction && range.source.match?(/^ *\t/)

      super(range, **options) do |corrector|
        attempt = RuboCop::Cop::Corrector.new(processed_source)
        correction.call(attempt)
        correction.call(corrector) if parse(attempt.process).ast == processed_source.ast
      end
    end
  end
end

module SourceOnly
  class << self
    attr_accessor :target, :unparsed, :newest
  end

  module Parse
    def investigate(source, **places)
      SourceOnly.unparsed ||= refusal(source) if places.fetch(:original, source).equal?(source)
      super
    end

    private

    def refusal(source)
      named = other_encoding(source.raw_source)
      return "the file names the encoding #{named}, and rasp formats only UTF-8" if named && !source.raw_source.ascii_only?
      return if source.valid_syntax?

      problem = source.diagnostics.find { |found| %i[error fatal].include?(found.level) }
      place = "line #{problem.location.line}: #{problem.message}" if problem
      version = "Ruby #{source.ruby_version}"
      version += " in UTF-8, not in #{named}" if place && named && !named.match?(/\A(ascii-8bit|binary)\z/i)
      "#{place || source.parser_error&.message || 'the file does not parse'} (read as #{version})"
    end

    def other_encoding(text)
      lines = text.dup.force_encoding(Encoding::UTF_8).scrub.lines.first(2)
      lines.map { |line| line[/\A\uFEFF?\s*#.*coding\s*[:=]\s*(?!utf-?8)([\w.-]+)/i, 1] }.compact.first
    end
  end

  module Newest
    NEWEST_OF_PARSER = 3.4

    def version
      return super unless SourceOnly.newest

      newest = self.class.supported_versions.max
      own = @config.respond_to?(:parser_engine) && @config.parser_engine == :parser_whitequark
      own ? [newest, NEWEST_OF_PARSER].min : newest
    end
  end

  module Run
    def run(*)
      before = $stdout
      SourceOnly.target = before
      $stdout = $stderr
      super
    ensure
      $stdout = before
    end
  end

  module Print
    def run
      return super unless formats?

      text = @options[:stdin].dup
      SourceOnly.unparsed = nil
      status = super
      if SourceOnly.unparsed
        first = SourceOnly.unparsed
        @options[:stdin] = text
        SourceOnly.unparsed = nil
        SourceOnly.newest = true
        begin
          status = super
        rescue StandardError, ScriptError
          SourceOnly.unparsed = first
        end
      end
      return status unless SourceOnly.unparsed

      $stderr.puts "Error: #{SourceOnly.unparsed}"
      RuboCop::CLI::STATUS_ERROR
    ensure
      SourceOnly.newest = nil
    end

    private

    def formats?
      @options[:fix_layout] && @options[:stdin]
    end

    def maybe_print_corrected_source
      before = $stdout
      return if formats? && SourceOnly.unparsed

      $stdout = SourceOnly.target
      super
    ensure
      $stdout = before
    end
  end
end

SourceOnly.target = $stdout
$stdout = $stderr
RuboCop::CLI.prepend(SourceOnly::Run)
RuboCop::Cop::Commissioner.prepend(SourceOnly::Parse)
RuboCop::TargetRuby.prepend(SourceOnly::Newest)
RuboCop::CLI::Command::ExecuteRunner.prepend(SourceOnly::Print)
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

module KeepCode
  WRONG = %w[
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

module KeepValidSyntax
  def collate_corrections(report, **options)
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

    corrected = source.class.new(corrector.rewrite, source.ruby_version, source.path)
    !corrected.valid_syntax?
  end
end

RuboCop::Cop::Base.prepend(KeepCode)
RuboCop::Cop::Style::NilComparison.prepend(KeepAssertions)
RuboCop::Cop::Style::NonNilCheck.prepend(KeepAssertions)
RuboCop::Cop::Style::RedundantRegexpEscape.prepend(KeepEscapedInterpolation)
RuboCop::Cop::Team.prepend(KeepValidSyntax)
