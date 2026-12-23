require 'json'

module Partial
  DIRECTIVES = [
    'Lint/CopDirectiveSyntax',
    'Lint/RedundantCopDisableDirective',
    'Lint/RedundantCopEnableDirective',
    'Migration/DepartmentName'
  ].freeze
  OWN_COPS_ONLY = {
    'rubocop-capybara' => [],
    'rubocop-factory_bot' => [],
    'rubocop-graphql' => [],
    'rubocop-i18n' => [],
    'rubocop-md' => [],
    'rubocop-minitest' => [],
    'rubocop-packaging' => [],
    'rubocop-performance' => [],
    'rubocop-rails' => [
      'Lint/NumberConversion',
      'Lint/RedundantSafeNavigation',
      'Lint/SafeNavigationChain',
      'Lint/UselessAccessModifier',
      'Lint/UselessMethodDefinition',
      'Style/AndOr',
      'Style/CollectionCompact',
      'Style/FormatStringToken',
      'Style/HashExcept',
      'Style/InverseMethods',
      'Style/InvertibleUnlessCondition',
      'Style/SymbolProc'
    ],
    'rubocop-rake' => [],
    'rubocop-rspec' => ['Metrics/BlockLength'],
    'rubocop-rspec_rails' => [],
    'rubocop-require_tools' => [],
    'rubocop-sequel' => [],
    'rubocop-sorbet' => ['Layout/LeadingCommentSpace', 'Lint/SelfAssignment'],
    'rubocop-thread_safety' => []
  }.freeze
  DEPARTMENTS = {
    'Capybara' => 'rubocop-capybara',
    'FactoryBot' => 'rubocop-factory_bot',
    'GraphQL' => 'rubocop-graphql',
    'I18n' => 'rubocop-i18n',
    'Markdown' => 'rubocop-md',
    'Minitest' => 'rubocop-minitest',
    'Packaging' => 'rubocop-packaging',
    'Performance' => 'rubocop-performance',
    'RSpec' => 'rubocop-rspec',
    'RSpecRails' => 'rubocop-rspec_rails',
    'Rails' => 'rubocop-rails',
    'Rake' => 'rubocop-rake',
    'Require' => 'rubocop-require_tools',
    'Sequel' => 'rubocop-sequel',
    'Sorbet' => 'rubocop-sorbet',
    'ThreadSafety' => 'rubocop-thread_safety'
  }.freeze
  RAILS_EXCLUDES = [
    '**/app/assets/**/*', 'bin/*', 'db/*schema.rb', 'log/**/*', 'public/**/*', 'storage/**/*'
  ].freeze

  class << self
    def missing
      @missing ||= []
    end

    def unlisted
      @unlisted ||= []
    end

    def gems
      @gems ||= []
    end

    def note_unlisted(name)
      return if missing.include?(name)

      unlisted << name
      note(name)
    end

    def note(name)
      return if missing.include?(name)

      missing << name
      gems << name if name.start_with?('rubocop')
      like_rails if name == 'rubocop-rails'
      File.write(File.join(__dir__, 'missing'), JSON.generate(report))
    end

    def attempt(name, gem: false)
      gems << name if gem
      yield
    rescue ::LoadError, StandardError => e
      plugin = e.class.name == 'RuboCop::Plugin::LoadError'
      raise if e.is_a?(RuboCop::Error) && !plugin
      raise if e.is_a?(StandardError) && !plugin && missing.empty?

      note(e.path) if e.is_a?(::LoadError) && own_cops(e.path)
      told = " (#{e.message.lines.first.to_s.strip})" if name.start_with?('.') && e.is_a?(StandardError)
      note("#{name}#{told}")
      nil
    end

    def checks?(cop)
      own = missing.map { |name| own_cops(name) }
      missing.empty? || !(own.any?(&:nil?) || (DIRECTIVES + own.flatten).include?(cop))
    end

    def own_cops(name)
      OWN_COPS_ONLY[name.to_s.tr('/', '-')]
    end

    private

    def report
      own = missing.map { |name| own_cops(name) }
      {
        'missing' => missing,
        'gems' => (gems & missing).map { |name| name.tr('/', '-') } - unlisted,
        'key' => defined?(RuboCop::Plugin) ? 'plugins' : 'require',
        'unlisted' => unlisted,
        'skipped' => DIRECTIVES + own.compact.flatten,
        'syntax_only' => own.any?(&:nil?)
      }
    end

    def like_rails
      all = RuboCop::ConfigLoader.default_configuration['AllCops']
      excludes = RAILS_EXCLUDES.map { |glob| File.expand_path(glob) }
      all['Exclude'] = Array(all['Exclude']) | excludes
      all['ActiveSupportExtensionsEnabled'] = true
      RuboCop::Cop::Base.prepend(Migrated)
    end
  end

  module Migrated
    def relevant_file?(file)
      last = config.for_all_cops['MigratedSchemaVersion']
      version = File.basename(file.to_s)[/\d{14}/]
      super && !(last && version && version <= last.to_s)
    end
  end

  module Resolver
    def resolve_plugins(config, plugins)
      Array(plugins).flat_map do |plugin|
        name = plugin.is_a?(Hash) ? plugin.keys.first : plugin
        Array(Partial.attempt(name, gem: true) { super(config, [plugin]) })
      end
    end

    def resolve_requires(path, hash)
      features = Array(hash.delete('require'))
      features.select do |feature|
        Partial.attempt(feature) do
          super(path, hash.merge('require' => feature))
          true
        end
      end
    end

    def resolve_inheritance_from_gems(hash)
      gems = hash.delete('inherit_gem') || {}
      gems.each_pair do |name, config|
        Partial.attempt(name, gem: true) do
          hash['inherit_gem'] = { name => config }
          super(hash)
        end
      end
      hash.delete('inherit_gem')
    end
  end

  module Validator
    private

    def alert_about_unrecognized_cops(names)
      return if Partial.missing.any? { |name| Partial.own_cops(name).nil? }

      loaded = RuboCop::Cop::Registry.global.departments.map(&:to_s)
      absent = Partial::DEPARTMENTS.reject { |name, _| loaded.include?(name) }
      of_plugins, others = names.partition { |name| absent.key?(name.split('/').first) }
      if Partial.missing.empty?
        of_plugins.each { |name| Partial.note_unlisted(absent[name.split('/').first]) }
      end
      super(others)
    end
  end

  module Extracted
    def violated?
      return false unless super

      Partial.note_unlisted(gem)
      false
    end
  end
end

module Partial
  module Correction
    def autocorrect_enabled?
      super && Partial.checks?(cop_name)
    end
  end
end

RuboCop::Cop::Base.prepend(Partial::Correction)
RuboCop::ConfigLoaderResolver.prepend(Partial::Resolver)
RuboCop::ConfigValidator.prepend(Partial::Validator)
if defined?(RuboCop::ConfigObsoletion::ExtractedCop)
  RuboCop::ConfigObsoletion::ExtractedCop.prepend(Partial::Extracted)
end
