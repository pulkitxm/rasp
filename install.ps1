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
  if ($keepPath) {
    if ($entries -notcontains $dir) {
      Write-Host "$dir is not on your user PATH; RASP_NO_MODIFY_PATH=$env:RASP_NO_MODIFY_PATH, so it was not changed."
      Write-Host "To use rasp in this terminal, run:  `$env:Path += ';$dir'"
    }
    return
  }
  if ($entries -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', (($entries + $dir) -join ';'), 'User')
    Write-Host "Added $dir to your user PATH."
  }
  if (@($env:Path -split ';') -notcontains $dir) {
    $env:Path = "$env:Path;$dir"
  }
}
