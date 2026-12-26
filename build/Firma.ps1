# Firma l'exe con il certificato "CN=Molinays" dell'utente e scrive l'impronta SHA-256.
# Uso: .\build\Firma.ps1 [-File dist\MoliVan.exe]
[CmdletBinding()]
param(
    [string]$File,
    [string]$MarcaTemporale = 'http://timestamp.digicert.com'
)
$ErrorActionPreference = 'Stop'
if (-not $File) { $File = Join-Path (Split-Path -Parent $PSScriptRoot) 'dist\MoliVan.exe' }
$cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
    Where-Object { $_.Subject -eq 'CN=Molinays' -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) } |
    Sort-Object NotAfter -Descending | Select-Object -First 1
if (-not $cert) { throw 'Certificato CN=Molinays non trovato in Cert:\CurrentUser\My.' }
$null = Set-AuthenticodeSignature -LiteralPath $File -Certificate $cert -HashAlgorithm SHA256 -TimestampServer $MarcaTemporale
$f = Get-AuthenticodeSignature -LiteralPath $File
if (-not $f.SignerCertificate -or $f.SignerCertificate.Thumbprint -ne $cert.Thumbprint -or $f.Status -in 'NotSigned', 'HashMismatch') {
    throw "Firma non riuscita: $($f.Status) $($f.StatusMessage)"
}
if (-not $f.TimeStamperCertificate) { throw 'Manca la marca temporale: la firma scadrebbe con il certificato.' }
$h = (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash.ToLower()
"$h  $(Split-Path -Leaf $File)" | Set-Content -LiteralPath "$File.sha256" -Encoding ascii
"Firmato da $($cert.Subject), impronta certificato $($cert.Thumbprint)"
"SHA-256 $h"
