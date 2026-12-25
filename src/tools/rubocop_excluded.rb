require 'json'

Encoding.default_external = Encoding::UTF_8
ENV['RUBOCOP_CACHE_ROOT'] = ENV.delete('RASP_RUBOCOP_CACHE_ROOT')
request = JSON.parse($stdin.binmode.read.force_encoding(Encoding::UTF_8))
RuboCop::ConfigLoader.ignore_parent_exclusion = request['ignore_parents']
config = RuboCop::ConfigStore.new.for_pwd
excluded = request['names'].map { |name| config.file_to_exclude?(name) }
File.write(File.join(__dir__, 'excluded'), JSON.generate(excluded))
exit!(0)
