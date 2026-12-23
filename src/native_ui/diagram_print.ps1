$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
[Console]::InputEncoding = [Text.Encoding]::UTF8
$model = [Console]::In.ReadToEnd() | ConvertFrom-Json
$doc = New-Object System.Drawing.Printing.PrintDocument
$doc.DocumentName = 'VOAD ER Diagram'
$doc.DefaultPageSettings.Landscape = $model.w -gt $model.h
$doc.PrintController = New-Object System.Drawing.Printing.StandardPrintController
$script:index = 0
$doc.add_PrintPage({
    param($sender, $eventArgs)
    $g = $eventArgs.Graphics
    $r = $eventArgs.MarginBounds
    $scale = [Math]::Min($r.Width / $model.w, $r.Height / $model.h)
    $g.TranslateTransform($r.Left, $r.Top)
    $g.ScaleTransform($scale, $scale)
    $page = $model.pages[$script:index]
    foreach ($line in $page.lines) {
        $g.DrawLine([Drawing.Pens]::Black, [single]$line[0], [single]$line[1], [single]$line[2], [single]$line[3])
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
