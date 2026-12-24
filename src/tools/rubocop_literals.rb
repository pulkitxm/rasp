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

module KeepBlockLocals
  module Spaces
    def on_block(node)
      super unless node.arguments.first&.shadowarg_type?
    end
  end

  module Lines
    def on_block(node)
      super unless node.arguments.any?(&:shadowarg_type?)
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
      before = $stdout
      $stdout = SourceOnly.target
      super
    ensure
      $stdout = before
    end
  end
end

module Unparsed
  class << self
    attr_reader :reason
    attr_accessor :read_as

    def forget
      @reason = @read_as = nil
    end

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

    def note(source)
      return if source.valid_syntax?

      told = source.diagnostics.find { |found| %i[error fatal].include?(found.level) }
      place = "#{told.location.line}:#{told.location.column + 1}: " if told
      message = told ? told.message : source.parser_error&.message
      @reason = "#{place}#{message} (read as Ruby #{source.ruby_version})"
      File.write(File.join(__dir__, 'unparsed'), @reason)
    end
  end

  module Version
    def target_ruby_version
      Unparsed.read_as || super
    end
  end

  module Inspect
    private

    def get_processed_source(file, *, **)
      source = super
      return source if source.valid_syntax? || !@options[:fix_layout] || Unparsed.read_as

      config = @config_store.for_file(file)
      return source unless RuboCop::TargetRuby.new(config).source.name == 'default'

      Unparsed.read_as = Unparsed.newer(source)
      return source unless Unparsed.read_as

      @mobilized_cop_classes = nil
      super
    end

    def inspect_file(processed_source, *)
      Unparsed.note(processed_source)
      super
    end
  end
end

SourceOnly.target = $stdout
$stdout = $stderr
RuboCop::CLI.prepend(SourceOnly::Run)
RuboCop::Runner.prepend(Unparsed::Inspect)
RuboCop::Config.prepend(Unparsed::Version)
RuboCop::CLI::Command::ExecuteRunner.prepend(SourceOnly::Print)
RuboCop::Cop::Layout::SpaceAroundBlockParameters.prepend(KeepBlockLocals::Spaces)
RuboCop::Cop::Layout::MultilineBlockLayout.prepend(KeepBlockLocals::Lines)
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
  LITERALS = [*KeepLiteralText::LITERALS, :int].freeze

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
    !corrected.valid_syntax? || (@options[:fix_layout] && shape(corrected.ast) != shape(source.ast))
  end

  def shape(node)
    return node unless node.is_a?(Parser::AST::Node)

    kept = LITERALS.include?(node.type) ? node.each_child_node(:begin) : node.children
    [LITERALS.include?(node.type) ? :literal : node.type, *kept.map { |child| shape(child) }]
  end
end

RuboCop::Cop::Base.prepend(KeepCode)
RuboCop::Cop::Style::NilComparison.prepend(KeepAssertions)
RuboCop::Cop::Style::NonNilCheck.prepend(KeepAssertions)
RuboCop::Cop::Style::RedundantRegexpEscape.prepend(KeepEscapedInterpolation)
RuboCop::Cop::Team.prepend(KeepValidSyntax)
