// A small Wii U program of our own that says what is in its save, and what is
// held on the GamePad, with OSReport, which Cemu writes in its log when told to.
#include <coreinit/debug.h>
#include <coreinit/filesystem.h>
#include <coreinit/thread.h>
#include <coreinit/time.h>
#include <nn/save.h>
#include <vpad/input.h>
#include <whb/log.h>
#include <whb/log_console.h>
#include <whb/proc.h>

static void say_save(void)
{
   static FSClient client;
   static FSCmdBlock block;
   static char text[64] __attribute__((aligned(64)));
   FSInit();
   FSAddClient(&client, FS_ERROR_FLAG_NONE);
   FSInitCmdBlock(&block);
   SAVEInit();
   // The console's first account
   SAVEInitSaveDir(1);
   FSFileHandle file;
   if (SAVEOpenFile(&client, &block, 1, "Save_Header", "r", &file, FS_ERROR_FLAG_ALL) != FS_STATUS_OK) {
      OSReport("TITLE has no save\n");
      return;
   }
   FSReadFile(&client, &block, (uint8_t *)text, 1, sizeof(text) - 1, file, 0, FS_ERROR_FLAG_ALL);
   FSCloseFile(&client, &block, file, FS_ERROR_FLAG_ALL);
   OSReport("TITLE save says %s\n", text);
}

int main(int argc, char **argv)
{
   (void)argc; (void)argv;
   WHBProcInit();
   WHBLogConsoleInit();
   WHBLogPrintf("Omoio's test of controllers");
   VPADInit();
   say_save();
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
