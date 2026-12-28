# frozen_string_literal: true

require 'json'

module App
  # Keeps values.
  class Store < Base
    include Enumerable
    LIMIT = 1_000 # the limit
    NAMES = %w[one two].freeze
    attr_reader :values, :name

    def initialize(values = {}, *rest, name: 'a', **options, &block)
      super()
      @values = values
      @name ||= name
      return unless block_given? && options[:run] != false

      rest.each_with_index { |(first, second), index| puts "#{first} #{index + 1}", second }
    end

    def get(key)
      @values.fetch(key) { nil }
    end

    def run(times = 2)
      times.times do |i|
        case i
        when 0, 1 then next
        when 2..4
          puts(i > 3 ? 'many' : 'few')
        else
          # nothing
        end
      end
      text = <<~TEXT
        many
          lines #{times}
      TEXT
      begin
        raise ArgumentError, text if text =~ /a+b/i
      rescue ArgumentError, KeyError => e
        warn e.message
      ensure
        @values[:done] = -> (a, b) { a**2 - -b }
      end
      while times > 0 do times -= 1 end
      { 'a' => 1, b: [1, 2], "c d": :"e f" }
        .select { |_, value| value }
        .map(&:first)
    end

    class << self
      private

      def self.empty?; true; end
    end
  end
end

__END__
data
