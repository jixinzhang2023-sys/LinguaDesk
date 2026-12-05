param([Parameter(Mandatory = $true)][string]$Path)

$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/Authenticode.ps1"
$publisher = [Security.Cryptography.X509Certificates.X509Certificate2]::new("$PSScriptRoot/LinguaDesk-Publisher.cer")
$signer = Get-Item -LiteralPath "Cert:/CurrentUser/My/$($publisher.Thumbprint)"
$fingerprint = Get-CertificateSha256 $publisher
if (-not $signer.HasPrivateKey -or (Get-CertificateSha256 $signer) -ne $fingerprint) {
    throw 'The current Windows account does not have the pinned LinguaDesk signing key.'
}
if ($signer.NotBefore -gt (Get-Date) -or $signer.NotAfter -le (Get-Date)) {
    throw 'The pinned LinguaDesk signing certificate is outside its validity period.'
}

$file = (Get-Item -LiteralPath $Path).FullName
$null = Set-AuthenticodeSignature -LiteralPath $file -Certificate $signer -HashAlgorithm SHA256 -IncludeChain Signer
Assert-ReleaseSignature $file $fingerprint -AllowUntrustedRoot
