require 'json'
require 'stringio'

RaspOwn = true

input = $stdin
request = JSON.parse(input.binmode.read.force_encoding(Encoding::UTF_8))

module ReadOnce
  def configuration_from_file(file, **options)
    @read_once ||= {}
    @read_once[[file, options]] ||= super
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

request['files'].each do |path, text|
  turn.synchronize { started = now.call }
  $stdin = StringIO.new(text.b)
  $stdout = $stderr
  source = File.open(printed, 'w')
  arguments = ['--fix-layout', '--force-exclusion', '--stderr', '--format=quiet', '--stdin', path]
  directory = File.absolute_path(File.dirname(path))
  config = config_of.call(directory)
  refusal = refused[config] if config
  status = 2
  if refusal.nil? && included.call(path)
    $stdout = source
    status = RuboCop::CLI.new.run(arguments)
  elsif refusal.nil?
    source.write(text)
    status = 0
  end
  source.close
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
