param([switch]$InitializeSigning)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Authenticode.ps1"
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$pin = Join-Path $PSScriptRoot 'LinguaDesk-Publisher.cer'
$subject = 'CN=LinguaDesk Code Signing, O=LinguaDesk'

if ($InitializeSigning -and -not (Test-Path -LiteralPath $pin)) {
    $existing = @(Get-ChildItem 'Cert:\CurrentUser\My' |
        Where-Object { $_.Subject -eq $subject -and $_.Issuer -eq $subject -and $_.HasPrivateKey })
    if ($existing.Count -gt 1) { throw 'Multiple LinguaDesk certificates found. Restore the original public CER before continuing.' }
    if ($existing.Count -eq 1) {
        $signer = $existing[0]
    } else {
        $signer = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
            -FriendlyName 'LinguaDesk Release Signing' -CertStoreLocation Cert:/CurrentUser/My `
            -Provider 'Microsoft Software Key Storage Provider' -KeyAlgorithm RSA -KeyLength 3072 `
            -KeyExportPolicy NonExportable -HashAlgorithm SHA256 -NotAfter (Get-Date).AddYears(5) `
            -TextExtension '2.5.29.19={critical}{text}ca=false'
    }
    $null = Export-Certificate -Cert $signer -FilePath $pin -Type CERT
}

if (-not (Test-Path -LiteralPath $pin)) {
    throw 'Initialize the developer signing identity first: pnpm release:windows:init-signing'
}
$publisher = [Security.Cryptography.X509Certificates.X509Certificate2]::new($pin)
$fingerprint = Get-CertificateSha256 $publisher
$signer = Get-Item -LiteralPath "Cert:/CurrentUser/My/$($publisher.Thumbprint)" -ErrorAction SilentlyContinue
if (-not $signer -or -not $signer.HasPrivateKey -or (Get-CertificateSha256 $signer) -ne $fingerprint) {
    throw 'The pinned publisher key is unavailable. Use the original Windows account and machine. No replacement key was created.'
}
if ($signer.NotBefore -gt (Get-Date) -or $signer.NotAfter -le (Get-Date)) {
    throw 'The pinned signing certificate is outside its validity period. Plan a deliberate publisher migration.'
}
Write-Host "Publisher certificate SHA-256: $fingerprint"
Write-Host "Expires: $($publisher.NotAfter.ToString('yyyy-MM-dd'))"
if ($InitializeSigning) { return }

$config = Get-Content -LiteralPath "$root/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json
$version = $config.version
if ($version -notmatch '^\d+\.\d+\.\d+$' -or
    (Get-Content -LiteralPath "$root/package.json" -Raw | ConvertFrom-Json).version -ne $version -or
    (Get-Content -LiteralPath "$root/src-tauri/Cargo.toml" -Raw) -notmatch ('(?m)^version\s*=\s*"' + [Regex]::Escape($version) + '"\s*$')) {
    throw 'Use the same three-part release version in Tauri, package.json, and Cargo.toml.'
}
$sourceIcon = "$root/LinguaDesk-icon.ico"
$bundleIcon = "$root/src-tauri/icons/icon.ico"
if ((Get-FileHash -LiteralPath $sourceIcon).Hash -ne (Get-FileHash -LiteralPath $bundleIcon).Hash) {
    Copy-Item -LiteralPath $sourceIcon -Destination $bundleIcon -Force
}

$output = Join-Path $root 'release'
if ((Test-Path -LiteralPath $output) -and ((Get-Item -LiteralPath $output).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'The release directory must be inside the project and may not be a junction or symlink.'
}
$destination = Join-Path $output "LinguaDesk-$version-windows-x64"
if (Test-Path -LiteralPath $destination) { throw "Release already exists: $destination. Move it aside before rebuilding." }
$stage = Join-Path $output ('.staging-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $stage -Force
$overrideFile = Join-Path $stage 'tauri-signing.json'
$override = @{ bundle = @{ windows = @{ signCommand = @{
    cmd = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
    args = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', "$PSScriptRoot\Sign.ps1", '-Path', '%1')
} } } }

Push-Location $root
try {
    [IO.File]::WriteAllText($overrideFile, ($override | ConvertTo-Json -Depth 8))
    $started = [DateTime]::UtcNow
    & pnpm.cmd tauri build --config $overrideFile --bundles 'nsis,msi'
    if ($LASTEXITCODE -ne 0) { throw "Tauri build failed with exit code $LASTEXITCODE." }

    $target = "$root/src-tauri/target/release"
    $nsis = "LinguaDesk_${version}_x64-setup.exe"
    $msi = "LinguaDesk_${version}_x64_en-US.msi"
    # Tauri patches and signs the embedded executable per installer, then
    # restores the original executable. Sign the standalone copy last.
    & "$PSScriptRoot/Sign.ps1" -Path "$target/linguadesk.exe"
    $files = @("$target/linguadesk.exe", "$target/bundle/nsis/$nsis", "$target/bundle/msi/$msi")
    foreach ($file in $files) {
        if ((Get-Item -LiteralPath $file).LastWriteTimeUtc -lt $started) { throw "Stale artifact: $file" }
        Assert-ReleaseSignature $file $fingerprint -AllowUntrustedRoot
        Copy-Item -LiteralPath $file -Destination $stage
    }

    Copy-Item -LiteralPath $pin, "$PSScriptRoot/Authenticode.ps1", "$PSScriptRoot/Install-Certificate.bat", "$PSScriptRoot/Uninstall-Certificate.bat" -Destination $stage
    $tokens = @{ '@PUBLISHER_SHA256@' = $fingerprint; '@PUBLISHER_SHA1@' = $publisher.Thumbprint;
        '@NSIS@' = $nsis; '@MSI@' = $msi; '@VERSION@' = $version; '@EXPIRES@' = $publisher.NotAfter.ToString('yyyy-MM-dd') }
    foreach ($template in @('Trust-Certificate.ps1', 'README.md')) {
        $content = Get-Content -LiteralPath "$PSScriptRoot/$template.in" -Raw -Encoding UTF8
        foreach ($token in $tokens.Keys) { $content = $content.Replace($token, $tokens[$token]) }
        Set-Content -LiteralPath "$stage/$template" -Value $content -Encoding UTF8
    }
    Remove-Item -LiteralPath $overrideFile
    Get-ChildItem -LiteralPath $stage -File | Sort-Object Name | ForEach-Object {
        '{0}  {1}' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash, $_.Name
    } | Set-Content -LiteralPath "$stage/SHA256SUMS.txt" -Encoding UTF8
    [IO.Directory]::Move($stage, $destination)
    Write-Host "Signed release ready: $destination"
} finally {
    Pop-Location
    if (Test-Path -LiteralPath $stage) {
        foreach ($file in Get-ChildItem -LiteralPath $stage -File) { Remove-Item -LiteralPath $file.FullName }
        [IO.Directory]::Delete($stage)
    }
}
