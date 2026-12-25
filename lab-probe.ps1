param($id)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Name W -Namespace L -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l); [DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr h, System.IntPtr a, int x, int y, int cx, int cy, uint f);'
$A = [System.Windows.Automation.AutomationElement]
$T = [System.Windows.Automation.TreeScope]
$C = [System.Windows.Automation.ControlType]
function Cond($p, $v) { New-Object System.Windows.Automation.PropertyCondition $p, $v }
$mine = Cond $A::ProcessIdProperty ([int]$id)
function Tops { $A::RootElement.FindAll($T::Children, $mine) }
function Item($label) {
  for ($i = 0; $i -lt 50; $i++) {
    foreach ($w in Tops) {
      $f = $w.FindFirst($T::Descendants, (New-Object System.Windows.Automation.AndCondition (Cond $A::NameProperty $label), (Cond $A::ControlTypeProperty $C::MenuItem)))
      if ($f) { return $f }
    }
    Start-Sleep -Milliseconds 100
  }
}
foreach ($l in "Tools", "Emulated USB Devices") { (Item $l).GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand(); Start-Sleep 1 }
(Item "Skylanders Portal").GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep 2
$m = $A::RootElement.FindFirst($T::Subtree, (Cond $A::NameProperty "Skylanders Manager"))
"manager: $($m.Current.Name) $($m.Current.BoundingRectangle)"
$h = [IntPtr]$m.Current.NativeWindowHandle
foreach ($kid in $m.FindAll($T::Children, [System.Windows.Automation.Condition]::TrueCondition)) { "child: $($kid.Current.ControlType.ProgrammaticName) '$($kid.Current.Name)' $($kid.Current.BoundingRectangle)" }
$list = $m.FindFirst($T::Children, (Cond $A::ControlTypeProperty $C::List))
function Say($what) {
  $rows = $list.FindAll($T::Children, (Cond $A::ControlTypeProperty $C::ListItem))
  $names = @($rows | % { $_.Current.Name })
  $sel = @($list.GetCurrentPattern([System.Windows.Automation.SelectionPattern]::Pattern).Current.GetSelection() | % { $_.Current.Name })
  "$what : $($names.Count) rows, '$($names[0])' to '$($names[-1])', picked '$($sel -join '|')'"
}
Say "opened"
$list.SetFocus(); Say "focused"
foreach ($k in 0x24, 0x22, 0x22, 0x22, 0x28, 0x28, 0x23) {
  [L.W]::PostMessageW($h, 0x100, [IntPtr]$k, [IntPtr]1) | Out-Null
  [L.W]::PostMessageW($h, 0x101, [IntPtr]$k, [IntPtr]3221225473) | Out-Null
  Start-Sleep -Milliseconds 500; Say ("key {0:x}" -f $k)
}
[L.W]::SetWindowPos($h, 0, -32000, -32000, 0, 0, 0x15) | Out-Null
Start-Sleep 1; Say "off the screen"
[L.W]::PostMessageW($h, 0x100, [IntPtr]0x24, [IntPtr]1) | Out-Null
Start-Sleep 1; Say "off the screen, home"
[L.W]::SetWindowPos($h, 0, -32000, -32000, 900, 10500, 0x14) | Out-Null
Start-Sleep 1; Say "off the screen, tall"
"now $($m.Current.BoundingRectangle)"
