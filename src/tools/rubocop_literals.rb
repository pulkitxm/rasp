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
    attr_accessor :target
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
    private

    def maybe_print_corrected_source
      return unless @options[:stdin]

      $stderr.puts '', '=' * 20
      SourceOnly.target.print @options[:stdin]
    end
  end

  module OneProcess
    private

    def warm_cache(*); end
  end
end

SourceOnly.target = $stdout
$stdout = $stderr
RuboCop::CLI.prepend(SourceOnly::Run)
RuboCop::CLI::Command::ExecuteRunner.prepend(SourceOnly::Print)
RuboCop::Runner.prepend(SourceOnly::OneProcess)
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

  class << self
    attr_accessor :first

    def note(source)
      return if first || source.valid_syntax?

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

    private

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
  private

  def inspect_file(processed_source, *)
    SyntaxErrors.note(processed_source)
    super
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
