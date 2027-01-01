// A small Wii U program of our own that says what is held on the GamePad, with
// OSReport, which Cemu writes in its log when told to.
#include <coreinit/debug.h>
#include <coreinit/thread.h>
#include <coreinit/time.h>
#include <vpad/input.h>
#include <whb/log.h>
#include <whb/log_console.h>
#include <whb/proc.h>

int main(int argc, char **argv)
{
   (void)argc; (void)argv;
   WHBProcInit();
   WHBLogConsoleInit();
   WHBLogPrintf("Omoio's test of controllers");
   VPADInit();
   OSReport("TITLE started\n");
   uint32_t held = 0;
   while (WHBProcIsRunning()) {
      VPADStatus pad;
      VPADReadError error = VPAD_READ_NO_SAMPLES;
      VPADRead(VPAD_CHAN_0, &pad, 1, &error);
      if (error == VPAD_READ_SUCCESS && pad.hold != held) {
         held = pad.hold;
         OSReport("TITLE buttons %04x\n", (unsigned)held);
      }
      WHBLogConsoleDraw();
      OSSleepTicks(OSMillisecondsToTicks(16));
   }
   WHBLogConsoleFree();
   WHBProcShutdown();
   return 0;
}
