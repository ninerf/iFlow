$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
if (!$env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR=Join-Path $env:LOCALAPPDATA 'iFlow\build'}
cargo build --release --locked
if ($LASTEXITCODE){throw 'Rust build failed'}
if (!(Test-Path target\wv\lib\net462\Microsoft.Web.WebView2.Core.dll)) {
 if (!(Test-Path webview.zip)){Invoke-WebRequest -UseBasicParsing https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.2903.40/microsoft.web.webview2.1.0.2903.40.nupkg -OutFile webview.zip}
 if ((Get-FileHash webview.zip).Hash -ne 'EF128016DD1E51C59178C827ED5B8AA3322C57AFA8675D930F8109505542AD74'){throw 'WebView2 package mismatch'}
 Expand-Archive webview.zip -DestinationPath target\wv -Force
}
New-Item -ItemType Directory -Force Desktop | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR\release\iflow.exe" Desktop\iflow-engine.exe
Copy-Item target\wv\lib\net462\Microsoft.Web.WebView2.Core.dll,target\wv\lib\net462\Microsoft.Web.WebView2.WinForms.dll,target\wv\runtimes\win-x64\native\WebView2Loader.dll Desktop
Copy-Item target\wv\LICENSE.txt Desktop\WebView2-LICENSE.txt
Add-Type -AssemblyName PresentationCore,WindowsBase
$svg=[xml](Get-Content Visual\iflow-app-icon-black.svg -Raw)
$v=New-Object Windows.Media.DrawingVisual
$d=$v.RenderOpen()
$d.DrawRoundedRectangle([Windows.Media.Brushes]::Black,$null,[Windows.Rect]::new(0,0,256,256),52,52)
$d.PushTransform([Windows.Media.MatrixTransform]::new(0.6125,0,0,0.6125,30,31.75))
$d.DrawGeometry([Windows.Media.Brushes]::White,$null,[Windows.Media.Geometry]::Parse($svg.svg.path.d))
$d.Pop()
$d.Close()
$bmp=[Windows.Media.Imaging.RenderTargetBitmap]::new(256,256,96,96,[Windows.Media.PixelFormats]::Pbgra32)
$bmp.Render($v)
$png=New-Object Windows.Media.Imaging.PngBitmapEncoder
$png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bmp))
$ms=New-Object IO.MemoryStream
$png.Save($ms)
$w=[IO.BinaryWriter]::new([IO.File]::Create("$PSScriptRoot\target\iFlow.ico"))
$w.Write([byte[]](0,0,1,0,1,0,0,0,0,0,1,0,32,0))
$w.Write([int]$ms.Length)
$w.Write([int]22)
$w.Write($ms.ToArray())
$w.Close()
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /win32icon:target\iFlow.ico /out:Desktop\iFlow.exe /reference:Desktop\Microsoft.Web.WebView2.Core.dll /reference:Desktop\Microsoft.Web.WebView2.WinForms.dll Desktop.cs
if ($LASTEXITCODE){throw 'Desktop build failed'}
