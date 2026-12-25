require 'json'

module Partial
  DIRECTIVES = [
    'Lint/CopDirectiveSyntax',
    'Lint/MissingCopEnableDirective',
    'Lint/RedundantCopDisableDirective',
    'Lint/RedundantCopEnableDirective',
    'Migration/DepartmentName',
    'Style/DirectiveScope',
    'Style/DisableCopsWithinSourceCodeDirective'
  ].freeze
  OWN_COPS_ONLY = {
    'rubocop-capybara' => [],
    'rubocop-factory_bot' => [],
    'rubocop-graphql' => [],
    'rubocop-i18n' => [],
    'rubocop-md' => ['Layout/LineLength'],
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
    'rubocop-sorbet' => [
      'Layout/LeadingCommentSpace', 'Lint/SelfAssignment', 'Lint/Void', 'Style/MutableConstant'
    ],
    'rubocop-thread_safety' => []
  }.freeze
  DEPARTMENTS = {
    'Capybara' => 'rubocop-capybara',
    'FactoryBot' => 'rubocop-factory_bot',
    'GetText' => 'rubocop-i18n',
    'GraphQL' => 'rubocop-graphql',
    'I18n' => 'rubocop-i18n',
    'Markdown' => 'rubocop-md',
    'Minitest' => 'rubocop-minitest',
    'Packaging' => 'rubocop-packaging',
    'Performance' => 'rubocop-performance',
    'RSpec' => 'rubocop-rspec',
    'RSpecRails' => 'rubocop-rspec_rails',
    'Rails' => 'rubocop-rails',
    'RailsI18n' => 'rubocop-i18n',
    'Rake' => 'rubocop-rake',
    'Require' => 'rubocop-require_tools',
    'Sequel' => 'rubocop-sequel',
    'Sorbet' => 'rubocop-sorbet',
    'ThreadSafety' => 'rubocop-thread_safety'
  }.freeze
  BROUGHT_ALONG = {
    'rubocop-capybara' => 'rubocop-rspec',
    'rubocop-factory_bot' => 'rubocop-rspec',
    'rubocop-rspec_rails' => 'rubocop-rspec'
  }.freeze
  NO_PLUGIN_YET = ['rubocop-require_tools'].freeze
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

    def present
      @present ||= []
    end

    def local
      @local ||= []
    end

    def without_code
      @without_code ||= []
    end

    def reasons
      @reasons ||= {}
    end

    def required
      @required ||= []
    end

    def shared
      @shared ||= []
    end

    def note_unlisted(name)
      return if missing.any? { |known| own_path?(name, known) }

      along = BROUGHT_ALONG[name]
      return if along && (required & missing).any? { |known| own_path?(along, known) }

      unlisted << name
      note(name)
    end

    def note(name)
      return if missing.include?(name)

      missing << name
      gems << name if name.match?(%r{\Arubocop-[^\s/]+\z}) || own_cops(name)
      like_rails if name.tr('/', '-') == 'rubocop-rails' && !(unlisted + local).include?(name)
      save
    end

    def note_shared(name)
      shared << name
      note(name)
      save
    end

    def attempt(name, gem: false)
      gems << name if gem
      yield
    rescue ::LoadError, StandardError => e
      raise if e.is_a?(::LoadError) && !absent?(e)

      plugin = e.class.name == 'RuboCop::Plugin::LoadError'
      raise if e.is_a?(RuboCop::Error) && !plugin
      raise if e.is_a?(StandardError) && !plugin && missing.empty?

      present << name if plugin && Gem.loaded_specs.key?(name)
      wanted = e.path.to_s if e.is_a?(::LoadError)
      gem_name = name.to_s.tr('/', '-')
      reason = [e, e.cause].find { |cause| cause.is_a?(Gem::ConflictError) || needs_more?(name, gem_name, cause) }
      reasons[name] = reason.message.lines.first.strip if reason
      no_file = e.message.lines.first.to_s.strip == "cannot load such file -- #{name}"
      without_code << gem_name if no_file && Gem::Specification.stubs_for(gem_name).any?
      note(wanted) if own_cops(wanted)
      named = plugin || reason || (wanted && (own_cops(name) || names?(name, wanted)))
      note(named ? name : "#{name} (#{e.message.lines.first.to_s.strip})")
      nil
    end

    def own_cops(name)
      OWN_COPS_ONLY[name.to_s.tr('/', '-')] unless (shared + local).include?(name)
    end

    def syntax_only?
      missing.any? { |name| own_cops(name).nil? }
    end

    def broken_syntax?(source, config)
      return true unless syntax_only? && RuboCop::TargetRuby.new(config).source.name == 'default'

      RuboCop::TargetRuby.supported_versions.none? do |version|
        RuboCop::ProcessedSource.new(source.raw_source, version, source.path).valid_syntax?
      rescue ArgumentError, ::LoadError
        false
      end
    end

    def skipped
      @known ||= RuboCop::Cop::Registry.global.map(&:cop_name)
      DIRECTIVES & @known | missing.flat_map { |name| own_cops(name).to_a }
    end

    def own_path?(name, path)
      path.to_s.tr('/', '-') == name.to_s.tr('/', '-')
    end

    def no_plugins
      (present & missing - local - reasons.keys).reject do |name|
        Gem.loaded_specs[name].metadata.key?('default_lint_roller_plugin')
      end
    end

    def installable
      names = (gems & missing).map { |name| name.tr('/', '-') }.uniq
      names - unlisted - present - local - without_code - reasons.keys.map { |name| name.tr('/', '-') }
    end

    def told(names)
      names.map { |name| reasons.key?(name) ? "#{name} (#{reasons[name]})" : name }
    end

    def blocking
      blockers.map { |name| name.tr('/', '-') }
    end

    def unexplained?
      explained = installable + present + without_code + reasons.keys.map { |name| name.tr('/', '-') }
      (blocking - explained).any?
    end

    def outdated
      (no_plugins - NO_PLUGIN_YET).select { |name| own_cops(name) }
    end

    def corrects?(cop)
      missing.empty? || !(unlisted.any? || syntax_only? || skipped.include?(cop))
    end

    def applies(config)
      return if config.nil? || missing.empty? || @config.equal?(config)

      @config = config
      save
    end

    def config_path
      @config&.loaded_path
    end

    def refusal(config)
      applies(config)
      report unless unlisted.empty? && blockers.empty?
    end

    private

    def needs_more?(name, gem_name, error)
      return false unless error.is_a?(::LoadError) && !error.is_a?(Gem::LoadError)

      path = error.path.to_s
      return false if path.empty? || own_path?(name, path) || names?(name, path) || own_cops(path)

      Gem::Specification.stubs_for(gem_name).any?
    end

    def names?(name, path)
      path.empty? || path.end_with?(name.delete_prefix('./'))
    end

    def blockers
      return [] if @config.nil?

      (missing - unlisted).select do |name|
        cops = own_cops(name)
        cops.nil? || cops.any? { |cop| cop.start_with?('Layout/') && @config.for_cop(cop)['Enabled'] }
      end
    end

    def absent?(error)
      return error.message.start_with?('cannot load such file') unless error.is_a?(Gem::LoadError)

      [error, error.cause].any? do |cause|
        cause.is_a?(Gem::MissingSpecError) || cause.is_a?(Gem::ConflictError)
      end
    end

    def save
      File.write(File.join(__dir__, 'missing'), JSON.generate(report))
    end

    def report
      {
        'missing' => told(missing),
        'gems' => installable,
        'outdated' => outdated,
        'no_plugins' => no_plugins - outdated,
        'key' => defined?(RuboCop::Plugin) ? 'plugins' : 'require',
        'unlisted' => unlisted,
        'skipped' => skipped,
        'syntax_only' => syntax_only?,
        'blockers' => told(blockers),
        'blocking' => blocking,
        'unexplained' => unexplained?
      }
    end

    def like_rails
      all = RuboCop::ConfigLoader.default_configuration['AllCops']
      excludes = RAILS_EXCLUDES.map { |glob| File.expand_path(glob) }
      all['Exclude'] = Array(all['Exclude']) | excludes
      all['ActiveSupportExtensionsEnabled'] = true
      all['MigratedSchemaVersion'] ||= '19700101000000'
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
        name, settings = plugin.is_a?(Hash) ? plugin.first : plugin
        path = (settings.is_a?(Hash) && settings['require_path']) || name
        gem = !name.to_s.match?(%r{\A[.~/]|\A[A-Za-z]:}) && Partial.own_path?(name, path)
        Partial.local << name unless gem
        Array(Partial.attempt(name, gem: gem) { super(config, [plugin]) })
      end
    end

    def resolve_requires(path, hash)
      features = Array(hash.delete('require'))
      Partial.required.concat(features)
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
        found = Partial.attempt(name, gem: true) do
          hash['inherit_gem'] = { name => config }
          super(hash)
          true
        end
        Partial.note_shared(name) unless found
      end
      hash.delete('inherit_gem')
    end
  end

  module Validator
    private

    def alert_about_unrecognized_cops(names)
      return if Partial.syntax_only?

      loaded = RuboCop::Cop::Registry.global.departments.map(&:to_s)
      there = loaded.map { |name| Partial::DEPARTMENTS[name.split('/').first] } - Partial.missing
      absent = Partial::DEPARTMENTS.reject { |_, gem| there.include?(gem) }
      of_plugins, others = names.partition { |name| absent.key?(name.split('/').first) }
      of_plugins.each { |name| Partial.note_unlisted(absent[name.split('/').first]) }
      super(others)
    end
  end

  module Extracted
    def violated?
      return false unless super

      Partial.note_unlisted(gem) unless Partial.syntax_only?
      false
    end
  end
end

module Partial
  module Correction
    def autocorrect_enabled?
      super && Partial.corrects?(cop_name)
    end
  end
end

module Partial
  module SyntaxOnly
    def mobilize(cop_classes, config, options = {})
      Partial.applies(config)
      return super unless Partial.syntax_only? && cop_classes.is_a?(RuboCop::Cop::Registry)

      new([RuboCop::Cop::Lint::Syntax.new(config, options)], config, options)
    end
  end

  module AnyRuby
    def on_other_file
      super if Partial.broken_syntax?(processed_source, config)
    end
  end
end

RuboCop::Cop::Base.prepend(Partial::Correction)
RuboCop::Cop::Lint::Syntax.prepend(Partial::AnyRuby)
RuboCop::Cop::Team.singleton_class.prepend(Partial::SyntaxOnly)
RuboCop::ConfigLoaderResolver.prepend(Partial::Resolver)
RuboCop::ConfigValidator.prepend(Partial::Validator)
if defined?(RuboCop::ConfigObsoletion::ExtractedCop)
  RuboCop::ConfigObsoletion::ExtractedCop.prepend(Partial::Extracted)
end
