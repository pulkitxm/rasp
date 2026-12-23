module ReadsOnly
  LEFT_OUT = %i[
    autocorrect autocorrect_all safe_autocorrect fix_layout disable_uncorrectable fail_fast
    display_only_fail_level_offenses display_only_correctable display_only_safe_correctable
  ].freeze

  def initialize(options, config_store)
    left_out = options[:fix_layout] ? [*LEFT_OUT, :only] : LEFT_OUT
    super(options.reject { |name, _| left_out.include?(name) }, config_store)
  end
end

RuboCop::Runner.prepend(ReadsOnly)
