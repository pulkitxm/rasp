require 'json'
require 'ripper'

SPACE = %i[on_sp on_nl on_ignored_nl on_semicolon].freeze
COMMENT = %i[on_comment on_embdoc on_embdoc_beg on_embdoc_end].freeze

$stdin.each_line(chomp: true) do |path|
  source = File.binread(path).force_encoding('UTF-8').delete_prefix("\uFEFF").gsub(/\r\n?/, "\n")
  answer = { error: 'does not parse' }
  if source.valid_encoding? && Ripper.sexp(source)
    tokens = Ripper.lex(source)
    comments, code = tokens.partition { |token| COMMENT.include?(token[1]) }
    kept = code.reject { |token| SPACE.include?(token[1]) }.map { |token| token[2] }
    answer = { tree: kept.join("\u0001"), comments: comments.map { |token| token[2] } }
  end
  puts JSON.generate(answer)
  $stdout.flush
end
