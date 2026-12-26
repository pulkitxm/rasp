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

refused = Hash.new do |known, config|
  loaded = RuboCop::ConfigLoader.configuration_from_file(config, check: true)
  missing = Partial.refusal(loaded) if defined?(Partial)
  known[config] = missing && { 'config' => config, 'missing' => missing }
rescue StandardError, SyntaxError, LoadError => e
  known[config] = { 'config' => config, 'reason' => e.message.gsub(/\e\[[\d;]*m/, '') }
end

output = $stdout
printed = File.join(__dir__, 'printed')
seconds = request['seconds']
turn = Mutex.new
started = nil
progress = nil
Moment = Struct.new(:wall, :busy)
now = lambda do
  used = Process.times
  Moment.new(Process.clock_gettime(Process::CLOCK_MONOTONIC), used.utime + used.stime)
end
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
        next unless started

        moment = now.call
        overspent = moment.busy - started.busy > seconds
        progress = moment if moment.busy - progress.busy >= seconds / 100.0
        stuck = moment.wall - progress.wall > seconds || moment.wall - started.wall > seconds * 30
        next unless overspent || stuck

        answer.call(overspent ? { 'overspent' => true } : { 'timed_out' => true })
        exit!(0)
      end
    end
  end
end

included = lambda do |name, **options|
  finder = RuboCop::TargetFinder.new(RuboCop::ConfigStore.new, **options)
  finder.find([name], :only_recognized_file_types).any?
rescue StandardError, LoadError
  true
end

left_out = lambda do |folder, name|
  Dir.chdir(folder) do
    options = { force_exclusion: true }
    RuboCop::TargetFinder.new(RuboCop::ConfigStore.new, options).find([name], :all_file_types).empty?
  end
end

if request['asks']
  request['files'].each do |_, _, folder, name|
    turn.synchronize { progress = started = now.call }
    out = left_out.call(folder, name)
    turn.synchronize { answer.call('left_out' => out) }
  end
  exit!(0)
end

format = lambda do |path, text, folder, name|
  turn.synchronize { progress = started = now.call }
  SyntaxErrors.first = nil
  $stdin = StringIO.new(text.b)
  $stdout = $stderr
  source = File.open(printed, 'w')
  NewerRuby.read_as = nil
  arguments = ['--fix-layout', '--force-exclusion', '--stderr', '--format=quiet', '--stdin', name]
  directory = File.absolute_path(File.dirname(path))
  refusal, status = Dir.chdir(folder) do
    RuboCop::PathUtil.reset_pwd if RuboCop::PathUtil.respond_to?(:reset_pwd)
    RuboCop::ConfigFinder.project_root = nil
    config = RuboCop::ConfigLoader.configuration_file_for(directory)
    broken = refused[config]
    if broken&.key?('reason')
      [broken, 2]
    elsif !included.call(name, force_exclusion: !broken.nil?)
      source.write(text)
      [nil, 0]
    elsif broken
      [broken, 2]
    else
      $stdout = source
      status = RuboCop::CLI.new.run(arguments)
      missing = Partial.refusal(nil) if defined?(Partial) && status <= 1
      [missing && { 'config' => Partial.config_path || config, 'missing' => missing }, status]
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

request['files'].each do |path, text, folder, name|
  refusal, broken, once = format.call(path, text, folder, name)
  piped = Gem.win_platform? ? once&.gsub("\r\n", "\n") : once
  tried = once && !broken && piped != text
  settled = tried && format.call(path, piped, folder, name) == [nil, nil, once]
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
