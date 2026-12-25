module OnlyAsked
  WRITES = %i[init auto_gen_config regenerate_todo output_path].freeze

  def validate_compatibility
    WRITES.each { |name| @options.delete(name) }
    @options[:formatters] = @options[:formatters].last(1) if @options[:formatters]
    super
  end
end

RuboCop::OptionsValidator.prepend(OnlyAsked)

