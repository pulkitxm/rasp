module RuboCop
  class CLI
    module Command
    end
  end
end

module RaspGuard
  def run(env, name)
    return super if defined?(RaspOwn)

    raise RuboCop::Error, 'RuboCop did not read what rasp passes to it, so rasp stopped it before it could write a file'
  end
end

RuboCop::CLI::Command.singleton_class.prepend(RaspGuard)
