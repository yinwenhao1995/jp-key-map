# Build the portable release zip from a compiled release exe.
# Usage: .\packaging\make-package.ps1 -RuntimeDir 'C:\path\to\JpKeyMap-runtime'
# RuntimeDir must contain bin\kanata_wintercept.exe, bin\interception.dll and Interception\.
param(
    [string]$RuntimeDir = 'D:\Program Files\JpKeyMap',
    [string]$Version = '1.0.0'
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$stage = Join-Path $env:TEMP ("jpkm-pkg-" + [guid]::NewGuid().ToString('N'))
$app = Join-Path $stage 'JpKeyMap'
New-Item -ItemType Directory -Path $app, (Join-Path $app 'config') -Force | Out-Null
Copy-Item (Join-Path $root 'target\release\JpKeyMap.exe') (Join-Path $app 'JpKeyMap.exe')
Copy-Item (Join-Path $RuntimeDir 'bin') (Join-Path $app 'bin') -Recurse
Copy-Item (Join-Path $RuntimeDir 'Interception') (Join-Path $app 'Interception') -Recurse
Copy-Item (Join-Path $root 'packaging\default-config\*') (Join-Path $app 'config')
Copy-Item (Join-Path $RuntimeDir 'rollback.cmd') $app
Copy-Item (Join-Path $RuntimeDir 'rollback.ps1') $app
Copy-Item (Join-Path $root 'README.md'),(Join-Path $root 'LICENSE'),(Join-Path $root 'THIRD_PARTY_NOTICES.md') $app
$out = Join-Path $root ("JpKeyMap-v{0}-win64.zip" -f $Version)
if (Test-Path $out) { Remove-Item $out -Force }
Compress-Archive -Path $app -DestinationPath $out -CompressionLevel Optimal
Remove-Item $stage -Recurse -Force
Write-Output "created: $out"
