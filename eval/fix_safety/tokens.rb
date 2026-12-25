require "digest"
require "ripper"

SKIPPED = %i[on_sp on_comment on_nl on_ignored_nl on_embdoc on_embdoc_beg on_embdoc_end].freeze

$stdin.each_line(chomp: true) do |path|
  source = File.binread(path).force_encoding("UTF-8")
  tokens = Ripper.sexp(source) && Ripper.lex(source)
  if tokens
    kept = tokens.reject { |token| SKIPPED.include?(token[1]) }.map { |token| [token[1], token[2]] }
    puts Digest::SHA256.hexdigest(Marshal.dump(kept))
  else
    puts "invalid"
  end
  $stdout.flush
end
