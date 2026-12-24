# What Windows says about the stand-in portal. Fails unless it runs on $want.
param([string]$want)
for ($i = 0; $i -lt 30; $i++) {
  $portal = Get-PnpDevice -PresentOnly -ErrorAction SilentlyContinue | Where-Object InstanceId -like 'USB\VID_1430&PID_0150\*'
  $service = if ($portal) { ($portal | Get-PnpDeviceProperty DEVPKEY_Device_Service).Data }
  if ($service -eq $want -and $portal.Status -eq 'OK') { break }
  Start-Sleep 1
}
Get-PnpDevice -PresentOnly | Where-Object InstanceId -match 'VID_1430' | Format-Table Status, Class, FriendlyName, Problem, InstanceId -AutoSize | Out-String -Width 200
if ($portal) {
  $portal | Get-PnpDeviceProperty DEVPKEY_Device_Service, DEVPKEY_Device_DriverInfPath, DEVPKEY_Device_DriverInfSection, DEVPKEY_Device_ClassGuid, DEVPKEY_Device_ProblemCode, DEVPKEY_Device_HardwareIds, DEVPKEY_Device_CompatibleIds | Format-Table KeyName, Data -AutoSize | Out-String -Width 200
}
if ($service -ne $want -or $portal.Status -ne 'OK') { Write-Host "Wanted $want, found '$service' '$($portal.Status)'"; exit 1 }
exit 0
