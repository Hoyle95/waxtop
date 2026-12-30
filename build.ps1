param([string[]]$Only = @('x64', 'arm64', 'x86'), [switch]$NoInstaller, [switch]$InstallerOnly)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$targets = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc'; x86 = 'i686-pc-windows-msvc' }
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$flags = '-C', 'target-feature=+crt-static', '--remap-path-prefix', "$env:USERPROFILE=home", '--remap-path-prefix', "$cargo\registry\src=crates", '--remap-path-prefix', "$PSScriptRoot=waxtop"
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
New-Item -ItemType Directory -Force dist\files | Out-Null
if (-not $InstallerOnly) {
    foreach ($name in $Only) {
        cargo build --release --target $targets[$name]
        if ($LASTEXITCODE) { exit $LASTEXITCODE }
        Copy-Item "target\$($targets[$name])\release\waxtop.exe" "dist\files\waxtop-$name.exe"
    }
}
foreach ($file in Get-ChildItem dist\files\*.exe) {
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($file.FullName))
    foreach ($path in $env:USERPROFILE, $env:USERPROFILE.Replace('\', '/'), "\$env:USERNAME\") { if ($text.IndexOf($path, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$($file.Name) contains the private path $path" } }
}
if ($NoInstaller) { exit }
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is needed: winget install JRSoftware.InnoSetup' }
& $iscc /Q installer\waxtop.iss
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Get-ChildItem dist\*.exe
