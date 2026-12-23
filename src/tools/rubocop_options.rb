if (root = ENV.delete('RASP_RUBOCOP_CACHE_ROOT'))
  ENV['RUBOCOP_CACHE_ROOT'] = root
else
  ENV.delete('RUBOCOP_CACHE_ROOT')
end

RaspOwn = true

module OwnCommand
  EVERYWHERE = %i[
    auto_gen_config auto_gen_enforced_style auto_gen_only_exclude auto_gen_timestamp
    autocorrect_all cache_root changed diff disable_uncorrectable display_only_correctable
    display_only_fail_level_offenses display_only_failed display_only_safe_correctable
    display_suppressed exclude_limit explain fail_fast init list_enabled_cops_for
    list_target_files lsp max_offenses_per_cop mcp memory no_exclude_limit offense_counts
    profile regenerate_todo report_unused_todo_entries show_cops show_docs_url verbose_version
    version
  ].freeze
  CHANGES = %i[parallel].freeze
  FIXES = %i[autocorrect fix_layout safe_autocorrect].freeze

  def validate_compatibility
    leave_layout_mode if COMMAND != :format && @options.key?(:fix_layout)
    ignored = EVERYWHERE + (COMMAND == :lint ? FIXES : CHANGES)
    ignored.each { |option| @options.delete(option) }
    @options[:formatters] = @options[:formatters].last(1) if @options[:formatters]
    if COMMAND == :format
      @options.delete(:lint)
      @options[:only] = @options[:only].grep(%r{\ALayout(?:/|\z)}) if @options[:only]
    end
    super
  end

  def leave_layout_mode
    @options.delete(:fix_layout)
    only = @options[:only] || []
    layout = only.rindex('Layout')
    only.delete_at(layout) if layout
    @options.delete(:only) if only.empty?
  end
end

RuboCop::OptionsValidator.prepend(OwnCommand)

module OwnPaths
  def parse(command_line)
    paths = command_line.reverse.take_while { |argument| !argument.start_with?('-') }
    @paths_given = command_line.include?('--stdin') ? 0 : paths.size
    super
  end

  private

  def return_path_given_to_changed(_paths); end

  def define_options
    given = @paths_given
    super.tap do |parser|
      parser.on('-h', '--help') {}
      parser.define_singleton_method(:parse!) do |arguments, **settings|
        super(arguments, **settings)
        arguments.replace(arguments.last(given)) if given
        arguments
      end
    end
  end
end

RuboCop::Options.prepend(OwnPaths)
