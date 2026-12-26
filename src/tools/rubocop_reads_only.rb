module ReadsOnly
  LEFT_OUT = %i[
    autocorrect autocorrect_all safe_autocorrect auto_correct auto_correct_all safe_auto_correct
    fix_layout disable_uncorrectable fail_fast
    auto_gen_config regenerate_todo
    display_only_fail_level_offenses display_only_correctable display_only_safe_correctable
  ].freeze

  private

  def act_on_options
    @options.delete(:only) if @options[:fix_layout]
    LEFT_OUT.each { |name| @options.delete(name) }
    super
  end
end

RuboCop::CLI.prepend(ReadsOnly)
