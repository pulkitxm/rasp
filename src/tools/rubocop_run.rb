start = ARGV.index { |argument| File.basename(argument) == File.basename(__FILE__) }
$stdout = STDOUT
$LOADED_FEATURES << File.expand_path(__FILE__)
RaspOwn = true
status = RuboCop::CLI.new.run(ARGV.drop(start + 1))
$stdout.flush
exit(status <= 1 ? status + 40 : status)
