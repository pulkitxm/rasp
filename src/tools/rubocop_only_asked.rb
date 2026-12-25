
module KeepPermissions
  private

  def autocorrect; end
end

if RuboCop::Cop::Lint.const_defined?(:ScriptPermission)
  RuboCop::Cop::Lint::ScriptPermission.prepend(KeepPermissions)
end
FileUtils.touch(File.join(__dir__, 'asked'))
