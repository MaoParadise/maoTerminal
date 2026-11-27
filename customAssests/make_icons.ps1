param([string]$Source, [string]$ChannelsDir)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Image]::FromFile($Source)
$side = [Math]::Max($src.Width, $src.Height)

function New-SquarePng([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    $scale = $size / $side
    $w = $src.Width * $scale; $h = $src.Height * $scale
    $g.DrawImage($src, [single](($size - $w) / 2), [single](($size - $h) / 2), [single]$w, [single]$h)
    $g.Dispose()
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    return ,$ms.ToArray()
}

$pngSizes = 16, 32, 48, 64, 128, 256, 512
$pngs = @{}
foreach ($s in $pngSizes) { $pngs[$s] = New-SquarePng $s }

# ICO with PNG-compressed entries (supported since Windows Vista).
$icoSizes = 16, 24, 32, 48, 64, 128, 256
foreach ($s in $icoSizes) { if (-not $pngs.ContainsKey($s)) { $pngs[$s] = New-SquarePng $s } }
$ico = New-Object System.IO.MemoryStream
$bw = New-Object System.IO.BinaryWriter $ico
$bw.Write([uint16]0); $bw.Write([uint16]1); $bw.Write([uint16]$icoSizes.Count)
$offset = 6 + 16 * $icoSizes.Count
foreach ($s in $icoSizes) {
    $dim = if ($s -ge 256) { 0 } else { $s }
    $bw.Write([byte]$dim); $bw.Write([byte]$dim); $bw.Write([byte]0); $bw.Write([byte]0)
    $bw.Write([uint16]1); $bw.Write([uint16]32)
    $bw.Write([uint32]$pngs[$s].Length); $bw.Write([uint32]$offset)
    $offset += $pngs[$s].Length
}
foreach ($s in $icoSizes) { $bw.Write($pngs[$s]) }
$bw.Flush()
$icoBytes = $ico.ToArray()

foreach ($dir in Get-ChildItem $ChannelsDir -Directory) {
    $np = Join-Path $dir.FullName 'icon\no-padding'
    if (-not (Test-Path $np)) { continue }
    [IO.File]::WriteAllBytes((Join-Path $np 'icon.ico'), $icoBytes)
    foreach ($f in Get-ChildItem $np -Filter '*x*.png') {
        $s = [int]($f.BaseName -split 'x')[0]
        if ($pngs.ContainsKey($s)) { [IO.File]::WriteAllBytes($f.FullName, $pngs[$s]) }
    }
    "updated $np"
}
$src.Dispose()
