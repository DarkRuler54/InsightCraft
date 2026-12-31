# Rebuild the app and installer icons from vector primitives (Windows PowerShell).
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
function New-RoundedBlock([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $path = [Drawing.Drawing2D.GraphicsPath]::new()
    $d = 2 * $r
    $path.AddArc($x, $y, $d, $d, 180, 90)
    $path.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $path.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $path.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}
function Add-Block($g, $path, $color) {
    $brush = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml($color))
    $g.FillPath($brush, $path)
    $brush.Dispose()
    $path.Dispose()
}
function New-IconBitmap([int]$size) {
    $bmp = [Drawing.Bitmap]::new($size, $size)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($size / 64, $size / 64)
    Add-Block $g (New-RoundedBlock 0 0 64 64 13) '#006C68'
    Add-Block $g (New-RoundedBlock 11 34 10 17 2.5) '#46D4C1'
    Add-Block $g (New-RoundedBlock 27 23 10 28 2.5) '#A2F4DB'
    Add-Block $g (New-RoundedBlock 43 12 10 39 2.5) '#FFFFFF'
    $star = [Drawing.Drawing2D.GraphicsPath]::new()
    $star.AddBezier(16, 8, 17.4, 14.2, 17.8, 14.6, 24, 16)
    $star.AddBezier(24, 16, 17.8, 17.4, 17.4, 17.8, 16, 24)
    $star.AddBezier(16, 24, 14.6, 17.8, 14.2, 17.4, 8, 16)
    $star.AddBezier(8, 16, 14.2, 14.6, 14.6, 14.2, 16, 8)
    $star.CloseFigure()
    Add-Block $g $star '#FFFFFF'
    $g.Dispose()
    return $bmp
}
$sizes = @(16, 20, 24, 32, 40, 48, 64, 96, 128, 256)
$images = [Collections.Generic.List[byte[]]]::new()
$ico = [IO.BinaryWriter]::new([IO.File]::Create((Join-Path $PSScriptRoot 'InsightCraft.ico')))
try {
    $ico.Write([uint16]0)
    $ico.Write([uint16]1)
    $ico.Write([uint16]$sizes.Count)
    $offset = 6 + 16 * $sizes.Count
    foreach ($size in $sizes) {
        $bmp = New-IconBitmap $size
        $stream = [IO.MemoryStream]::new()
        $bmp.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
        $images.Add($stream.ToArray())
        $ico.Write([byte]($size % 256))
        $ico.Write([byte]($size % 256))
        $ico.Write([uint16]0)
        $ico.Write([uint16]1)
        $ico.Write([uint16]32)
        $ico.Write([uint32]$stream.Length)
        $ico.Write([uint32]$offset)
        $offset += $stream.Length
        if ($size -eq 256) {
            [IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'InsightCraft.png'), $stream.ToArray())
        }
        $stream.Dispose()
        $bmp.Dispose()
    }
    foreach ($data in $images) { $ico.Write($data) }
}
finally {
    $ico.Dispose()
}
