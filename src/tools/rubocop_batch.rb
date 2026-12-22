require 'json'
require 'stringio'

input = $stdin
output = $stdout
printed = File.join(__dir__, 'printed')
files = JSON.parse(input.binmode.read.force_encoding(Encoding::UTF_8))
formatted = files.map do |path, text|
  $stdin = StringIO.new(text.b)
  $stdout = File.open(printed, 'w')
  RuboCop::ConfigFinder.project_root = nil
  arguments = ['--fix-layout', '--stderr', '--format=quiet', '--stdin', path]
  status = Dir.chdir(File.dirname(path)) { RuboCop::CLI.new.run(arguments) }
  $stdout.close
  File.binread(printed).force_encoding(Encoding::UTF_8) if status <= 1
ensure
  $stdin = input
  $stdout = output
end
output.puts(JSON.generate(formatted))
