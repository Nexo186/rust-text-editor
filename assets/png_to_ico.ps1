# Converts assets/icon.png into assets/icon.ico (256x256) for the executable icon.
# Run from the project root:  powershell -ExecutionPolicy Bypass -File assets\png_to_ico.ps1
param(
    [string]$Png = "$PSScriptRoot\icon.png",
    [string]$Ico = "$PSScriptRoot\icon.ico"
)
Add-Type -AssemblyName System.Drawing

$source = [System.Drawing.Image]::FromFile($Png)
$bmp = [System.Drawing.Bitmap]::new(256, 256, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.Clear([System.Drawing.Color]::Transparent)
$g.DrawImage($source, 0, 0, 256, 256)
$g.Dispose()
$source.Dispose()

$hIcon = $bmp.GetHicon()
$icon = [System.Drawing.Icon]::FromHandle($hIcon)
$fs = [System.IO.File]::Create($Ico)
$icon.Save($fs)
$fs.Close()
$icon.Dispose()
$bmp.Dispose()

Write-Host "Wrote $Ico from $Png"
