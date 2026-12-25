module OnlyReport
  CORRECTS = %i[autocorrect safe_autocorrect autocorrect_all fix_layout disable_uncorrectable diff].freeze

  def initialize(options, *)
    CORRECTS.each { |name| options.delete(name) }
    super
  end
end

RuboCop::Runner.prepend(OnlyReport)
