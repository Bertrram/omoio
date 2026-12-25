# What Windows says about the stand-in portal. Fails unless it runs on $want.
param([string]$want, [string]$inf)
for ($i = 0; $i -lt 30; $i++) {
  $nodes = @(Get-CimInstance Win32_PnPEntity | Where-Object PNPDeviceID -match 'VID_1430')
  $portal = $nodes | Where-Object PNPDeviceID -like 'USB\*'
  $right = $portal.Service -eq $want -and $portal.ConfigManagerErrorCode -eq 0
  if ($right -and $inf) { $right = (Get-PnpDeviceProperty -InstanceId $portal.PNPDeviceID -KeyName DEVPKEY_Device_DriverInfPath).Data -eq $inf }
  if ($right) { break }
  Start-Sleep 1
}
$nodes | Format-List PNPDeviceID, Name, PNPClass, ClassGuid, Service, ConfigManagerErrorCode, HardwareID, CompatibleID
if ($portal) { pnputil /enum-devices /instanceid $portal.PNPDeviceID /drivers }
if (-not $right) { Write-Host "Wanted $want, found '$($portal.Service)', problem '$($portal.ConfigManagerErrorCode)'"; exit 1 }
exit 0
