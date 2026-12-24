# Omoio's own switch, as Omoio starts it with permission, and then what Omoio
# says the portal is. Fails unless it ends well and the state is $want.
param([string]$want, [string]$word)
if ($word) {
  & .\omoio.exe $word
  "omoio.exe $word ended with 0x{0:x}" -f $LASTEXITCODE
  if ($LASTEXITCODE) { exit 1 }
}
$env:OMOIO_PORTAL = $want
& .\tests.exe --ignored --nocapture the_portal_here_is_in_the_state_it_should_be
exit $LASTEXITCODE
