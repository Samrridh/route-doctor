# Run after a successful Windows bundle build.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$configuration = Get-Content -Raw -LiteralPath (Join-Path $projectRoot 'src-tauri/tauri.conf.json') | ConvertFrom-Json
$installerName = '{0}_{1}_x64-setup.exe' -f $configuration.productName, $configuration.version
$installer = Get-Item -LiteralPath (Join-Path $projectRoot "src-tauri/target/release/bundle/nsis/$installerName")
$browser = Get-Item -LiteralPath (Join-Path $projectRoot 'dist')
$index = Get-Item -LiteralPath (Join-Path $browser.FullName 'index.html')

$outputDir = Join-Path $projectRoot 'release'
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
$installerPath = Join-Path $outputDir $installerName
$checksumPath = "$installerPath.sha256"
$archivePath = Join-Path $outputDir 'RouteDoctor-browser-demo.zip'
$walkthroughPath = Join-Path $outputDir 'RouteDoctor-walkthrough.webm'

Copy-Item -LiteralPath $installer.FullName -Destination $installerPath
$sourceDigest = (Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash
$digest = (Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash
if ($digest -ne $sourceDigest) { throw 'The installer copy does not match the bundle.' }
'{0}  {1}' -f $digest.ToLowerInvariant(), $installerName | Set-Content -LiteralPath $checksumPath -Encoding ascii

Compress-Archive -Path (Join-Path $browser.FullName '*') -DestinationPath $archivePath -Force
$zip = [IO.Compression.ZipFile]::OpenRead($archivePath)
try {
    $files = @(Get-ChildItem -LiteralPath $browser.FullName -File -Recurse)
    if ($zip.Entries.Count -ne $files.Count -or -not $zip.GetEntry($index.Name)) {
        throw 'The demo ZIP does not contain the built site.'
    }
    foreach ($file in $files) {
        $relative = [IO.Path]::GetRelativePath($browser.FullName, $file.FullName)
        $entry = $zip.GetEntry($relative.Replace('\', '/'))
        if (-not $entry) { throw "The demo ZIP is missing $relative." }
        $stream = $entry.Open()
        try { $archivedDigest = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash }
        finally { $stream.Dispose() }
        if ($archivedDigest -ne (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash) {
            throw "The archive entry $relative does not match the build."
        }
    }
}
finally {
    $zip.Dispose()
}

Copy-Item -LiteralPath (Join-Path $projectRoot 'docs/preview-walkthrough.webm') -Destination $walkthroughPath
$signature = Get-AuthenticodeSignature -LiteralPath $installerPath
Write-Host "Installer Authenticode status: $($signature.Status)"
Get-Item -LiteralPath $installerPath, $checksumPath, $archivePath, $walkthroughPath | Select-Object Name, Length
