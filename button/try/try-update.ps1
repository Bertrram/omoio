# Presses "Restart to update" in an older Omoio, as a player does, and notes
# what follows. Run by try-update.yml on GitHub's clean PC. It installs and
# uninstalls Omoio, so it refuses any other PC.
param([Parameter(Mandatory)][string]$Case, [string]$Version = '0.5.1', [string]$Inner = '')
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'only on a PC of GitHub''s: this uninstalls Omoio' }
[Console]::OutputEncoding = [Text.Encoding]::UTF8

$root = if ($Inner) { $Inner } else { (Get-Location).Path }
Set-Location $root
$seen = "$root\seen"
New-Item -ItemType Directory -Force $seen | Out-Null
$mine = [IO.Path]::GetFullPath($env:LOCALAPPDATA)
$local = "$mine\Omoio"
$data = "$env:APPDATA\Omoio"
$app = "$local\omoio.exe"
$log = "$data\logs\omoio.log"
$games = if ($Inner) { "$env:USERPROFILE\Games" } else { 'C:\Games' }
$before = "$env:TEMP\before"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omoio'
$env:OMOIO_TEST_PORT = '9555'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -Path "$root\try\watch.cs"
$hashes = @{
  '0.6.1' = 'a925a37c84124890d1e456aa3e43b5679a6a36d89813a9852b7607fbf66a225c'
  '0.5.2' = '3614f26cfaecd9a71126e043f6b5582335ea75f12d404ce1abe1330a6d85c23d'
  '0.5.1' = '93bac56fa79e40363d385891c358a31eaeeb8aa60662b9fd6f0754ef2af3425e'
  '0.5.0' = 'de9d102406b8c6b8ebf5c0a772939742b6fdca3f7af5a1bf1803bf87bc70682b'
  '0.4.0' = '6835aac1b56b6fba51b54eb5024c4820662dbf015ad23d67b58fac00f02e0b8c'
  '0.3.6' = 'd1a49e00ea57bfc13697c33944a5a12c4f07a1e1a63142c8efece4d362e6ab77'
  '0.3.3' = '254aa9c88ee86455a32bbc94c8167df732cab9a698e3633d95c89d7ba8a081b7'
  '0.3.2' = '04abffd0ceb4e81a24c11ed2e52a1712db2d976e90a6807bb22e98486f1d0f92'
  '0.2.2' = '65f4a17f54cca98a4681e703f12211068cd304f5af478f19a1989cfe9e727bf4'
}
$script:wrong = @()

function Say($text) { "`n== $text" }
function Wrong($text) { "WRONG: $text"; $script:wrong += $text }
function Save-Screen($name) {
  try {
    $size = [System.Windows.Forms.SystemInformation]::PrimaryMonitorSize
    $shot = [System.Drawing.Bitmap]::new($size.Width, $size.Height)
    [System.Drawing.Graphics]::FromImage($shot).CopyFromScreen(0, 0, 0, 0, $shot.Size)
    $shot.Save("$seen\$name.png")
    $shot.Dispose()
  } catch { "no picture: $_" }
}
function Get-Omoio { @(Get-Process omoio -ErrorAction SilentlyContinue) }
function Get-Installers { @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^omoio.*(installer|setup)' }) }
function Look([string[]]$steps) { $said = node try/drive.mjs @steps 2>&1; $said | ForEach-Object { "$_" } }
function Install-Old($version) {
  $file = "$root\Omoio_$($version)_x64-setup.exe"
  if (-not (Test-Path $file)) { Invoke-WebRequest "https://github.com/Bertrram/omoio/releases/download/v$version/Omoio_$($version)_x64-setup.exe" -OutFile $file }
  if ((Get-FileHash $file).Hash -ne $hashes[$version]) { throw "not the public $version" }
  $run = Start-Process $file -ArgumentList '/P' -PassThru
  $null = $run.Handle
  if (-not $run.WaitForExit(180000)) { Save-Screen 'stuck'; throw 'the old installer never ended' }
  if ($run.ExitCode -ne 0) { throw "the old installer ended with $($run.ExitCode)" }
  node try/kept.mjs seed $data $games
  # The seed's player has switched looking for updates off.
  $file = "$data\settings.json"
  (Get-Content $file -Raw).Replace('"auto_update": false', '"auto_update": true') | Set-Content $file -NoNewline
}
function Remove-Everything {
  Get-Omoio | Stop-Process -Force
  Get-Installers | Stop-Process -Force
  Start-Sleep 2
  if (Test-Path "$local\uninstall.exe") { Start-Process "$local\uninstall.exe" -ArgumentList '/S' -Wait; Start-Sleep 5 }
  foreach ($one in $local, $data, "$mine\com.omoio.desktop", $games, 'C:\Elsewhere', $before) { if (Test-Path $one) { Remove-Item $one -Recurse -Force -ErrorAction SilentlyContinue } }
  foreach ($one in $key, 'HKCU:\Software\Omoio') { if (Test-Path $one) { Remove-Item $one -Recurse -Force } }
}
function Wait-ForPage {
  foreach ($turn in 1..60) {
    Start-Sleep 1
    if ((Look @('js=!!document.querySelector("#app, main, body")?.innerText') | Select-Object -First 1) -eq 'true') { return }
  }
  Save-Screen 'no-page'
  throw 'the page never answered'
}
# Started and left alone until it has the update and shows its card.
function Start-AndWait($program = $app) {
  $from = Get-Date
  Start-Process $program -WorkingDirectory (Split-Path $program)
  Wait-ForPage
  $null = Look @('js=document.querySelector("#whats-new-done")?.click()')
  foreach ($turn in 1..150) {
    $card = Look @('js=(() => { const c = document.querySelector(".omoio-update:not(.language-offer):not(.real-portal):not(.support-offer)"); return c && !c.hidden && c.offsetParent !== undefined && c.querySelector(".omoio-update-h").textContent || "" })()') | Select-Object -First 1
    if ($card -like 'Omoio*ready') { "the card: '$card', $([int]((Get-Date) - $from).TotalSeconds) s after the start"; return }
    Start-Sleep 1
  }
  Save-Screen 'no-card'
  Look @('text')
  throw 'the update was never offered'
}
function Keep-Before {
  if (Test-Path $before) { Remove-Item $before -Recurse -Force }
  Copy-Item $data "$before\data" -Recurse
  Copy-Item "$local\rpcs3" "$before\rpcs3" -Recurse
  $script:oldHash = (Get-FileHash $app).Hash
}
# Presses, then watches until the new Omoio is up, a box asks something, or
# nothing has moved for a while.
function Press($name, $steps = @('click=.omoio-update:not(.language-offer):not(.real-portal):not(.support-offer) button.solid'), $most = 90) {
  Save-Screen "$name-1-before"
  $script:lines = if (Test-Path $log) { @(Get-Content $log).Count } else { 0 }
  $script:watch = [Watch]::new()
  Start-Sleep -Milliseconds 200
  $script:pressed = Get-Date
  "pressed $([math]::Round(((Get-Date) - $script:pressed).TotalSeconds + 0.2, 1)) s after the watch began"
  Look $steps
  $shot = 0
  $asked = $false
  while (((Get-Date) - $script:pressed).TotalSeconds -lt $most) {
    if ($shot -lt 12) { $shot++; Save-Screen ("$name-2-during-{0:00}" -f $shot) }
    if (-not $asked) {
      $line = Get-CimInstance Win32_Process -Filter "Name like '%nstaller%' or Name like '%-setup%'" | Where-Object { $_.Name -like '*omoio*' } | Select-Object -First 1
      if ($line) { $asked = $true; "the installer runs as: $($line.CommandLine)" }
    }
    if ($watch.Installers -and -not (Get-Installers).Count -and (Get-Omoio).Count) { break }
    if (Get-Box) { break }
    Start-Sleep -Milliseconds 300
  }
  Start-Sleep 1
}
function Show-Watch { $watch.Stop(); 'what the PC did:'; $watch.Lines | ForEach-Object { "   $_" } }
# A message box: one of the installer's, or Windows' own.
function Get-Box {
  [System.Windows.Automation.AutomationElement]::RootElement.FindAll('Descendants', [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ClassNameProperty, '#32770')) |
    Where-Object { $_.Current.Name -notmatch '^\s*$' } |
    Where-Object { @($_.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match '^(Abort|Retry|Ignore|OK|Cancel|Yes|No)$' -and $_.Current.IsEnabled -and $_.Current.ClassName -eq 'Button' }).Count -ge 1 } |
    Where-Object { @($_.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match '^(Next >|< Back|Install)$' }).Count -eq 0 } |
    Select-Object -First 1
}
function Read-Box($box) { "a box: '$($box.Current.Name)'"; $box.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name } | ForEach-Object { "   [$($_.Current.ControlType.ProgrammaticName -replace 'ControlType.')] $($_.Current.Name -replace '\r?\n', ' / ')" } }
function Answer-Box($box, $with) {
  $button = $box.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -eq $with -and $_.Current.ClassName -eq 'Button' } | Select-Object -First 1
  "answered: $with"
  $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Get-Version { (Get-Item $app).VersionInfo.ProductVersion }
function Show-State($what) {
  $listed = (Get-ItemProperty $key -ErrorAction SilentlyContinue).DisplayVersion
  "${what}: $((Get-Omoio).Count) Omoio open, omoio.exe is $(Get-Version), Windows lists $listed"
}
function Confirm-Updated($name, $version) {
  foreach ($turn in 1..60) { if ((Get-Omoio | Where-Object { $_.MainWindowHandle -ne 0 })) { break }; Start-Sleep 1 }
  Start-Sleep 12
  Save-Screen "$name-3-after"
  Show-Watch
  "installers ended with: $($watch.InstallerExits -join ', ')"
  if ($watch.Installers -ne 1 -or $watch.InstallerExits[0] -ne 0) { Wrong "$name - $($watch.Installers) installers, ended with $($watch.InstallerExits)" }
  $run = Get-Omoio
  Show-State 'after'
  if ($run.Count -ne 1) { Wrong "$name - $($run.Count) Omoios after the update" }
  elseif (-not $run[0].Responding -or $run[0].MainWindowTitle -ne 'Omoio') { Wrong "$name - its window does not answer" }
  if ((Get-Version) -notlike "$version*") { Wrong "$name - omoio.exe is $(Get-Version), not $version" }
  if ((Get-FileHash $app).Hash -eq $script:oldHash) { Wrong "$name - omoio.exe is still the old file" }
  'omoio.log since the press:'
  Get-Content $log | Select-Object -Skip $script:lines | ForEach-Object { "   $_" }
  node try/update.mjs compare "$before\data" $data
  if ($LASTEXITCODE) { Wrong "$name - the player's data is not as it was" }
  if (Test-Path "$before\rpcs3") { node try/update.mjs compare "$before\rpcs3" "$local\rpcs3" } else { $global:LASTEXITCODE = 0 }
  if ($LASTEXITCODE) { Wrong "$name - a save inside the emulator is not as it was" }
  'asked itself: '
  Look @('js=(async()=>{const i=window.__TAURI_INTERNALS__.invoke;return {version:await i("plugin:app|version"),games:(await i("list_games")).length,figures:(await i("figures")).length??Object.keys(await i("figures")).length,saves:(await i("game_saves",{titleId:"BLES99901"})).length}})()', "shot=$seen\$name-4-page.png")
}
function Round($name, $old, $version, $program = $app) {
  Say "$name, $old to $version by the button"
  Remove-Everything
  Install-Old $old
  Start-AndWait $program
  Keep-Before
  Press $name
  Confirm-Updated $name $version
}
# A program that only opens a window, where RPCS3 would be. Asked for its
# version it answers and ends, as RPCS3 does; Omoio waits for that.
function New-FakeRpcs3 {
  @'
Add-Type -OutputAssembly "$env:FAKE" -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms, System.Drawing -TypeDefinition 'public class P { [System.STAThread] public static void Main(string[] a) { if (System.Array.IndexOf(a, "--version") >= 0) { System.Console.WriteLine("RPCS3 0.0.43-20160-0850e0ff Alpha"); return; } var f = new System.Windows.Forms.Form(); f.Text = "FPS: 60 | made-up game"; f.Width = 400; f.Height = 300; System.Windows.Forms.Application.Run(f); } }'
'@ | Set-Content "$env:TEMP\fake.ps1"
  $env:FAKE = "$local\rpcs3\rpcs3.exe"
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$env:TEMP\fake.ps1"
  New-Item -ItemType Directory -Force "$local\rpcs3\dev_flash\vsh\etc" | Out-Null
  Set-Content "$local\rpcs3\dev_flash\vsh\etc\version.txt" 'release:04.9200:'
}
function Start-Server($version) {
  $made = New-SelfSignedCertificate -DnsName 'github.com' -CertStoreLocation Cert:\LocalMachine\My
  Export-PfxCertificate -Cert $made -FilePath "$root\here.pfx" -Password (ConvertTo-SecureString 'only here' -AsPlainText -Force) -CryptoAlgorithmOption AES256_SHA256 | Out-Null
  $store = [Security.Cryptography.X509Certificates.X509Store]::new('Root', 'LocalMachine')
  $store.Open('ReadWrite'); $store.Add($made); $store.Close()
  Start-Process node -ArgumentList 'try/update.mjs', 'serve', "$root\here.pfx", "$root\new\Omoio_$($version)_x64-setup.exe", $version, '"A made-up text."' -RedirectStandardOutput "$seen\server.txt" -RedirectStandardError "$seen\server-errors.txt" -WindowStyle Hidden | Out-Null
  Add-Content "$env:SystemRoot\System32\drivers\etc\hosts" "`r`n127.0.0.1 github.com"
  Clear-DnsClientCache
  Start-Sleep 2
  $answer = Invoke-RestMethod 'https://github.com/Bertrram/omoio/releases/latest/download/latest.json'
  "github.com on this PC now offers $($answer.version)"
  if ($answer.version -ne $version) { throw 'the stand-in does not answer' }
}

if (-not $Inner) {
  (Get-CimInstance Win32_OperatingSystem).Caption
  try { Set-DisplayResolution -Width 1920 -Height 1080 -Force | Out-Null } catch { "the screen stays as it is: $_" }
  $policy = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
  New-Item -Force $policy | Out-Null
  Set-ItemProperty $policy 'omoio.exe' '--remote-debugging-port=9555'
}
"as $env:USERNAME, administrator: $(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')), temp: $env:TEMP"

switch ($Case) {
  'from 0.4.0' { foreach ($turn in 1..3) { Round "051-$turn" '0.5.1' '0.5.2' } }
  'older' { foreach ($old in '0.3.6', '0.3.3', '0.3.2', '0.2.2') { Round "from-$old" $old '0.5.0' } }
  'plain user' {
    if ($Inner) { Round 'plain-user' '0.4.0' '0.5.0' }
    else {
      $word = "Aa1!$([guid]::NewGuid())"
      $secret = ConvertTo-SecureString $word -AsPlainText -Force
      New-LocalUser 'Jørgen' -Password $secret | Out-Null
      Add-LocalGroupMember -Group 'Users' -Member 'Jørgen' -ErrorAction SilentlyContinue
      New-Item -ItemType Directory -Force C:\inner | Out-Null
      Copy-Item try C:\inner\try -Recurse
      icacls C:\inner /grant 'Jørgen:(OI)(CI)F' /T | Out-Null
      $run = "`$env:GITHUB_ACTIONS='true'; `$env:RUNNER_ENVIRONMENT='github-hosted'; `$env:PATH='$env:PATH'; C:\inner\try\try-update.ps1 -Case 'plain user' -Inner C:\inner; exit `$LASTEXITCODE"
      Set-Content C:\inner\run.ps1 $run -Encoding utf8BOM
      $inside = Start-Process (Get-Process -Id $PID).Path -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\inner\run.ps1' -Credential ([pscredential]::new('Jørgen', $secret)) -LoadUserProfile -UseNewEnvironment -WorkingDirectory C:\inner -RedirectStandardOutput C:\inner\out.txt -RedirectStandardError C:\inner\err.txt -PassThru
      $null = $inside.Handle
      $turn = 0
      while (-not $inside.WaitForExit(10000)) { $turn++; Save-Screen "from-outside-$turn"; if ($turn -gt 36) { $inside.Kill(); break } }
      Get-Content C:\inner\out.txt, C:\inner\err.txt
      Copy-Item C:\inner\seen\* $seen -ErrorAction SilentlyContinue
      if ($inside.ExitCode -ne 0) { Wrong "as Jørgen it ended with $($inside.ExitCode)" }
    }
  }
  'game running' {
    Say 'A game is running, 0.4.0, the button in Settings'
    Install-Old '0.4.0'
    New-FakeRpcs3
    Start-AndWait
    Look @('invoke=launch_game:{"titleId":"BLES99901"}', 'wait=3000', 'invoke=playing_game')
    Save-Screen 'game-1-started'
    "the card is hidden: $(Look @('js=document.querySelector(".omoio-update:not(.language-offer):not(.real-portal):not(.support-offer)").hidden'))"
    Look @('js=document.querySelector("[data-view=settings]").click()', 'wait=2500')
    $said = 'js=[...document.querySelectorAll(".update-said")].map((e) => e.textContent + " | " + e.parentElement.querySelector(".small-btn").textContent).join()'
    Look @($said)
    Press 'game-2-pressed' @('js=[...document.querySelectorAll(".small-btn")].find((e) => e.textContent === "Restart to update").click()', $said, 'wait=300', $said, 'wait=3000', $said) 12
    Show-Watch
    Show-State 'with a game running'
    Look @("shot=$seen\game-3-page.png")
    Say 'The game has closed, another RPCS3 of Omoio''s folder is left running'
    Get-Process rpcs3 | Stop-Process -Force
    Start-Sleep 4
    "playing: $(Look @('invoke=playing_game'))"
    # Not before: the game leaves its play time and its log. RPCS3's own files
    # aren't compared, as it is about to run and write to them.
    Keep-Before
    # 0.4.0 keeps no play time. 0.5.0 adds this game's from its session.
    Remove-Item "$before\rpcs3", "$before\data\playtime.json" -Recurse -Force
    Start-Process "$local\rpcs3\rpcs3.exe"
    Start-Sleep 2
    "runs: $((Get-Process rpcs3).Path), $((Get-Item "$local\rpcs3\rpcs3.exe").Length) bytes"
    # In Settings this time.
    Press 'stray' @('click=text=Restart to update')
    Confirm-Updated 'stray' '0.5.0'
    "that RPCS3 still runs: $(@(Get-Process rpcs3 -ErrorAction SilentlyContinue).Count)"
  }
  'two of them' {
    Say 'Omoio is open twice, 0.4.0'
    Install-Old '0.4.0'
    Start-AndWait
    Start-Process $app
    Start-Sleep 12
    Keep-Before
    "open: $((Get-Omoio).Count)"
    Press 'twice'
    Confirm-Updated 'twice' '0.5.0'

    Say 'A copy of Omoio in another folder is the one that is open'
    Remove-Everything
    Install-Old '0.4.0'
    New-Item -ItemType Directory C:\Elsewhere | Out-Null
    Copy-Item $app C:\Elsewhere
    Start-AndWait 'C:\Elsewhere\omoio.exe'
    Keep-Before
    Press 'elsewhere'
    Confirm-Updated 'elsewhere' '0.5.0'
    "the copy is $((Get-Item C:\Elsewhere\omoio.exe).VersionInfo.ProductVersion), open is $((Get-Omoio).Path)"
  }
  'no internet' {
    Say 'No internet at the press, 0.4.0'
    Install-Old '0.4.0'
    Start-AndWait
    Keep-Before
    Set-NetFirewallProfile -All -Enabled True -DefaultOutboundAction Block
    try {
      Start-Sleep 2
      $out = try { (Invoke-WebRequest 'https://github.com' -TimeoutSec 6).StatusCode } catch { 'nothing' }
      "github.com answers: $out"
      Press 'offline'
      Confirm-Updated 'offline' '0.5.0'
      Remove-Everything
      if (-not (Test-Path "$root\Omoio_0.4.0_x64-setup.exe")) { throw 'no old installer' }
      Install-Old '0.4.0'
      Start-Process $app
      Wait-ForPage
      Look @('js=document.querySelector("[data-view=settings]").click()', 'wait=2500', 'click=text=Check for updates', 'wait=15000', 'js=document.querySelector(".update-said").textContent')
      Save-Screen 'offline-check'
    } finally { Set-NetFirewallProfile -All -DefaultOutboundAction Allow }
  }
  'locked' {
    Install-Old '0.4.0'
    $answers = 'Abort', 'Ignore', 'Retry'
    foreach ($with in $answers) {
      Say "Another program holds omoio.exe, and the player presses $with"
      Start-AndWait
      Keep-Before
      $hold = [IO.File]::Open($app, 'Open', 'Read', 'Read')
      try {
        Press "locked-$with"
        $box = Get-Box
        if (-not $box) { Wrong "no box with $with"; Show-Watch; break }
        Read-Box $box
        Save-Screen "locked-$with-3-box"
        if ($with -eq 'Retry') { $hold.Close() }
        Answer-Box $box $with
        Start-Sleep 5
        if ($with -eq 'Retry') { Confirm-Updated 'locked-Retry' '0.5.0'; continue }
        # Whatever else it asks, once.
        $box = Get-Box
        if ($box) { Read-Box $box; Save-Screen "locked-$with-4-box"; Answer-Box $box $with }
        Start-Sleep 15
        Save-Screen "locked-$with-5-after"
        Show-Watch
        Show-State "after $with"
      } finally { $hold.Close() }
      Get-Installers | ForEach-Object { "still open: $($_.Name)"; $_ | Stop-Process -Force }
      Get-Omoio | Stop-Process -Force
      Start-Sleep 3
    }
  }
  'blocked' {
    Say 'Windows does not let the installer run, as Smart App Control does'
    Install-Old '0.4.0'
    $new = "$root\Omoio_0.5.0_x64-setup.exe"
    Invoke-WebRequest 'https://github.com/Bertrram/omoio/releases/download/v0.5.0/Omoio_0.5.0_x64-setup.exe' -OutFile $new
    New-Item -ItemType Directory -Force "$root\code" | Out-Null
    Get-Content 'C:\Windows\schemas\CodeIntegrity\ExamplePolicies\AllowAll.xml' -Raw | Set-Content "$root\code\all.xml" -NoNewline
    Copy-Item $new "$root\code\one.exe"
    @"
`$ErrorActionPreference = 'Stop'
`$rules = New-CIPolicyRule -DriverFilePath '$root\code\one.exe' -Level Hash -Deny
Merge-CIPolicy -OutputFilePath '$root\code\p.xml' -PolicyPaths '$root\code\all.xml' -Rules `$rules | Out-Null
Set-CIPolicyIdInfo -FilePath '$root\code\p.xml' -PolicyName 'one' -ResetPolicyID
Set-RuleOption -FilePath '$root\code\p.xml' -Option 3 -Delete
Set-RuleOption -FilePath '$root\code\p.xml' -Option 0
Set-RuleOption -FilePath '$root\code\p.xml' -Option 6
Set-RuleOption -FilePath '$root\code\p.xml' -Option 11
Set-RuleOption -FilePath '$root\code\p.xml' -Option 16
`$id = ([xml](Get-Content '$root\code\p.xml')).SiPolicy.PolicyID
ConvertFrom-CIPolicy '$root\code\p.xml' "$root\code\`$id.cip" | Out-Null
"@ | Set-Content "$root\code\make.ps1"
    powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$root\code\make.ps1"
    $policy = Get-Item "$root\code\*.cip"
    if (-not $policy) { throw 'no policy was made' }
    Start-AndWait
    Keep-Before
    CiTool.exe --update-policy $policy.FullName --json
    Start-Sleep 5
    $try = try { Start-Process $new -ArgumentList '/?' -PassThru -ErrorAction Stop | Stop-Process -Force; 'it runs' } catch { "$_" }
    "started by hand: $try"
    if ($try -eq 'it runs') { throw 'the installer is not blocked, so this shows nothing' }
    Press 'blocked' @('click=.omoio-update:not(.language-offer):not(.real-portal):not(.support-offer) button.solid') 25
    Save-Screen 'blocked-3'
    $box = Get-Box
    if ($box) { Read-Box $box }
    Start-Sleep 5
    Show-Watch
    Show-State 'blocked'
    'windows on the screen:'
    [System.Windows.Automation.AutomationElement]::RootElement.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { "   '$($_.Current.Name)' $($_.Current.ClassName)" }
    'omoio.log since the press:'
    Get-Content $log | Select-Object -Skip $lines
    Get-WinEvent -LogName 'Microsoft-Windows-CodeIntegrity/Operational' -MaxEvents 5 -ErrorAction SilentlyContinue | ForEach-Object { "   $($_.Id) $($_.Message)" }
    CiTool.exe --remove-policy "{$($policy.BaseName.Trim('{}'))}" --json
    Say 'The player opens Omoio again, and Windows now allows it'
    Get-Omoio | Stop-Process -Force
    Start-AndWait
    Press 'allowed'
    Confirm-Updated 'allowed' '0.5.0'
  }
  'to the new one' {
    Start-Server $Version
    Copy-Item "$root\old\*.exe" $root
    # Each twice, for a fault that comes only now and then.
    $turn = 0
    foreach ($old in '0.6.1', '0.5.2', '0.4.0', '0.6.1', '0.5.2', '0.4.0') {
      $turn++
      Round "new-$turn-from-$old" $old $Version
      $is = Look @('js=(async () => [await window.__TAURI_INTERNALS__.invoke("language"), document.documentElement.lang, document.querySelector(".place[data-view=library]").innerText.trim()].join(" | "))()') | Select-Object -First 1
      "in the language: $is"
      if ($is -ne 'en | en | Library') { Wrong "from $old it is not in English" }
      $news = Look @('invoke=whats_new_due') | Select-Object -First 1
      "what is new: $news"
      if ($news -ne 'true') { Wrong "from $old the news is not shown" }
    }
    'what was asked of github.com on this PC:'
    Get-Content "$seen\server.txt" | Select-Object -Unique
  }
  default { throw "no such case: $Case" }
}
if ($script:wrong) { Say 'WRONG'; $script:wrong; exit 1 }
Say 'All of it went as it should'
exit 0
