<#
.SYNOPSIS
  Code-signs one Windows binary with SignPath (Tauri's bundle.windows.signCommand).

.DESCRIPTION
  Tauri calls this for vido.exe, the uninstaller and the installer while it
  builds, before it writes the updater's .sig files, so those match the signed
  files. The release workflow only wires it in when the SignPath secrets exist;
  run by hand it signs nothing without SIGNPATH_API_TOKEN.

  Environment (repository secrets / variables in CI):
    SIGNPATH_API_TOKEN         CI user token (secret)
    SIGNPATH_ORGANIZATION_ID   organization id
    SIGNPATH_PROJECT_SLUG      project slug, e.g. "vido"
    SIGNPATH_POLICY_SLUG       signing policy, e.g. "release-signing"
    SIGNPATH_ARTIFACT_CONFIG   artifact configuration slug (optional: the
                               project's default when unset)

.PARAMETER Path
  The file to sign; replaced by its signed copy.
#>
param([Parameter(Mandatory)][string]$Path)

$ErrorActionPreference = "Stop"

if (-not $env:SIGNPATH_API_TOKEN) {
  Write-Host "sign-windows: SIGNPATH_API_TOKEN not set, $Path stays unsigned"
  exit 0
}
foreach ($name in "SIGNPATH_ORGANIZATION_ID", "SIGNPATH_PROJECT_SLUG", "SIGNPATH_POLICY_SLUG") {
  if (-not (Get-Item "env:$name" -ErrorAction SilentlyContinue)) { throw "sign-windows: $name is not set" }
}

if (-not (Get-Module -ListAvailable -Name SignPath)) {
  Install-Module -Name SignPath -Scope CurrentUser -Force
}
Import-Module SignPath

$signed = "$Path.signed"
$request = @{
  ApiToken                           = $env:SIGNPATH_API_TOKEN
  OrganizationId                     = $env:SIGNPATH_ORGANIZATION_ID
  ProjectSlug                        = $env:SIGNPATH_PROJECT_SLUG
  SigningPolicySlug                  = $env:SIGNPATH_POLICY_SLUG
  InputArtifactPath                  = $Path
  OutputArtifactPath                 = $signed
  WaitForCompletion                  = $true
  # Release policies can wait for a manual approval in SignPath.
  WaitForCompletionTimeoutInSeconds  = 3600
}
if ($env:SIGNPATH_ARTIFACT_CONFIG) { $request.ArtifactConfigurationSlug = $env:SIGNPATH_ARTIFACT_CONFIG }

Write-Host "sign-windows: signing $Path"
Submit-SigningRequest @request
Move-Item -Force $signed $Path
