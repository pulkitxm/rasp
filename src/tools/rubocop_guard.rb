module RuboCop
  class CLI
    module Command
    end
  end
end

module RaspGuard
  def run(env, name)
    return super if defined?(RaspOwn)

    raise RuboCop::Error,
          'rasp did not run RuboCop, because `.rubocop` or `RUBOCOP_OPTS` keeps it from reading what rasp passes to it'
  end
end

RuboCop::CLI::Command.singleton_class.prepend(RaspGuard)
