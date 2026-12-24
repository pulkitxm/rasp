READ = [
  '{*,config/**/*,lib/**/*}.{yml,yaml}',
  'lib/rubocop*.rb',
  'lib/rubocop*/**/*.rb'
].freeze

installed = Gem.path.map { |dir| File.join(dir, '') }
Gem::Specification.stubs.sort_by(&:full_name).each do |gem|
  home = gem.full_gem_path
  edited = installed.none? { |dir| home.start_with?(dir) }
  read = edited ? Dir.glob(READ, File::FNM_DOTMATCH, base: home).uniq.sort : []
  files = [gem.loaded_from, *read.map { |name| File.join(home, name) }]
  times = files.map { |file| File.mtime(file).to_f if file && File.exist?(file) }
  puts [gem.full_name, *read, *times].join(' ')
end
