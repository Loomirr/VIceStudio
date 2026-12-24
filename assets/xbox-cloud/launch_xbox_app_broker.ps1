# Starts the broker inside the Xbox app's package identity. Runs under Windows PowerShell 5.1.
# The result is the exit code (the application reads nothing else):
#   0        start requested
#   21       Constrained Language Mode
#   22       Xbox app not installed
#   23       Gaming Services not installed
#   negative HRESULT from the failed start
param(
    [Parameter(Mandatory = $true)][string]$BrokerPath,
    [Parameter(Mandatory = $true)][string]$PipeName,
    [Parameter(Mandatory = $true)][string]$Scid
)

$ErrorActionPreference = 'Stop'

# Checked first: everything the broker does needs full .NET access.
if ($ExecutionContext.SessionState.LanguageMode -ne 'FullLanguage') { exit 21 }

try {
    Import-Module Appx
    if (-not (Get-AppxPackage -Name 'Microsoft.GamingApp')) { exit 22 }
    if (-not (Get-AppxPackage -Name 'Microsoft.GamingServices')) { exit 23 }

    $shell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    # Windows paths cannot contain a double quote, so quoting the path is sufficient.
    $arguments = '-NoProfile -NonInteractive -MTA -WindowStyle Hidden -ExecutionPolicy Bypass ' +
        ('-File "{0}" -PipeName "{1}" -Scid "{2}"' -f $BrokerPath, $PipeName, $Scid)

    Invoke-CommandInDesktopPackage -PackageFamilyName 'Microsoft.GamingApp_8wekyb3d8bbwe' `
        -AppId 'Microsoft.Xbox.App' -Command $shell -Args $arguments -PreventBreakaway
    exit 0
}
catch {
    $code = $_.Exception.HResult
    if ($code -ge 0) { $code = -2147467259 } # E_FAIL
    exit $code
}
