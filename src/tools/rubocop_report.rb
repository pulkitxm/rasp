module OnlyReport
  CORRECTS = %i[autocorrect safe_autocorrect fix_layout].freeze

  def validate_compatibility
    CORRECTS.each { |name| @options.delete(name) }
    super
  end
end

RuboCop::OptionsValidator.prepend(OnlyReport)
