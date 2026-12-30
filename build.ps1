$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$flags = '-C', 'target-feature=+crt-static', '--remap-path-prefix', "$env:USERPROFILE=home", '--remap-path-prefix', "$cargo\registry\src=crates", '--remap-path-prefix', "$PSScriptRoot=waxtop"
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
cargo build --release
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes("$PSScriptRoot\target\release\waxtop.exe"))
foreach ($path in $env:USERPROFILE, $env:USERPROFILE.Replace('\', '/'), "\$env:USERNAME\") { if ($text.IndexOf($path, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "waxtop.exe contains the private path $path" } }
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is needed: winget install JRSoftware.InnoSetup' }
& $iscc /Q installer\waxtop.iss
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Get-ChildItem dist
