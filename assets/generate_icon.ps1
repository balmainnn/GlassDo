# Generates a multi-size assets/glassdo.ico (16, 32, 48, 256) matching assets/icon.svg
param(
    [string]$OutPath = (Join-Path $PSScriptRoot "glassdo.ico")
)

Add-Type -AssemblyName System.Drawing

function Render-IconPng([int]$Size) {
    $bmp = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([System.Drawing.Color]::Transparent)

    $pad = $Size * 0.0625
    $w = $Size - ($pad * 2)
    $r = $Size * 0.22

    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $path.AddArc($pad, $pad, $d, $d, 180, 90)
    $path.AddArc($pad + $w - $d, $pad, $d, $d, 270, 90)
    $path.AddArc($pad + $w - $d, $pad + $w - $d, $d, $d, 0, 90)
    $path.AddArc($pad, $pad + $w - $d, $d, $d, 90, 90)
    $path.CloseFigure()

    $p1 = [System.Drawing.PointF]::new([float]$pad, [float]$pad)
    $p2 = [System.Drawing.PointF]::new([float]($pad + $w), [float]($pad + $w))
    $bgBrush = [System.Drawing.Drawing2D.LinearGradientBrush]::new(
        $p1, $p2,
        [System.Drawing.Color]::FromArgb(255, 56, 189, 248),
        [System.Drawing.Color]::FromArgb(255, 79, 70, 229)
    )
    $g.FillPath($bgBrush, $path)

    $sheenBrush = [System.Drawing.Drawing2D.LinearGradientBrush]::new(
        $p1, $p2,
        [System.Drawing.Color]::FromArgb(120, 255, 255, 255),
        [System.Drawing.Color]::FromArgb(10, 255, 255, 255)
    )
    $g.FillPath($sheenBrush, $path)

    $penW = [Math]::Max(1.0, $Size * 0.015)
    $edgePen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(190, 255, 255, 255), $penW)
    $g.DrawPath($edgePen, $path)

    $whiteBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(240, 255, 255, 255))
    $whitePen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(225, 255, 255, 255), [Math]::Max(1.2, $Size * 0.022))

    $cx = $Size * 0.273
    $br = $Size * 0.043
    $lx = $Size * 0.375
    $lh = [Math]::Max(2.0, $Size * 0.055)

    # Row 1 (filled bullet)
    $y1 = $Size * 0.336
    $g.FillEllipse($whiteBrush, [float]($cx - $br), [float]($y1 - $br), [float]($br * 2), [float]($br * 2))
    $g.FillRectangle($whiteBrush, [float]$lx, [float]($y1 - $lh / 2), [float]($Size * 0.375), [float]$lh)

    # Row 2 (hollow bullet)
    $y2 = $Size * 0.50
    $g.DrawEllipse($whitePen, [float]($cx - $br), [float]($y2 - $br), [float]($br * 2), [float]($br * 2))
    $g.FillRectangle($whiteBrush, [float]$lx, [float]($y2 - $lh / 2), [float]($Size * 0.295), [float]$lh)

    # Row 3 (hollow bullet)
    $y3 = $Size * 0.664
    $g.DrawEllipse($whitePen, [float]($cx - $br), [float]($y3 - $br), [float]($br * 2), [float]($br * 2))
    $g.FillRectangle($whiteBrush, [float]$lx, [float]($y3 - $lh / 2), [float]($Size * 0.335), [float]$lh)

    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bytes = $ms.ToArray()
    $g.Dispose()
    $bmp.Dispose()
    return ,$bytes
}

$sizes = @(16, 32, 48, 256)
$pngs = @()
foreach ($s in $sizes) {
    $pngs += ,(Render-IconPng $s)
}

$fs = [System.IO.File]::Create($OutPath)
$bw = New-Object System.IO.BinaryWriter($fs)

# ICONDIR header
$bw.Write([uint16]0)
$bw.Write([uint16]1)
$bw.Write([uint16]$sizes.Count)

$offset = 6 + (16 * $sizes.Count)
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $s = $sizes[$i]
    $data = $pngs[$i]
    $dim = if ($s -ge 256) { [byte]0 } else { [byte]$s }
    $bw.Write($dim)
    $bw.Write($dim)
    $bw.Write([byte]0)
    $bw.Write([byte]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]32)
    $bw.Write([uint32]$data.Length)
    $bw.Write([uint32]$offset)
    $offset += $data.Length
}

foreach ($data in $pngs) {
    $bw.Write($data)
}

$bw.Close()
$fs.Close()
Write-Host "Generated $OutPath ($((Get-Item $OutPath).Length) bytes)"
