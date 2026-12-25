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

module ReadOnce
  def configuration_from_file(file, **options)
    @read_once ||= {}
    @read_once[[Dir.pwd, file, options]] ||= super
  end
end

RuboCop::ConfigLoader.singleton_class.prepend(ReadOnce)

named = begin
  RuboCop::Options.new.parse(['--fix-layout']).first
rescue StandardError, LoadError
  {}
end

store_for = lambda do
  store = RuboCop::ConfigStore.new
  store.options_config = named[:config] if named[:config]
  store.force_default_config! if named[:force_default_config]
  store
end

config_of = lambda do |directory|
  next if named[:force_default_config]
  next File.absolute_path(named[:config]) if named[:config]

  RuboCop::ConfigLoader.configuration_file_for(directory)
end

refused = Hash.new do |known, config|
  if named[:config]
    store_for.call
  else
    RuboCop::ConfigLoader.configuration_from_file(config, check: true)
  end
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

included = lambda do |name|
  finder = RuboCop::TargetFinder.new(store_for.call)
  finder.find([name], :only_recognized_file_types).any?
rescue StandardError, LoadError
  true
end

format = lambda do |name, text, folder|
  turn.synchronize { started = now.call }
  SyntaxErrors.first = nil
  $stdin = StringIO.new(text.b)
  $stdout = $stderr
  source = File.open(printed, 'w')
  arguments = ['--fix-layout', '--force-exclusion', '--stderr', '--format=quiet', '--stdin', name]
  refusal, status = Dir.chdir(folder) do
    RuboCop::PathUtil.reset_pwd if RuboCop::PathUtil.respond_to?(:reset_pwd)
    RuboCop::ConfigFinder.project_root = nil
    config = config_of.call(File.absolute_path(File.dirname(name)))
    broken = refused[config] if config
    if broken
      [broken, 2]
    elsif included.call(name)
      $stdout = source
      [nil, RuboCop::CLI.new.run(arguments)]
    else
      source.write(text)
      [nil, 0]
    end
  end
  source.close
  turn.synchronize { started = nil }
  after = File.binread(printed).force_encoding(Encoding::UTF_8) if status <= 1
  [refusal, SyntaxErrors.first, after]
ensure
  $stdin = input
  $stdout = output
end

request['files'].each do |name, text, folder|
  refusal, broken, once = format.call(name, text, folder)
  piped = Gem.win_platform? ? once&.gsub("\r\n", "\n") : once
  tried = once && !broken && piped != text
  settled = tried && format.call(name, piped, folder) == [nil, nil, once]
  turn.synchronize do
    answer.call(
      if refusal
        { 'refused' => refusal }
      elsif broken
        { 'broken' => broken }
      else
        { (settled ? 'settled' : 'text') => once }
      end
    )
  end
end

exit!(0)
