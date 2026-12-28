# Omoio's Cemu for Linux

Cemu 2.6 with Omoio's additions, built from
[Bertrram/Cemu](https://github.com/Bertrram/Cemu) tag `v2.6-4` (MPL-2.0).

## Build

    ./build.sh WORKDIR

Docker builds in ubuntu:22.04 and leaves `WORKDIR/out/cemu-2.6-4-linux-x64.tar.zst`
and its `.sha256`, which Omoio ships as `emulators/` resources. It needs about
6 GB of disk. `JOBS` (3), `MEMORY` (4g), `CPUS` (3) and `DOCKER` (`sudo docker`
where needed) can be set. A second run reuses the clone and the build tree.

The archive unpacks to `Cemu_2.6-4/`: the program `Cemu`, `gameProfiles`,
`resources`, `lib` (libraries a desktop may lack, found through the program's
rpath), `licences`, `patches`, `LICENSE.txt` and `SOURCE.txt`.

## Patches

- `0001` ignores the `APPIMAGE` of a launcher. Omoio's own AppImage passes it
  on, and Cemu would look for `portable` beside Omoio and offer to update it.
- `0002` writes a figure's file through at once, and lets a failed save be
  noticed ("ok not saved"), as on Windows.
- `0003` stops `create` from emptying a file that differs only in case.
- `0004` gives the pad server's reader a time limit on Linux, so it asks a
  silent server again.

## Running it

- A folder named `portable` beside `Cemu` holds all of its data: settings,
  keys, saves (`mlc01`), shader caches and the log.
- `Cemu -g <game>`, with `GDK_BACKEND=x11` and `SDL_VIDEODRIVER=x11`.
- The portal server is set in `portable/settings.xml`
  (`<SkylandersIPC><enabled>`, `<port>`) and listens on 127.0.0.1 while a game
  runs. Figure paths must be absolute.
