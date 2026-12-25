module OnlyAsked
  LEFT_OUT = %i[
    auto_gen_config
    auto_gen_enforced_style
    auto_gen_only_exclude
    auto_gen_timestamp
    autocorrect_all
    diff
    disable_uncorrectable
    exclude_limit
    init
    list_target_files
    no_exclude_limit
    offense_counts
    output_path
    regenerate_todo
    show_cops
  ].freeze

  ONLY_WITHOUT_FIXES = %i[display_only_correctable display_only_safe_correctable].freeze

  def validate_compatibility
    LEFT_OUT.each { |name| @options.delete(name) }
    ONLY_WITHOUT_FIXES.each { |name| @options.delete(name) } if @options[:autocorrect]
    @options[:only] = layout_only if @options[:fix_layout]
    @options[:formatters] = @options[:formatters].last(1) if @options[:formatters]
    super
  end

  private

  def layout_only
    named = @options[:only].grep(%r{\ALayout/})
    named.empty? ? ['Layout'] : named
  end
end

RuboCop::OptionsValidator.prepend(OnlyAsked)
