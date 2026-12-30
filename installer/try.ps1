param([int]$Machine)
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
New-Item -ItemType Directory -Force pictures | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
function Save-Screen($name) {
    $area = [Windows.Forms.SystemInformation]::VirtualScreen
    $image = New-Object Drawing.Bitmap $area.Width, $area.Height
    $drawing = [Drawing.Graphics]::FromImage($image)
    try { $drawing.CopyFromScreen($area.Left, $area.Top, 0, 0, $image.Size); $image.Save("$PWD\pictures\$name.png") } catch { Write-Warning "$_" }
}
"Windows $([Environment]::OSVersion.Version), explorer running: $([bool](Get-Process explorer -ErrorAction SilentlyContinue))"
$setup = Start-Process dist\Waxtop-Setup.exe '/VERYSILENT /SUPPRESSMSGBOXES /LOG=pictures\setup.log' -Wait -PassThru
if ($setup.ExitCode) { Get-Content pictures\setup.log; throw "the installer failed with $($setup.ExitCode)" }
$app = "$env:LOCALAPPDATA\Programs\Waxtop\Waxtop.exe"
if (-not (Test-Path $app)) { $app = "$env:ProgramFiles\Waxtop\Waxtop.exe" }
$bytes = [IO.File]::ReadAllBytes($app)
$found = [BitConverter]::ToUInt16($bytes, [BitConverter]::ToInt32($bytes, 60) + 4)
if ($found -ne $Machine) { throw ('the installer put in the wrong version: {0:X}' -f $found) }
Start-Process $app "--preview `"$PWD\pictures\preview.bmp`"" -Wait
$preview = New-Object Drawing.Bitmap "$PWD\pictures\preview.bmp"
$colours = @(0..40 | ForEach-Object { $preview.GetPixel($preview.Width / 2, $_ * ($preview.Height - 1) / 40).ToArgb() } | Sort-Object -Unique).Count
$preview.Save("$PWD\pictures\preview.png")
$preview.Dispose()
Remove-Item pictures\preview.bmp
if ($colours -lt 5) { throw 'the preview is blank' }
Save-Screen before
$running = Start-Process $app -PassThru
Start-Sleep 12
"still running: $(-not $running.HasExited), memory $([int]((Get-Process -Id $running.Id).PrivateMemorySize64 / 1MB)) MB"
Save-Screen running
if ($running.HasExited) { throw 'Waxtop closed by itself' }
Start-Process $app '--stop' -Wait
if (-not $running.WaitForExit(5000)) { throw 'Waxtop did not close when asked' }
Start-Sleep 2
Save-Screen after
Start-Process "$(Split-Path $app)\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES' -Wait
Start-Sleep 3
if (Test-Path $app) { throw 'the uninstaller left Waxtop behind' }
'installed, drawn, closed and uninstalled'
