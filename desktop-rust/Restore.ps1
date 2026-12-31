# Restore the previous release. -Legacy restores the original startup entries.
[CmdletBinding(SupportsShouldProcess = $true)]
param([switch]$Legacy, [string]$TestRoot)

& (Join-Path $PSScriptRoot 'Install.ps1') -Restore @PSBoundParameters
