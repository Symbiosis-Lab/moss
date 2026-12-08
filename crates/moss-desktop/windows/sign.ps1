# Authenticode-signs one file with Azure Artifact Signing. Tauri calls it as
# bundle.windows.signCommand for each binary it ships (moss.exe, moss-com.exe,
# the NSIS plugin DLLs, the uninstaller, the installer);
# release.yml calls it once more for the bare CLI. Expects the ArtifactSigning
# module installed and an `azure/login` session (the Azure CLI credential is
# the only one allowed, so no client secret is ever read).
param([Parameter(Mandatory = $true)][string]$File)

$ErrorActionPreference = 'Stop'
# The module rejects relative paths.
$File = (Resolve-Path -LiteralPath $File).ProviderPath
foreach ($name in 'ARTIFACT_SIGNING_ENDPOINT', 'ARTIFACT_SIGNING_ACCOUNT', 'ARTIFACT_SIGNING_PROFILE') {
  if (-not [Environment]::GetEnvironmentVariable($name)) { throw "$name is not set" }
}

# Splatted the way azure/artifact-signing-action v2 calls the same cmdlet.
$params = @{
  Endpoint               = $env:ARTIFACT_SIGNING_ENDPOINT
  CodeSigningAccountName = $env:ARTIFACT_SIGNING_ACCOUNT
  CertificateProfileName = $env:ARTIFACT_SIGNING_PROFILE
  Files                  = $File
  FileDigest             = 'SHA256'
  TimestampRfc3161       = 'http://timestamp.acs.microsoft.com'
  TimestampDigest        = 'SHA256'
  Description            = 'moss'
  DescriptionUrl         = 'https://mosspub.com'
}
foreach ($credential in 'Environment', 'WorkloadIdentity', 'ManagedIdentity', 'SharedTokenCache', 'VisualStudio',
                        'VisualStudioCode', 'AzurePowerShell', 'AzureDeveloperCli', 'InteractiveBrowser') {
  $params["Exclude${credential}Credential"] = $true
}
Invoke-ArtifactSigning @params

$sig = Get-AuthenticodeSignature -FilePath $File
if ($sig.Status -ne 'Valid') { throw "signature on $File is $($sig.Status): $($sig.StatusMessage)" }
Write-Host "signed $File ($($sig.SignerCertificate.Subject))"
