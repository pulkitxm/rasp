installed = Gem.path.map { |dir| File.join(dir, '') }
Gem::Specification.stubs.sort_by(&:full_name).each do |gem|
  home = gem.full_gem_path
  edited = installed.none? { |dir| home.start_with?(dir) }
  configs = edited ? Dir.glob('{*,config/**/*,lib/**/*}.{yml,yaml}', base: home).sort : []
  files = [gem.loaded_from, *configs.map { |name| File.join(home, name) }]
  times = files.map { |file| File.mtime(file).to_f if file && File.exist?(file) }
  puts [gem.full_name, *configs, *times].join(' ')
end
