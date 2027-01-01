# What GitHub's clean PC does with the installer, run by try-installer.yml in
# omoio-builds. It installs and uninstalls Omoio, so it refuses any other PC.
param([Parameter(Mandatory)][string]$From, [Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'only on a PC of GitHub''s: this uninstalls Omoio' }

$new = "new\Omoio_$($Version)_x64-setup.exe"
$local = "$env:LOCALAPPDATA\Omoio"
$data = "$env:APPDATA\Omoio"
$app = "$local\omoio.exe"
$log = "$data\logs\omoio.log"
$games = 'C:\Games'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omoio'
# What players have, by the SHA-256 GitHub gives for each.
$hashes = @{
  '0.6.1' = 'a925a37c84124890d1e456aa3e43b5679a6a36d89813a9852b7607fbf66a225c'
  '0.6.0' = 'ff1ed54295f3ec2cd47bc4e1032a861ecb3e18b0ebd65d9724bfa7955f0f3e66'
  '0.5.2' = '3614f26cfaecd9a71126e043f6b5582335ea75f12d404ce1abe1330a6d85c23d'
  '0.5.1' = '93bac56fa79e40363d385891c358a31eaeeb8aa60662b9fd6f0754ef2af3425e'
  '0.4.0' = '6835aac1b56b6fba51b54eb5024c4820662dbf015ad23d67b58fac00f02e0b8c'
}
$old = ($From -split ',')[0]
New-Item -ItemType Directory -Force seen | Out-Null
$seen = (Resolve-Path seen).Path
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes

Add-Type -Namespace Try -Name User32 -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr extra);'

function Say($text) { "`n== $text" }
function Save-Screen($name) {
  $size = [System.Windows.Forms.SystemInformation]::PrimaryMonitorSize
  $shot = [System.Drawing.Bitmap]::new($size.Width, $size.Height)
  [System.Drawing.Graphics]::FromImage($shot).CopyFromScreen(0, 0, 0, 0, $shot.Size)
  $shot.Save("$seen\$name.png")
}
function Install($file, [string[]]$how) {
  # Not -Wait: that waits for the Omoio an update starts, too.
  $run = Start-Process (Resolve-Path $file).Path -ArgumentList $how -PassThru
  $null = $run.Handle
  if (-not $run.WaitForExit(300000)) { Save-Screen 'stuck'; throw "$file never ended" }
  if ($run.ExitCode -ne 0) { throw "$file ended with $($run.ExitCode)" }
  "$file $how ended with 0"
}
function Get-Lines { if (Test-Path $log) { @(Get-Content $log).Count } else { 0 } }
function Wait-ForLine($text, $after) {
  foreach ($turn in 1..90) {
    if ((Test-Path $log) -and (@(Get-Content $log) | Select-Object -Skip $after | Select-String -SimpleMatch $text -Quiet)) { "log: $text"; return }
    Start-Sleep 1
  }
  Save-Screen 'no-line'
  if (Test-Path $log) { Get-Content $log -Tail 40 }
  throw "the log never said: $text"
}
# Up, and still up 20 seconds later, with a window that answers.
function Confirm-Up($version, $after) {
  if ($version -ne '0.4.0') { Wait-ForLine "Omoio $version starting" $after }
  Wait-ForLine "Omoio's window opened" $after
  Start-Sleep 20
  $run = @(Get-Process omoio -ErrorAction SilentlyContinue)
  if ($run.Count -ne 1) { Get-Content $log -Tail 40; throw "$($run.Count) Omoios run after 20 seconds, not 1" }
  "window: '$($run[0].MainWindowTitle)', answers: $($run[0].Responding)"
  if ($run[0].MainWindowHandle -eq 0 -or $run[0].MainWindowTitle -ne 'Omoio' -or -not $run[0].Responding) { throw 'its window is not there, or does not answer' }
  $has = (Get-Item $app).VersionInfo.ProductVersion
  "installed: $has"
  if ($has -notlike "$version*") { throw "not $version" }
}
function Start-Omoio($version) {
  $after = Get-Lines
  Start-Process $app
  Confirm-Up $version $after
}
# As its close button does, so it saves what it saves on the way out.
function Close-Omoio {
  $run = Get-Process omoio
  $null = $run.CloseMainWindow()
  if (-not $run.WaitForExit(20000)) { Save-Screen 'not-closed'; throw 'Omoio did not close' }
  Start-Sleep 2
}
# Through the page's own DevTools port. A release build has it only when asked.
$env:OMOIO_TEST_PORT = '9555'
function Look([string[]]$steps) {
  node try/drive.mjs @steps
  if ($LASTEXITCODE -ne 0) { throw "looking failed at: $steps" }
}
function Start-ToLook($version) {
  # By policy: WebView2 doesn't take it from the environment of a program with
  # an administrator's rights, which everything on GitHub's PC has.
  $policy = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
  New-Item -Force $policy | Out-Null
  Set-ItemProperty $policy 'omoio.exe' '--remote-debugging-port=9555'
  try { Start-Omoio $version } finally { Remove-Item $policy }
}
# The language Omoio says it is in, the page's own, and a word on the page.
function Confirm-Language($id, $word) {
  $is = node try/drive.mjs 'js=(async () => [await window.__TAURI_INTERNALS__.invoke("language"), document.documentElement.lang, [...document.querySelectorAll(".place")].map((e) => e.innerText.trim()).join(" ")].join(" | "))()'
  "in the language: $is"
  if ($is -notlike "$id | $id | *$word*") { throw "Omoio is not in $id" }
}
function See-EveryPage($where) {
  Look @("errors=6000")
  foreach ($place in 'library', 'skylanders', 'trophies', 'catalogue', 'settings') {
    $shown = node try/drive.mjs "js=!document.querySelector('.place[data-view=$place]').classList.contains('gone')"
    if ($shown -ne 'true') { "no $place at the top"; continue }
    Look @("click=.place[data-view=$place]", 'wait=2500', "shot=$seen\$where-$place.png")
    Look @('text') | Set-Content "$seen\$where-$place.txt"
  }
  $count = [int](node try/drive.mjs "js=document.querySelectorAll('.settings-rail .rail-item').length")
  if ($count -lt 5) { throw "only $count pages in Settings" }
  foreach ($at in 0..($count - 1)) {
    $name = node try/drive.mjs "js=document.querySelectorAll('.settings-rail .rail-item')[$at].innerText"
    Look @("js=document.querySelectorAll('.settings-rail .rail-item')[$at].click() ?? 'opened'", 'wait=2500', "shot=$seen\$where-settings-$at.png")
    "settings $at is $name"
    Look @('text') | Set-Content "$seen\$where-settings-$at.txt"
  }
}
# What Omoio itself says it has, kept to compare one version with another.
function Save-Answers($folder) {
  New-Item -ItemType Directory -Force "$seen\$folder" | Out-Null
  $asks = [ordered]@{
    'games' = 'list_games'; 'settings' = 'get_settings'; 'sessions' = 'list_sessions'; 'figures' = 'figures'
    'used skylanders' = 'used_skylanders'; 'pairs' = 'swapper_pairs'; 'shows skylanders' = 'shows_skylanders'
    'saves' = 'game_saves:{"titleId":"BLES99901"}'; 'game modes' = 'game_modes:{"titleId":"BLES01689"}'
    'collection' = 'skylanders_collection'; 'places' = 'get_places'; 'needs setup' = 'needs_setup'
  }
  # What 0.4.0 can't be asked.
  if ($old -eq '0.4.0') { 'figures', 'used skylanders', 'pairs', 'shows skylanders', 'saves', 'game modes', 'collection' | ForEach-Object { $asks.Remove($_) } }
  foreach ($name in $asks.Keys) { node try/drive.mjs "invoke=$($asks[$name])" | Set-Content "$seen\$folder\$name.json" }
}
# One program, one entry in Windows' list, one shortcut in each place, and a
# second start that comes back to the one already open.
function Confirm-One($label) {
  $apps = @(Get-ChildItem $env:LOCALAPPDATA, $env:APPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)} -Recurse -Filter omoio.exe -File -ErrorAction SilentlyContinue)
  $entries = @(Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall' | Get-ItemProperty | Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like '*Omoio*' })
  $menu = @(Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu", "$env:ProgramData\Microsoft\Windows\Start Menu" -Recurse -Filter '*Omoio*.lnk')
  $desktop = @(Get-ChildItem ([Environment]::GetFolderPath('Desktop')) -Filter '*Omoio*.lnk')
  "${label}: $($apps.Count) omoio.exe, $($entries.Count) entry, $($menu.Count) in the Start menu, $($desktop.Count) on the desktop"
  if ($apps.Count -ne 1 -or $entries.Count -ne 1 -or $menu.Count -ne 1 -or $desktop.Count -gt 1) { throw 'not one Omoio only' }
}
function Confirm-SecondStart {
  $first = (Get-Process omoio).Id
  Start-Process $app
  Start-Sleep 6
  $now = @(Get-Process omoio)
  "after a second start: $($now.Count) running, the same one: $($now[0].Id -eq $first)"
  if ($now.Count -ne 1 -or $now[0].Id -ne $first) { throw 'a second Omoio opened' }
}
$gameLink = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Made-up Racer.lnk'
function New-GameShortcut {
  $link = (New-Object -ComObject WScript.Shell).CreateShortcut($gameLink)
  $link.TargetPath = $app
  $link.Arguments = '--play "BLES99901"'
  $link.Save()
}
function Get-Window($title) {
  # NSIS writes a space after the title from the second page on.
  [System.Windows.Automation.AutomationElement]::RootElement.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition) |
    Where-Object { "$($_.Current.Name)".Trim() -eq $title } | Select-Object -First 1
}
# Goes through an installer's or uninstaller's own pages with its own buttons,
# with a picture of each.
function Step-Through($title, $name, $tick) {
  $last = ''
  foreach ($turn in 1..180) {
    Start-Sleep 1
    # The installer runs the old uninstaller in front of itself.
    $window = @('Installer Language', 'Omoio Uninstall', $title) | ForEach-Object { Get-Window $_ } | Select-Object -First 1
    if (-not $window) {
      if ($last -and ++$missed -ge 3) { "$title is done"; return }
      continue
    }
    $missed = 0
    $all = @($window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition))
    $words = ($all | Where-Object { $_.Current.Name -and -not $_.Current.IsOffscreen } | ForEach-Object { "[$($_.Current.ControlType.ProgrammaticName -replace 'ControlType.')] $($_.Current.Name)" }) -join "`n"
    if ($words -ne $last) {
      $last = $words
      $page++
      $box = if ($tick) { $all | Where-Object { $_.Current.Name -like $tick } | Select-Object -First 1 }
      if ($box) {
        $box.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
        "ticked: $($box.Current.Name)"
        $tick = $null
      }
      foreach ($one in $all | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.CheckBox' }) {
        "box: $($one.Current.Name): $($one.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState)"
      }
      Save-Screen "$name-$page"
      "--- $title, page $page"; $words
    }
    # The Close in the title bar has no window of its own, and would cancel.
    $go = $all | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.Button' -and $_.Current.IsEnabled -and $_.Current.Name -match '^(Next >|Install|Uninstall|Finish|Close|OK)$' -and $_.Current.NativeWindowHandle -ne 0 } | Select-Object -First 1
    # With the mouse, as a player does. Finish takes neither UI Automation's
    # Invoke nor a posted click while the installer isn't in front.
    if ($go) {
      $at = $go.Current.BoundingRectangle
      "press: $($go.Current.Name)"
      $null = [Try.User32]::SetCursorPos($at.X + $at.Width / 2, $at.Y + $at.Height / 2)
      Start-Sleep -Milliseconds 200
      [Try.User32]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
      Start-Sleep -Milliseconds 80
      [Try.User32]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    }
  }
  Save-Screen "$name-stuck"
  Get-Process | Where-Object { $_.Name -match 'omoio|^Un' } | Format-Table Id, Name, Responding, StartTime
  throw "$title was never done"
}
function Show-Left {
  foreach ($folder in $local, $data, "$env:LOCALAPPDATA\com.omoio.desktop", "$env:APPDATA\com.omoio.desktop", $games) {
    if (-not (Test-Path $folder)) { "gone: $folder"; continue }
    $files = @(Get-ChildItem $folder -Recurse -File -Force)
    "left: $folder, $($files.Count) files, $([math]::Round(($files | Measure-Object Length -Sum).Sum / 1MB, 1)) MB"
    if ($folder -notlike '*com.omoio*') { $files | ForEach-Object { "      $($_.FullName.Substring($folder.Length + 1))" } }
  }
  foreach ($path in $key, 'HKCU:\Software\Omoio', 'HKCU:\Software\Omoio\Omoio') { "$(if (Test-Path $path) { 'left' } else { 'gone' }): $path" }
  foreach ($folder in [Environment]::GetFolderPath('Desktop'), "$env:APPDATA\Microsoft\Windows\Start Menu\Programs") {
    $link = @(Get-ChildItem $folder -Recurse -Filter '*Omoio*' -ErrorAction SilentlyContinue)
    "$(if ($link) { 'left' } else { 'gone' }): shortcut in $folder"
  }
}
function Get-Uninstaller { (Get-ItemProperty $key).UninstallString.Trim('"') }

Say 'This PC'
$edge = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
(Get-CimInstance Win32_OperatingSystem).Caption
"WebView2: $((Get-ItemProperty $edge -ErrorAction SilentlyContinue).pv)"
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force | Out-Null } catch { "the screen stays as it is: $_" }
"screen: $([System.Windows.Forms.SystemInformation]::PrimaryMonitorSize)"
if (Test-Path $local) { throw 'Omoio has been here' }

if ($From -like '*without WebView2*') {
  Say 'WebView2 is taken away'
  $setup = Get-ChildItem 'C:\Program Files (x86)\Microsoft\EdgeWebView\Application\*\Installer\setup.exe' | Select-Object -First 1
  Start-Process $setup.FullName -ArgumentList '--uninstall', '--msedgewebview', '--system-level', '--force-uninstall' -Wait
  if (Get-ChildItem 'C:\Program Files (x86)\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe' -ErrorAction SilentlyContinue) { throw 'WebView2 is still there' }
  "WebView2: $((Get-ItemProperty $edge -ErrorAction SilentlyContinue).pv)"
}

if ($From -eq 'nothing, by hand') {
  Say 'Installed by hand, page by page, where an earlier Omoio left its library'
  node try/kept.mjs seed $data $games
  if ($LASTEXITCODE -ne 0) { throw 'no library to try with' }
  $after = Get-Lines
  Start-Process (Resolve-Path $new).Path
  Step-Through 'Omoio Setup' 'install'
  Confirm-One 'installed by hand'
  Confirm-Up $Version $after
  Save-Screen 'back-again'
  Close-Omoio
  Start-ToLook $Version
  Confirm-Language 'en' 'Library'
  Look @("shot=$seen\back-again-page.png", 'text')
  node try/kept.mjs library $data $games
  if ($LASTEXITCODE -ne 0) { throw 'the library did not come back' }
  Close-Omoio

  Say 'Uninstalled by hand, with the box for its data ticked'
  node try/kept.mjs note before.json $games "$local\rpcs3\games"
  Start-Process (Get-Uninstaller)
  Step-Through 'Omoio Uninstall' 'uninstall' '*application data*'
  Start-Sleep 5
  Show-Left
  node try/kept.mjs same before.json $games "$local\rpcs3\games"
  if ($LASTEXITCODE -ne 0) { throw 'uninstalling took a game' }
  if (Test-Path $data) { throw 'its data is still there' }
} elseif (-not $hashes.ContainsKey($old)) {
  Say 'Installed silently on nothing'
  Install $new '/S'
  "WebView2: $((Get-ItemProperty $edge -ErrorAction SilentlyContinue).pv)$((Get-ItemProperty ($edge -replace 'HKLM:\\SOFTWARE\\WOW6432Node', 'HKCU:\Software') -ErrorAction SilentlyContinue).pv)"
  Show-Left
  Confirm-One 'installed silently'
  Get-ItemProperty $key | Select-Object DisplayName, DisplayVersion, Publisher, DisplayIcon, InstallLocation, UninstallString, EstimatedSize | Format-List
  Start-Omoio $Version
  Save-Screen 'first-start'
  Get-Content $log
  Confirm-SecondStart
  Close-Omoio
  Start-ToLook $Version
  Confirm-Language 'en' 'Library'
  if ($From -ne 'nothing') { Close-Omoio; return }

  Say 'Every page, with an empty library'
  Look @("shot=$seen\setup.png", 'text')
  Look @('invoke=finish_setup', 'errors=6000')
  Confirm-Language 'en' 'Library'
  See-EveryPage 'empty'
  Close-Omoio

  Say 'Every page, with games'
  node try/kept.mjs seed $data $games
  if ($LASTEXITCODE -ne 0) { throw 'no library to try with' }
  Start-ToLook $Version
  # Its settings name no version, so it takes itself for an update.
  Look @('click=#whats-new-done', 'wait=800')
  Save-Screen 'with-games'
  See-EveryPage 'games'
  Look @('click=.place[data-view=library]', 'wait=800', 'click=.rail-item[data-game]', 'wait=2500', "shot=$seen\game-page.png", 'text')
  Close-Omoio
  Get-Content $log -Tail 30

  Say 'Uninstalled silently'
  node try/kept.mjs note before.json $data $games
  Install (Get-Uninstaller) '/S'
  # It goes on as a copy of itself after the first one ends.
  foreach ($turn in 1..60) { if (-not (Test-Path $app)) { break }; Start-Sleep 1 }
  Start-Sleep 5
  Show-Left
  if (Test-Path $app) { throw 'omoio.exe is still there' }
  node try/kept.mjs same before.json $data $games
  if ($LASTEXITCODE -ne 0) { throw 'uninstalling took something of the player''s' }
} else {
  Say "The public $old, one that players have"
  Invoke-WebRequest "https://github.com/Bertrram/omoio/releases/download/v$old/Omoio_$($old)_x64-setup.exe" -OutFile old.exe
  if ((Get-FileHash old.exe).Hash -ne $hashes[$old]) { throw "not the public $old" }
  Install 'old.exe' '/S'
  Start-Omoio $old
  Close-Omoio
  node try/kept.mjs seed $data $games
  if ($LASTEXITCODE -ne 0) { throw 'no library to try with' }
  New-GameShortcut
  $oldApp = (Get-FileHash $app).Hash
  Start-ToLook $old
  if ($old -ne '0.4.0') {
    Look @('click=#whats-new-done', 'wait=800')
    # Written by the old one itself.
    $spyro = "$data\figures\Spyro.sky" -replace '\\', '\\'
    Look @("invoke=favourite_figure:{`"path`":`"$spyro`",`"on`":true}")
  }
  Save-Answers 'old'
  if ($old -eq '0.4.0') { Look @("shot=$seen\old.png", 'text') } else { See-EveryPage 'old' }
  Close-Omoio
  node try/kept.mjs library $data $games
  if ($LASTEXITCODE -ne 0) { throw "$old did not read the library made for it" }
  node try/kept.mjs note before.json $data $games $local

  $after = Get-Lines
  if ($From -notlike '*by hand') {
    Say 'The new build over it, as the updater in Omoio does'
    # What it passes on: a progress window, start again, an update.
    Install $new '/P', '/R', '/UPDATE'
  } else {
    Say 'The new build over it, by hand, page by page'
    Start-Process (Resolve-Path $new).Path
    Step-Through 'Omoio Setup' 'over'
  }
  Confirm-Up $Version $after
  Save-Screen 'updated'
  if ((Get-FileHash $app).Hash -eq $oldApp) { throw 'omoio.exe is still the old one' }
  'omoio.exe is the new one'
  Get-Content $log | Select-Object -Skip $after
  Confirm-One 'updated'
  Confirm-SecondStart
  if (-not (Test-Path $gameLink)) { throw "the game's own shortcut is gone" }
  "the game's own shortcut is still there"
  Close-Omoio
  $wrong = @()
  node try/kept.mjs library $data $games
  if ($LASTEXITCODE -ne 0) { $wrong += 'the update lost something' }
  node try/kept.mjs changes before.json $data $games $local
  if ($LASTEXITCODE -ne 0) { $wrong += 'the update took a file' }

  Say 'Every page after the update'
  Start-ToLook $Version
  Look @("shot=$seen\updated-page.png", 'text')
  Confirm-Language 'en' 'Library'
  $news = node try/drive.mjs 'invoke=whats_new_due'
  "what is new is shown: $news"
  if ($news -ne 'true') { $wrong += 'the news is not shown' } else { Look @('click=#whats-new-done', 'wait=800') }
  $offer = node try/drive.mjs 'js=document.querySelector(".language-offer")?.innerText ?? "none"'
  "the offer of another language: $offer"
  if ($offer -ne 'none') { $wrong += 'another language is offered on an English Windows' }
  Save-Answers 'new'
  node try/kept.mjs answers "$seen\old" "$seen\new"
  if ($LASTEXITCODE -ne 0) { $wrong += 'Omoio reads something differently' }
  See-EveryPage 'updated'
  Look @('click=.place[data-view=library]', 'wait=800', 'click=.rail-item[data-game]', 'wait=2500', "shot=$seen\game-page.png", 'text')
  Close-Omoio
  Get-ItemProperty $key | Select-Object DisplayName, DisplayVersion, InstallLocation | Format-List
  node try/kept.mjs library $data $games
  if ($LASTEXITCODE -ne 0) { $wrong += 'something was lost once it had been used' }

  $keeps = $From -notlike '*by hand'
  Say "Uninstalled by hand, with the box for its data $(if ($keeps) { 'left as it is' } else { 'ticked' })"
  if ($keeps) { node try/kept.mjs note before.json $data $games "$local\rpcs3" }
  else { node try/kept.mjs note before.json $games "$local\rpcs3\games" }
  Start-Process (Get-Uninstaller)
  if ($keeps) { Step-Through 'Omoio Uninstall' 'uninstall' } else { Step-Through 'Omoio Uninstall' 'uninstall' '*application data*' }
  Start-Sleep 5
  Show-Left
  if ($keeps) { node try/kept.mjs same before.json $data $games "$local\rpcs3" }
  else { node try/kept.mjs same before.json $games "$local\rpcs3\games" }
  if ($LASTEXITCODE -ne 0) { $wrong += 'uninstalling took something of the player''s' }
  if ((Test-Path $app) -or (Test-Path $key)) { $wrong += 'Omoio is still there' }
  if (Test-Path $gameLink) { $wrong += 'a shortcut to a game is left, to an Omoio that is gone' }
  if (-not $keeps -and (Test-Path $data)) { $wrong += 'its data is still there' }
  if ($wrong) { throw ($wrong -join '; ') }
}
Say 'All of it went as it should'
