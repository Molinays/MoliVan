# Signs the exe with the user's "CN=Molinays" certificate and writes its SHA-256 hash.
# Usage: .\build\Sign.ps1 [-File dist\MoliVan.exe]
[CmdletBinding()]
param(
    [string]$File,
    [string]$TimestampServer = 'http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
if (-not $File) { $File = Join-Path (Split-Path -Parent $PSScriptRoot) 'dist\MoliVan.exe' }
$cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
    Where-Object { $_.Subject -eq 'CN=Molinays' -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) } |
    Sort-Object NotAfter -Descending | Select-Object -First 1
if (-not $cert) { throw 'Certificate CN=Molinays not found in Cert:\CurrentUser\My.' }
$null = Set-AuthenticodeSignature -LiteralPath $File -Certificate $cert -HashAlgorithm SHA256 -TimestampServer $TimestampServer
$s = Get-AuthenticodeSignature -LiteralPath $File
if (-not $s.SignerCertificate -or $s.SignerCertificate.Thumbprint -ne $cert.Thumbprint -or $s.Status -in 'NotSigned', 'HashMismatch') {
    throw "Signing failed: $($s.Status) $($s.StatusMessage)"
}
if (-not $s.TimeStamperCertificate) { throw 'Missing timestamp: the signature would expire with the certificate.' }
$h = (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash.ToLower()
"$h  $(Split-Path -Leaf $File)" | Set-Content -LiteralPath "$File.sha256" -Encoding ascii
"Signed by $($cert.Subject), certificate thumbprint $($cert.Thumbprint)"
"SHA-256 $h"
