require 'json'
require 'stringio'

input = $stdin
request = JSON.parse(input.binmode.read.force_encoding(Encoding::UTF_8))

class BesideFile < Regexp
  def initialize(glob)
    @glob = glob
    super(Regexp.escape(glob))
  end

  def match?(path)
    RuboCop::PathUtil.match_path?(File.expand_path(@glob), path)
  end
end

module DefaultExcludes
  def make_excludes_absolute
    return super if loaded_path && File.basename(loaded_path).start_with?('.rubocop')

    each_key do |key|
      excluded = self[key]['Exclude'] if self[key].is_a?(Hash)
      excluded&.map! do |glob|
        relative = glob.is_a?(String) && !RuboCop::PathUtil.absolute?(glob)
        relative ? BesideFile.new(glob) : glob
      end
    end
  end
end

RuboCop::Config.prepend(DefaultExcludes)

refused = Hash.new do |known, config|
  RuboCop::ConfigLoader.configuration_from_file(config)
  known[config] = nil
rescue StandardError, SyntaxError, LoadError => e
  known[config] = { 'config' => config, 'reason' => e.message.gsub(/\e\[[\d;]*m/, '') }
end

output = $stdout
printed = File.join(__dir__, 'printed')
seconds = request['seconds']
turn = Mutex.new
started = nil
now = -> { Process.clock_gettime(Process::CLOCK_MONOTONIC) }
answers = File.open(File.join(__dir__, 'answers'), 'w')
answer = lambda do |result|
  answers.puts(JSON.generate(result))
  answers.flush
end

if seconds
  Thread.new do
    loop do
      sleep(0.05)
      turn.synchronize do
        if started && now.call - started > seconds
          answer.call('timed_out' => true)
          exit!(0)
        end
      end
    end
  end
end

request['files'].each do |path, text|
  turn.synchronize { started = now.call }
  $stdin = StringIO.new(text.b)
  $stdout = File.open(printed, 'w')
  name = File.join('.', File.basename(path))
  arguments = ['--fix-layout', '--force-exclusion', '--stderr', '--format=quiet', '--stdin', name]
  directory = File.absolute_path(File.dirname(path))
  refusal, status = Dir.chdir(directory) do
    RuboCop::PathUtil.reset_pwd if RuboCop::PathUtil.respond_to?(:reset_pwd)
    RuboCop::ConfigFinder.project_root = nil
    broken = refused[RuboCop::ConfigLoader.configuration_file_for(directory)]
    broken ? [broken, 2] : [nil, RuboCop::CLI.new.run(arguments)]
  end
  $stdout.close
  text = File.binread(printed).force_encoding(Encoding::UTF_8) if status <= 1
  turn.synchronize do
    started = nil
    answer.call(refusal ? { 'refused' => refusal } : { 'text' => status <= 1 ? text : nil })
  end
ensure
  $stdin = input
  $stdout = output
end

exit!(0)
