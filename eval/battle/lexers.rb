require "digest"
require "json"
require "ripper"

SPACE = %i[on_sp on_nl on_ignored_nl on_semicolon].freeze
COMMENT = %i[on_comment on_embdoc on_embdoc_beg on_embdoc_end].freeze

def instructions(part)
  case part
  when Array
    return part.map { |inner| instructions(inner) } unless part[0] == "YARVInstructionSequence/SimpleDataFormat"

    body = part[13].reject { |step| step.is_a?(Integer) || step.to_s.start_with?("RUBY_EVENT") }
    instructions([part[5], *part[9..12], body])
  when Hash then part.transform_values { |inner| instructions(inner) }
  else part
  end
end

def compiled(source)
  Digest::SHA256.hexdigest(instructions(RubyVM::InstructionSequence.compile(source).to_a).inspect)
rescue SyntaxError
  nil
end

$stdin.each_line(chomp: true) do |path|
  source = File.binread(path).force_encoding("UTF-8").delete_prefix("\uFEFF").gsub(/\r\n?/, "\n")
  answer = { error: "does not parse" }
  if source.valid_encoding? && Ripper.sexp(source)
    tokens = Ripper.lex(source)
    comments, code = tokens.partition { |token| COMMENT.include?(token[1]) }
    kept = code.reject { |token| SPACE.include?(token[1]) }.map { |token| token[2] }
    answer = { tree: kept.join("\u0001"), comments: comments.map { |token| token[2] }, compiled: compiled(source) }
  end
  puts JSON.generate(answer)
  $stdout.flush
end
