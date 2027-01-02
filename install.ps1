& {
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $repo = 'pulkitxm/rasp'
  $asset = 'rasp-x86_64-pc-windows-msvc.zip'
  $dir = if ($env:RASP_INSTALL_DIR) { $env:RASP_INSTALL_DIR } else { Join-Path $HOME '.rasp\bin' }

  $cpu = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
  if ($cpu -notin @('AMD64', 'ARM64')) {
    throw "rasp: unsupported CPU $cpu; use cargo install rasp-cli"
  }

  $keepPath = "$env:RASP_NO_MODIFY_PATH".Trim() -notin @('', '0', 'false', 'no', 'off')

  $tag = if ($env:RASP_VERSION -and $env:RASP_VERSION -cnotlike 'v*') { "v$env:RASP_VERSION" } else { $env:RASP_VERSION }
  $base = if ($tag) { "https://github.com/$repo/releases/download/$tag" } else { "https://github.com/$repo/releases/latest/download" }
  $limits = @{ TimeoutSec = 60 }
  if ((Get-Command Invoke-WebRequest).Parameters.ContainsKey('OperationTimeoutSeconds')) {
    $limits['OperationTimeoutSeconds'] = 60
  }
  $new = ''
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ("rasp-" + [Guid]::NewGuid())
  New-Item -ItemType Directory -Force -Path $tmp | Out-Null
  try {
    Write-Host "Downloading $asset"
    foreach ($file in @($asset, 'SHA256SUMS')) {
      for ($try = 1; ; $try++) {
        try {
          Invoke-WebRequest -UseBasicParsing -Uri "$base/$file" -OutFile (Join-Path $tmp $file) @limits
          break
        } catch {
          if ($try -eq 3) { throw "rasp: could not download $base/${file}: $($_.Exception.Message)" }
          Start-Sleep -Seconds $try
        }
      }
    }

    $line = Get-Content (Join-Path $tmp 'SHA256SUMS') | Where-Object { $_ -match "\s\*?$([regex]::Escape($asset))$" } | Select-Object -First 1
    $expected = if ($line) { ($line -split '\s+')[0].ToLowerInvariant() } else { '' }
    $actual = (Get-FileHash -Algorithm SHA256 -Path (Join-Path $tmp $asset)).Hash.ToLowerInvariant()
    if (-not $expected) {
      throw "rasp: $base/SHA256SUMS has no checksum for $asset; a proxy or a login page may have answered instead of GitHub"
    }
    if ($expected -ne $actual) {
      throw "rasp: checksum mismatch for ${asset}: the download is $actual, SHA256SUMS says $expected"
    }

    Expand-Archive -Force -Path (Join-Path $tmp $asset) -DestinationPath (Join-Path $tmp 'unpacked')
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $new = Join-Path $dir ".rasp.$PID.exe"
    Move-Item -Force -Path (Join-Path $tmp 'unpacked\rasp.exe') -Destination $new
    try {
      $version = & $new --version
      $runs = $LASTEXITCODE -eq 0 -and $version
    } catch {
      $runs = $false
    }
    if (-not $runs) {
      throw "rasp: the downloaded rasp does not run in $dir, so nothing was installed"
    }
    Move-Item -Force -Path $new -Destination (Join-Path $dir 'rasp.exe')
  } finally {
    Remove-Item -Recurse -Force -Path $tmp -ErrorAction SilentlyContinue
    if ($new) { Remove-Item -Force -Path $new -ErrorAction SilentlyContinue }
  }
  Write-Host "Installed $version to $(Join-Path $dir 'rasp.exe')"

  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  $entries = @($userPath -split ';' | Where-Object { $_ })
  $added = $entries -contains $dir
  if ($keepPath -and -not $added) {
    Write-Host "$dir is not on your user PATH; RASP_NO_MODIFY_PATH=$env:RASP_NO_MODIFY_PATH, so it was not changed."
  }
  if (-not $keepPath) {
    if (-not $added) {
      $entries += $dir
      $added = $true
      [Environment]::SetEnvironmentVariable('Path', ($entries -join ';'), 'User')
      Write-Host "Added $dir to your user PATH."
    }
    if (@($env:Path -split ';') -notcontains $dir) {
      $env:Path = "$env:Path;$dir"
    }
  }

  $program = Join-Path $dir 'rasp.exe'
  $first = {
    param($folders)
    foreach ($folder in @($folders | Where-Object { $_ })) {
      foreach ($kind in @('com', 'exe', 'bat', 'cmd')) {
        $file = $folder.Trim('"').TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar + "rasp.$kind"
        if ([IO.File]::Exists($file)) { return $file }
      }
    }
  }
  $another = {
    param($file)
    if (-not $file -or $file -eq $program) { return $false }
    try {
      (Get-FileHash -LiteralPath $file).Hash -ne (Get-FileHash -LiteralPath $program).Hash
    } catch {
      $true
    }
  }
  $about = {
    param($file)
    $ErrorActionPreference = 'SilentlyContinue'
    $said = try { @($null | & $file --version 2>$null)[0] } catch { '' }
    $global:LASTEXITCODE = 0
    if ($said -clike 'rasp *') { "$file ($said)" } else { "$file (version unknown)" }
  }
  $remedy = {
    param($file, $place)
    $folder = Split-Path $file
    $parent = Split-Path $folder
    $name = Split-Path -Leaf $folder
    if ($name -eq 'bin' -and [IO.File]::Exists("$parent/lib/rasp/rasp.nupkg")) {
      return 'remove that one as administrator:  choco uninstall rasp'
    }
    if ($name -eq 'shims' -and [IO.Directory]::Exists("$parent/apps/rasp")) {
      return 'remove that one:  scoop uninstall rasp'
    }
    if ($name -like 'Pulkitxm.Rasp_*' -or ($name -eq 'Links' -and (Test-Path -ErrorAction SilentlyContinue "$([WildcardPattern]::Escape($parent))/Packages/Pulkitxm.Rasp_*"))) {
      return 'remove that one:  winget uninstall Pulkitxm.Rasp'
    }
    if ([IO.Directory]::Exists("$folder/node_modules/@pulkitxm/rasp")) {
      return "remove that one:  npm uninstall -g --prefix `"$folder`" @pulkitxm/rasp"
    }
    $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    if ($folder -eq (Join-Path $cargo 'bin') -and (Select-String -Quiet -Pattern '^"rasp-cli ' -LiteralPath "$cargo/.crates.toml" -ErrorAction SilentlyContinue)) {
      return 'remove that one:  cargo uninstall rasp-cli'
    }
    "remove that one, or put $dir before $folder in the $place PATH"
  }

  $system = @([Environment]::GetEnvironmentVariable('Path', 'Machine') -split ';')
  $next = & $first ($system + $entries)
  $here = & $first ($env:Path -split ';')
  if (-not $added) {
    if (& $another $here) { Write-Host "For now, rasp still starts $(& $about $here)." }
    Write-Host "To use rasp in this terminal, run:  `$env:Path = '$dir;' + `$env:Path"
  } elseif (& $another $next) {
    $place = if (& $first $system) { 'system' } else { 'user' }
    Write-Host "But rasp still starts $(& $about $next), which comes first on PATH."
    Write-Host "To start the new one, $(& $remedy $next $place)"
  } elseif (& $another $here) {
    Write-Host "This terminal still starts $(& $about $here); a new terminal starts the new one."
  }
}
