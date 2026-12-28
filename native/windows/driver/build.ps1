# Windows PowerShell, VS 2022 Desktop development with C++, Windows SDK 26100 and .NET 8.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutDir, [switch]$PackOnly)

$ErrorActionPreference = 'Stop'
$root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
$package = Join-Path $root 'AI Input'

function Invoke-BuildTool([string]$File, [string[]]$Arguments) {
    & $File @Arguments
    if ($LASTEXITCODE) { throw "$File failed with exit code $LASTEXITCODE." }
}

# Build tools stay in the output directory. Neither kit is installed on the machine.
function Expand-ToolPackage([string]$Id, [string]$Version, [string]$Sha256) {
    $directory = Join-Path $root "$Id.$Version"
    $archive = "$directory.nupkg"
    if (!(Test-Path -LiteralPath $archive)) {
        $url = "https://api.nuget.org/v3-flatcontainer/$Id/$Version/$Id.$Version.nupkg"
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $archive
    }
    if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $Sha256) {
        throw "Wrong checksum. Remove $archive and run the build again."
    }
    if (!(Test-Path -LiteralPath $directory)) {
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [IO.Compression.ZipFile]::ExtractToDirectory($archive, $directory)
    }
    return $directory
}

function New-Installer {
    $wix = Expand-ToolPackage 'wix' '4.0.6' 'A94DD42AE1FB56B32DA180E2173CEDA4F0D10B4C8871C5EE59ECB502131A1EB6'
    Invoke-BuildTool dotnet.exe @('--roll-forward', 'Major', "$wix\tools\net6.0\any\wix.dll",
        'build', '-arch', 'x64', '-b', $package, '-pdbtype', 'none', '-o', "$root\AI Input.msi", "$PSScriptRoot\installer.wxs")
    Write-Output "Built $root\AI Input.msi. Sign the installer before release."
}

# Repack a signed driver without rebuilding it.
if ($PackOnly) {
    New-Installer
    return
}

[IO.Directory]::CreateDirectory($package) | Out-Null
$kit = '10.0.26100.0'
$wdk = Expand-ToolPackage 'microsoft.windows.wdk.x64' '10.0.26100.6584' 'C393D03DFB640B5C92F546B32F6770EF68CD3AAF691956E7D66D8E2C28A1B55E'
$c = Join-Path $wdk 'c'
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install Visual Studio 2022 C++ tools for x64.' }
$tools = (Get-Content "$vs\VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt" -Raw).Trim()
$vc = "$vs\VC\Tools\MSVC\$tools"
$bin = "$vc\bin\Hostx64\x64"
$sdk = (Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots' 'KitsRoot10').TrimEnd('\')
if (!(Test-Path "$sdk\bin\$kit\x64\rc.exe")) { throw "Windows SDK $kit is required." }

$oldPath, $oldInclude, $oldLib = $env:PATH, $env:INCLUDE, $env:LIB
Push-Location -LiteralPath $root
try {
    $env:PATH = "$sdk\bin\$kit\x64;$bin;$oldPath"
    $env:INCLUDE = "$c\Include\wdf\umdf\2.15;$vc\include;$sdk\Include\$kit\ucrt;$sdk\Include\$kit\shared;$sdk\Include\$kit\um;$c\Include\$kit\um"
    $env:LIB = "$c\Lib\wdf\umdf\x64\2.15;$c\Lib\$kit\um\x64;$vc\lib\x64;$sdk\lib\$kit\um\x64;$sdk\lib\$kit\ucrt\x64"
    $compile = @('/nologo', '/W4', '/WX', '/external:env:INCLUDE', '/external:W0', '/analyze',
        '/analyze:external-', '/O2', '/guard:cf', '/sdl', '/MT', '/D_UNICODE', '/DUNICODE',
        '/D_WIN32_WINNT=0x0A00', '/DNTDDI_VERSION=0x0A000008', '/DWIN32_LEAN_AND_MEAN')
    $link = @('/link', '/guard:cf', '/CETCOMPAT', '/DYNAMICBASE', '/NXCOMPAT')
    Invoke-BuildTool rc.exe @('/nologo', '/fo', 'driver.res', "$PSScriptRoot\version.rc")
    Invoke-BuildTool cl.exe ($compile + @('/LD', '/DUMDF_VERSION_MAJOR=2', '/DUMDF_VERSION_MINOR=15',
        '/DUMDF_USING_NTSTATUS', "$PSScriptRoot\driver.c", 'driver.res') + $link +
        @('/SUBSYSTEM:WINDOWS', "/OUT:$package\AIInput.dll", '/IMPLIB:AIInput.lib',
            'WdfDriverStubUm.lib', 'VhfUm.lib', 'ntdll.lib', 'advapi32.lib', 'kernel32.lib'))

    Invoke-BuildTool rc.exe @('/nologo', '/d', 'SETUP', '/fo', 'setup.res', "$PSScriptRoot\version.rc")
    Invoke-BuildTool cl.exe ($compile + @("$PSScriptRoot\setup.c", 'setup.res') + $link +
        @('/SUBSYSTEM:CONSOLE', '/MANIFEST:EMBED', "/MANIFESTUAC:level='requireAdministrator' uiAccess='false'",
            "/OUT:$package\AI Input.exe", 'setupapi.lib', 'cfgmgr32.lib', 'newdev.lib', 'shlwapi.lib', 'user32.lib'))

    Copy-Item -LiteralPath "$PSScriptRoot\AIInput.inf" -Destination $package
    foreach ($mode in '/w', '/h') {
        Invoke-BuildTool "$c\tools\$kit\x64\InfVerif.exe" @($mode, '/v', "$package\AIInput.inf")
    }
    Invoke-BuildTool "$c\bin\$kit\x64\ApiValidator.exe" @("-BinaryPath:$package\AIInput.dll",
        "-SupportedApiXmlFiles:$c\build\$kit\universalDDIs\x64\UniversalDDIs.xml")
    Invoke-BuildTool "$c\bin\$kit\x86\Inf2Cat.exe" @("/driver:$package", '/os:10_VB_X64,10_CO_X64,10_NI_X64,10_GE_X64')
    Write-Output "Unsigned x64 package built in $package"
} finally {
    Pop-Location
    $env:PATH, $env:INCLUDE, $env:LIB = $oldPath, $oldInclude, $oldLib
}

New-Installer
