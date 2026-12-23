require 'json'

module Partial
  DIRECTIVES = ['Lint/RedundantCopDisableDirective', 'Lint/RedundantCopEnableDirective'].freeze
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
  RAILS_EXCLUDES = [
    '**/app/assets/**/*', 'bin/*', 'db/*schema.rb', 'log/**/*', 'public/**/*', 'storage/**/*'
  ].freeze

  class << self
    def missing
      @missing ||= []
    end

    def note(name)
      return if missing.include?(name)

      missing << name
      like_rails if name == 'rubocop-rails'
      File.write(File.join(__dir__, 'missing'), JSON.generate(report))
    end

    def attempt(name)
      yield
    rescue ::LoadError, NameError => e
      raise if e.is_a?(NameError) && missing.empty?

      nested = e.path if e.is_a?(::LoadError) && own_cops(e.path)
      note(nested || name)
      nil
    rescue RuboCop::Error => e
      raise unless e.class.name == 'RuboCop::Plugin::LoadError'

      note(name)
      nil
    end

    private

    def own_cops(name)
      OWN_COPS_ONLY[name.to_s.tr('/', '-')]
    end

    def report
      own = missing.map { |name| name.start_with?('.') ? [] : own_cops(name) }
      {
        'missing' => missing,
        'skipped' => DIRECTIVES + own.compact.flatten,
        'syntax_only' => own.any?(&:nil?)
      }
    end

    def like_rails
      all = RuboCop::ConfigLoader.default_configuration['AllCops']
      excludes = RAILS_EXCLUDES.map { |glob| File.expand_path(glob) }
      all['Exclude'] = Array(all['Exclude']) | excludes
      all['ActiveSupportExtensionsEnabled'] = true
    end
  end

  module Resolver
    def resolve_plugins(config, plugins)
      Array(plugins).flat_map do |plugin|
        name = plugin.is_a?(Hash) ? plugin.keys.first : plugin
        Array(Partial.attempt(name) { super(config, [plugin]) })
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
        Partial.attempt(name) do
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
      super if Partial.missing.empty?
    end
  end

  module Extracted
    def violated?
      Partial.missing.empty? && super
    end
  end
end

RuboCop::ConfigLoaderResolver.prepend(Partial::Resolver)
RuboCop::ConfigValidator.prepend(Partial::Validator)
if defined?(RuboCop::ConfigObsoletion::ExtractedCop)
  RuboCop::ConfigObsoletion::ExtractedCop.prepend(Partial::Extracted)
end
