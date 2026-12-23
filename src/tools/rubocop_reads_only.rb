module ReadsOnly
  LEFT_OUT = %i[
    autocorrect autocorrect_all safe_autocorrect fix_layout disable_uncorrectable fail_fast
  ].freeze

  def initialize(options, config_store)
    left_out = options[:fix_layout] ? [*LEFT_OUT, :only] : LEFT_OUT
    super(options.reject { |name, _| left_out.include?(name) }, config_store)
  end
end

RuboCop::Runner.prepend(ReadsOnly)
