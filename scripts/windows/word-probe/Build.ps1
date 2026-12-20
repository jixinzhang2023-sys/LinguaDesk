$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '../../..')).Path
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install Visual Studio Build Tools with MSVC x64 and Windows SDK.' }
$compiler = Join-Path $vs 'MSBuild\Current\Bin\Roslyn\csc.exe'
$dev = Join-Path $vs 'Common7\Tools\VsDevCmd.bat'
$dest = New-Item -ItemType Directory -Path (Join-Path $repo 'src-tauri/target/word-probe') -Force
Push-Location $dest.FullName
try {
    $build = 'call "{0}" -arch=x64 -no_logo && cl.exe /nologo /EHsc /std:c++17 /LD /W4 ../../../scripts/windows/word-probe/Observer.cpp ole32.lib oleaut32.lib user32.lib imm32.lib uiautomationcore.lib /link /out:Observer.dll' -f $dev
    & cmd.exe /d /c $build
    if ($LASTEXITCODE -ne 0) { throw 'Observer build failed.' }
    & $compiler /nologo /platform:x64 /out:WordProbe.exe (Join-Path $PSScriptRoot 'WordProbe.cs')
    if ($LASTEXITCODE -ne 0) { throw 'Word probe build failed.' }
    Write-Output (Join-Path $dest 'WordProbe.exe')
} finally {
    Pop-Location
}
