// Says which controllers SDL has and what is pressed on them, as an emulator
// hears it. Built with SDL 2 and with SDL 3 for Omoio's Linux test
// (src-tauri/src/linux/pads_proof.rs).
//   pad <how many with this id came before>_<id>|<name> <how many with this name came before>
//   <the same id> <button or trigger> <1 or 0>
#include <stdio.h>
#include <string.h>

#ifdef SDL3
#include <SDL3/SDL.h>
#define Pad SDL_Gamepad
#define DOWN SDL_EVENT_GAMEPAD_BUTTON_DOWN
#define UP SDL_EVENT_GAMEPAD_BUTTON_UP
#define AXIS SDL_EVENT_GAMEPAD_AXIS_MOTION
#define BUTTON(e) e.gbutton.which, SDL_GetGamepadStringForButton(e.gbutton.button)
#define MOVED e.gaxis
#define AXIS_NAME(a) SDL_GetGamepadStringForAxis(a)
#define TRIGGER SDL_GAMEPAD_AXIS_LEFT_TRIGGER
#else
#include <SDL.h>
#define Pad SDL_GameController
#define DOWN SDL_CONTROLLERBUTTONDOWN
#define UP SDL_CONTROLLERBUTTONUP
#define AXIS SDL_CONTROLLERAXISMOTION
#define BUTTON(e) e.cbutton.which, SDL_GameControllerGetStringForButton(e.cbutton.button)
#define MOVED e.caxis
#define AXIS_NAME(a) SDL_GameControllerGetStringForAxis(a)
#define TRIGGER SDL_CONTROLLER_AXIS_TRIGGERLEFT
#endif

static struct { SDL_JoystickID which; char id[48], guid[33], name[128]; int pulled[8]; } pads[32];
static int count;

static void add(Pad *pad, SDL_JoystickID which, const char *name)
{
    if (!pad || count == 32)
        return;
#ifdef SDL3
    SDL_GUIDToString(SDL_GetJoystickGUID(SDL_GetGamepadJoystick(pad)), pads[count].guid, 33);
#else
    SDL_JoystickGetGUIDString(SDL_JoystickGetGUID(SDL_GameControllerGetJoystick(pad)), pads[count].guid, 33);
#endif
    snprintf(pads[count].name, sizeof pads[count].name, "%s", name);
    int guids = 0, names = 0;
    for (int i = 0; i < count; i++) {
        guids += !strcmp(pads[i].guid, pads[count].guid);
        names += !strcmp(pads[i].name, pads[count].name);
    }
    snprintf(pads[count].id, sizeof pads[count].id, "%d_%s", guids, pads[count].guid);
    pads[count].which = which;
    printf("pad %s|%s %d\n", pads[count].id, name, names);
    count++;
}

static void say(SDL_JoystickID which, const char *what, int down)
{
    for (int i = 0; i < count; i++)
        if (pads[i].which == which)
            printf("%s %s %d\n", pads[i].id, what, down);
}

int main(int argc, char **argv)
{
    (void)argc; (void)argv;
    setvbuf(stdout, NULL, _IOLBF, 0);
    SDL_SetHint("SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", "1");
    // As Cemu does, which the environment has to overrule
    SDL_SetHint("SDL_JOYSTICK_HIDAPI_PS4", "1");
    SDL_SetHint("SDL_JOYSTICK_HIDAPI_PS5", "1");
    SDL_SetHint("SDL_JOYSTICK_HIDAPI_SWITCH", "1");
#ifdef SDL3
    if (!SDL_Init(SDL_INIT_GAMEPAD))
        return 1;
    int found;
    SDL_JoystickID *ids = SDL_GetGamepads(&found);
    for (int i = 0; i < found; i++) {
        Pad *pad = SDL_OpenGamepad(ids[i]);
        add(pad, ids[i], SDL_GetGamepadName(pad));
    }
#else
    if (SDL_Init(SDL_INIT_GAMECONTROLLER) < 0)
        return 1;
    for (int i = 0; i < SDL_NumJoysticks(); i++) {
        Pad *pad = SDL_IsGameController(i) ? SDL_GameControllerOpen(i) : NULL;
        add(pad, pad ? SDL_JoystickInstanceID(SDL_GameControllerGetJoystick(pad)) : 0, pad ? SDL_GameControllerName(pad) : "");
    }
#endif
    printf("ready\n");
    for (;;) {
        SDL_Event e;
        while (SDL_PollEvent(&e)) {
            if (e.type == DOWN || e.type == UP)
                say(BUTTON(e), e.type == DOWN);
            if (e.type == AXIS && MOVED.axis >= TRIGGER) {
                for (int i = 0; i < count; i++) {
                    int pulled = MOVED.value > 16000;
                    if (pads[i].which != MOVED.which || pads[i].pulled[MOVED.axis] == pulled)
                        continue;
                    pads[i].pulled[MOVED.axis] = pulled;
                    say(MOVED.which, AXIS_NAME(MOVED.axis), pulled);
                }
            }
        }
        SDL_Delay(5);
    }
}
