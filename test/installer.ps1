# Runs the installer's hooks on a small drive of its own, nearly full and then
# not. It makes that drive, which needs an administrator, so it is for GitHub.
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "This makes a drive. It runs on GitHub only." }

$temp = Join-Path $env:RUNNER_TEMP "omoio-installer"
New-Item -ItemType Directory -Force $temp | Out-Null
$new = Join-Path $temp "new.bin"
[IO.File]::WriteAllBytes($new, [byte[]]::new(2MB))
$setup = Join-Path $temp "setup.exe"
$makensis = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:LOCALAPPDATA\tauri\NSIS\makensis.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $makensis) { throw "NSIS isn't on this machine." }
& $makensis /V2 /WX "/DOUT=$setup" "/DNEW=$new" (Join-Path $PSScriptRoot "installer.nsi")
if ($LASTEXITCODE) { throw "It didn't build." }

$disk = Join-Path $temp "small.vhd"
"create vdisk file=`"$disk`" maximum=64 type=expandable", "attach vdisk", "create partition primary", "format fs=ntfs quick", "assign letter=T" |
  Set-Content (Join-Path $temp "make.txt")
diskpart /s (Join-Path $temp "make.txt")
if ($LASTEXITCODE) { throw "The small drive wasn't made." }

function Install { (Start-Process $setup "/S /D=T:\Omoio" -Wait -PassThru).ExitCode }
function Check($right, $what) { if (-not $right) { throw $what } else { "ok      $what" } }

$exe = "T:\Omoio\omoio-test.exe"
New-Item -ItemType Directory "T:\Omoio" | Out-Null
Set-Content $exe "the old one" -NoNewline
$filler = "T:\filler"
fsutil file createnew $filler ((Get-PSDrive T).Free - 10MB)
Check ((Install) -eq 2) "a full drive stops the install"
Check ((Get-Content $exe -Raw) -eq "the old one") "and the old program is whole"

Remove-Item $filler
Check ((Install) -eq 0) "with room it installs"
Check ((Get-Item $exe).Length -eq 2MB) "and the new program is there"
