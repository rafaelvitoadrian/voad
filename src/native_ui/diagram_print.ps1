$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
[Console]::InputEncoding = [Text.Encoding]::UTF8
$model = [Console]::In.ReadToEnd() | ConvertFrom-Json
$doc = New-Object System.Drawing.Printing.PrintDocument
$doc.DocumentName = 'VOAD ER Diagram'
# PDF dimensions are points. GDI paper dimensions are hundredths of an inch.
$width = [int][Math]::Round([Math]::Min([double]$model.w, [double]$model.h) * 100 / 72)
$height = [int][Math]::Round([Math]::Max([double]$model.w, [double]$model.h) * 100 / 72)
$paper = $doc.PrinterSettings.PaperSizes | Where-Object {
    [Math]::Abs($_.Width - $width) -le 2 -and [Math]::Abs($_.Height - $height) -le 2
} | Select-Object -First 1
if ($null -eq $paper) {
    $paper = [Drawing.Printing.PaperSize]::new('VOAD custom', $width, $height)
}
$doc.DefaultPageSettings.PaperSize = $paper
$doc.DefaultPageSettings.Margins = [Drawing.Printing.Margins]::new(0,0,0,0)
$doc.DefaultPageSettings.Landscape = $model.w -gt $model.h
$doc.PrintController = New-Object System.Drawing.Printing.StandardPrintController
$script:index = 0
$doc.add_PrintPage({
    param($sender, $eventArgs)
    $g = $eventArgs.Graphics
    $r = $eventArgs.PageSettings.PrintableArea
    $scale = [Math]::Min($r.Width / $model.w, $r.Height / $model.h)
    $g.TranslateTransform(($r.Left - $eventArgs.PageSettings.HardMarginX), ($r.Top - $eventArgs.PageSettings.HardMarginY))
    $g.ScaleTransform($scale, $scale)
    $page = $model.pages[$script:index]
    foreach ($header in $page.headers) {
        $box = $header[0]
        $rgb = $header[1]
        $brush = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb($rgb[0],$rgb[1],$rgb[2]))
        try { $g.FillRectangle($brush,[single]$box[0],[single]$box[1],[single]$box[2],[single]$box[3]) }
        finally { $brush.Dispose() }
    }
    $i = 0
    foreach ($line in $page.lines) {
        $rgb = $page.accents.([string]$i)
        $pen = [Drawing.Pens]::Black
        if ($null -ne $rgb) { $pen = [Drawing.Pen]::new([Drawing.Color]::FromArgb($rgb[0],$rgb[1],$rgb[2]),1.2) }
        try { $g.DrawLine($pen, [single]$line[0], [single]$line[1], [single]$line[2], [single]$line[3]) }
        finally { if ($null -ne $rgb) { $pen.Dispose() } }
        $i++
    }
    foreach ($row in $page.text) {
        $font = [Drawing.Font]::new('Consolas', [single]$row[2], [Drawing.GraphicsUnit]::Pixel)
        try {
            $g.DrawString([string]$row[3], $font, [Drawing.Brushes]::Black, [single]$row[0], [single]$row[1])
        } finally { $font.Dispose() }
    }
    $script:index++
    $eventArgs.HasMorePages = $script:index -lt $model.pages.Count
})
try { $doc.Print() } finally { $doc.Dispose() }
