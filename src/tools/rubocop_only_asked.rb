module KeepPermissions
  private

  def autocorrect; end
end

RuboCop::Cop::Lint::ScriptPermission.prepend(KeepPermissions) if RuboCop::Cop::Lint.const_defined?(:ScriptPermission)
FileUtils.touch(File.join(__dir__, 'asked'))
