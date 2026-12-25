module OnlyReport
  CORRECTS = %i[autocorrect safe_autocorrect autocorrect_all fix_layout disable_uncorrectable diff].freeze

  def validate_compatibility
    CORRECTS.each { |name| @options.delete(name) }
    super
  end
end

RuboCop::OptionsValidator.prepend(OnlyReport)
