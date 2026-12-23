# frozen_string_literal: true

require 'json'
module App
  class User < Base
    include Comparable
    attr_accessor :name, :age
    CONST = %w[a b c].freeze
    def initialize(name, age: 3, *rest, **opts, &block) # tail
      @name, @age = name, age
      super()
    end
    def <=>(other) = age <=> other.age
    def self.build(h) ; new(h[:name], :age => h['age']) end
    private
    def helper?
      return if name.nil? && !age
      items.map { |x| x * 2 }.select do |y| y > 1 end
      case name when 'a', /b\/c#{1}/i then 1 else 2 end
      begin; risky; rescue ArgumentError, IOError => e; puts "x #{e.message}" ; ensure done end
      a = b ? c : d ; a ||= 5 unless e
      while a < 3 do a += 1 end
      text = <<~HEREDOC
        hello #{name}
          more
      HEREDOC
      hash = { a: 1, 'b' => 2, "c d": 3, **other }
      call arg, key: 1 do |x, (y, z), k: 2| x end
      ->(x) { x + 1 }.call(1) ; proc { _1 + 2 } ; [1,2,3].each(&:to_s)
      case value
      in { name: String => n, age: Integer } if n then n
      in [1, *] | nil then 2
      end
      puts 'single', "double #{'nested'}", :"sym bol", ?c, 1_000, 0x1F, 1.5e3, 3r
    end
  end
end
=begin
block comment
=end
__END__
data here
