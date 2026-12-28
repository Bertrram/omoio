<p align="center"><img src="Images/Icon/omoio-icon.svg" width="88" alt="Omoio logo"></p>
<h1 align="center">Omoio</h1>
<p align="center">Your PS3, Wii U, Wii, GameCube and 3DS games in one library.<br>Press Play and Omoio sets up the emulator for you.</p>
<p align="center"><b><a href="https://omoio.app">Download for Windows</a></b> · <a href="#linux">Linux (community port)</a> · <a href="https://youtu.be/hGOlxon-QVM">Setup guide</a> · <a href="https://discord.gg/ghnAm5CbdP">Discord</a> · <a href="https://ko-fi.com/omoio">Ko-fi</a></p>

![Omoio's library, with Skylanders Giants ready to carry on playing](design/screenshots/readme/library.webp)

Omoio is a free, open source game library for Windows, with a community port to
Linux ([below](#linux)). You add dumps of games
you own, and Omoio installs the emulators, sets up your controller and starts
the game in its own window. If you have Skylanders games, it puts the figures on
the portal for you, so you don't need the toys or the portal.

> [!NOTE]
> Omoio is in early development, so you may run into faults. The known ones, and
> what to do, are [on the site](https://omoio.app/skylanders#problems). Tell us about
> others on [Discord](https://discord.gg/ghnAm5CbdP) or [open an issue](../../issues).

Downloaded more than 20,000 times by 27 December 2026, updates included.

| [![Watch the Omoio trailer on YouTube](design/screenshots/readme/trailer.webp)](https://youtu.be/UqSZeP9NxYU) | [![Watch the setup guide on YouTube](design/screenshots/readme/guide.webp)](https://youtu.be/hGOlxon-QVM) |
|---|---|
| **[The trailer](https://youtu.be/UqSZeP9NxYU)**<br>What Omoio does, in a minute. | **[The setup guide](https://youtu.be/hGOlxon-QVM)**<br>Every step from download to Play, in 4 minutes. |

**On this page:** [What you get](#what-you-get) · [Consoles](#consoles) · [Install](#install) · [Linux](#linux) · [Play with a friend](#play-with-a-friend-beta) · [Skylanders](#skylanders) · [Disney Infinity and LEGO Dimensions](#disney-infinity-and-lego-dimensions) · [Q&A](#qa) · [The plan](#the-plan) · [Build](#build)

## What you get

| ![The portal menu over SWAP Force, with Blast Zone and Boom Jet on the portal](design/screenshots/readme/portal.webp) | ![The Skylanders page, with Horn Blast Whirlwind's level, gold and time played](design/screenshots/readme/figures.webp) |
|---|---|
| **A portal menu for Skylanders**<br>Pick any figure with your controller and it goes on the portal. You can mix swappers, too. | **How far each Skylander has come**<br>Level, gold, time played and upgrades, read from the file your game wrote. |

| ![Horn Blast Whirlwind's upgrades, six of nine bought](design/screenshots/readme/upgrades.webp) | ![The One element game mode, which drew Magic](design/screenshots/readme/modes.webp) |
|---|---|
| **Every upgrade**<br>What you've bought, what's left and what it costs, with the game's own names and pictures. | **Game modes**<br>Five new ways to play an old Skylanders game, with Skylanders that Omoio draws for you. |

| ![Skylanders Giants' trophies on PS3](design/screenshots/readme/trophies.webp) | ![Big Picture, with Skylanders Giants picked](design/screenshots/readme/big-picture.webp) |
|---|---|
| **PS3 trophies**<br>The ones you have and the ones you don't. A hidden one stays secret until you press it. | **Big Picture**<br>Your library on a TV, with a controller. View and Menu together take you out of a game and back in. |

<sub>Covers come from [RAWG](https://rawg.io). Pictures of figures, upgrades and trophies are read from your own copy of the game. Omoio doesn't come with them.</sub>

<details>
<summary>Everything else Omoio does</summary>
<br>

- One library for every system. Import a folder, a zip or 7z file, or scan a
  whole drive at once.
- Games run inside Omoio's window, fullscreen with F11, and you never see the
  emulator.
- Your games, saves, trophies and figures brought over from the RPCS3, Dolphin,
  Cemu or Azahar you had before.
- RPCS3, Cemu, Dolphin and Azahar installed for you. RPCS3 is kept up to date,
  and Dolphin and Azahar are updated to the newest version Omoio has been tested
  with. Cemu is Omoio's own build of Cemu 2.6, which adds a portal server for the
  Skylanders portal menu and plays Trap Team's portal speaker.
- One controller layout for PS3, Wii U, Wii and 3DS games, set by pressing the
  buttons, for up to four players (one on 3DS).
- Big Picture for a TV and a controller, with each game's settings, community
  packs and saves inside it. The game keeps running while you're there.
- Keyboard and mouse for any player, on every system. W A S D move, the mouse
  buttons attack and the mouse aims, and every key can be changed.
- A Skylanders portal menu that puts figures, traps, vehicles and crystals on
  the portal from your controller, in Spyro's Adventure, Giants, SWAP Force and
  Trap Team on PS3, in SWAP Force, Trap Team, SuperChargers and Imaginators on
  Wii U and in Spyro's Adventure on Wii. The other PS3, Wii U and Wii versions
  have it too, but nobody has tested it in them yet.
- An Infinity Base menu for Disney Infinity and a Toy Pad menu for LEGO
  Dimensions, on PS3, with each figure's own picture read from your copy of the
  game.
- Game modes for Skylanders games: Unboxing, Last one standing, Surprise, One
  element and Daily three. Omoio draws the Skylanders and you play the game with
  them.
- A Skylanders page with every Skylander you've used: its level, gold, time
  played and upgrades, read from the file your game wrote.
- The trophies of a PS3 game, the ones you have and the ones you don't, with a
  hidden one kept secret until you press it.
- Play time for every game, and when you last played it. The library can be
  sorted by either.
- Play with a friend over the internet, in beta, in PS3, Wii U and Wii games. The
  game runs on your PC, and your friend sees and hears it on theirs and plays with
  their own controller, or keyboard and mouse. You can invite them in the middle of
  a game, and duel in four of the Skylanders games.
- Omoio in English, German, Spanish, French, Italian or Danish, chosen in Settings.
- One game language for PS3, Wii U, Wii and GameCube. Games start in it when
  they have it. 3DS games keep the language set in Azahar.
- When a game ends unexpectedly, Logs in Settings says so, with what
  the emulator and Windows reported.
- Community packs: RPCS3's patches for PS3 games and Cemu's graphic packs for
  Wii U games, downloaded with one press, and packs and mods of your own for Wii U
  games. Wii and GameCube games get the patches and cheat codes that come with
  Dolphin, ready to switch on, and the graphics mods Dolphin comes with too. For
  Skylanders: Spyro's Adventure and Giants that's Bloom Removal, Bloom Blurred
  and Native Resolution Bloom.
- Saves copied after you play, for PS3, Wii U, Wii, GameCube and 3DS games. The
  game's page keeps the copies, makes one whenever you want and puts an older one
  back.
- For PS3 games, official updates and RPCS3's settings for each game. Saves are
  backed up before every update. Homebrew installs from a .pkg you already
  have.
- For Wii U games, Cemu's settings for each game, VSync included, and a choice of
  up to 244 frames a second where a community pack has it, as for all six
  Skylanders games. SWAP Force, Trap Team and Imaginators held 60 in 4K on our PC.
  Unpacked folders and .wua files work as they are, and disc images are read with
  your own keys.
- For Wii and GameCube games, disc images play where they are, and so do a
  disc's files unpacked into a folder. In a Wii game your pad is a Wii Remote
  with a Nunchuk, and Dolphin's picture is sized for your screen. A game can be
  drawn with textures of your own. The five Skylanders games can be set to run
  at 60 frames a second or more. Spyro's Adventure held 60 on our PC, and the
  others haven't been tried.
- For 3DS games, decrypted dumps play where they are, with the upper screen
  large and the lower one beside it.
- A catalogue of PS3, Wii U, Wii and GameCube games that tells you how well
  each one runs, from [RPCS3's compatibility list](https://rpcs3.net/compatibility),
  the [Cemu wiki](https://wiki.cemu.info/) and the
  [Dolphin wiki](https://wiki.dolphin-emu.org/) (CC BY-SA 3.0). If a game you
  import may not run well, Omoio says so first and points to another console's
  version that runs better, when there is one.
- Real covers from RAWG if you add a free key. Without one, Omoio shows the
  game's own picture (ICON0 for PS3, the boot picture or icon for Wii U, the
  banner for GameCube, the save's banner for Wii and the icon for 3DS), and
  draws a tile when there is none.

</details>

## Consoles

| Console | Emulator | What you can import |
|---|---|---|
| **PS3** | RPCS3 | Game folders and .iso. An encrypted .iso needs the .dkey from your own dump beside it |
| **Wii U** | Cemu | Unpacked folders and .wua. Disc images (.wud, .wux) need your own keys |
| **Wii, GameCube** | Dolphin | .iso, .rvz, .wbfs, .gcm, .wia, .gcz, .ciso, .tgc and unpacked discs |
| **3DS** | Azahar | Decrypted .3ds, .cci, .cxi and .cia, and .3dsx homebrew |

Folders can also be in a .zip or .7z, and Omoio can scan a whole drive at once.

## Install

1. Download Omoio from [omoio.app](https://omoio.app) or from
   [Releases](../../releases), and run it. It doesn't need admin rights.
2. Pick your consoles. Omoio installs the emulators for them. PS3 games also need
   Sony's free firmware: if it isn't in your Downloads folder yet, Omoio
   opens Sony's page. You download it there, and Omoio installs it.
3. Import your games and press **Play**.

> [!IMPORTANT]
> Windows may warn you, because the installer isn't code signed yet. Click **More
> info**, then **Run anyway**.

<details>
<summary>The Windows warnings, step by step</summary>
<br>

The installer isn't code signed yet, so Windows may warn you twice.

1. Edge may say the file isn't commonly downloaded. Point at it in the downloads
   list, open the menu with the three dots and choose **Keep**, then **Show
   more** and **Keep anyway**.
2. If Windows shows a blue SmartScreen box when you open the file, click **More
   info**, then **Run anyway**.

A signing certificate costs money every year, so Omoio doesn't have one yet.
Download Omoio only from omoio.app or from the releases here. If your antivirus
names a threat, don't run the file, and open an issue with what it said.

</details>

<details>
<summary>Updates, and what else gets installed</summary>
<br>

The emulators need Microsoft's Visual C++ runtime, which Windows doesn't come
with. If it's missing or too old, Omoio installs it before the first emulator,
or before a game starts. That one step needs admin rights, so Windows asks
first.

From 0.2.2 on, Omoio updates itself. It downloads a new version in the
background and asks before it restarts, never while a game is running. If you
have an older version, install the newest one once by hand; it keeps your
library. Automatic updates can be switched off in Settings, for Omoio and for
the emulators separately.

</details>

## Linux

> [!IMPORTANT]
> This is a community port. It is not an official Omoio release, and faults in
> it are the port's, so don't take them to upstream's support first.

For x86_64 with glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and
later). There is no download on omoio.app: build the packages yourself (see
[Build](#build)) or take them from whoever runs the port.

| Your system | How |
|---|---|
| Debian, Ubuntu, Mint | `sudo apt install ./Omoio_0.6.0_amd64.deb` |
| Fedora | `sudo dnf install ./Omoio-0.6.0-1.x86_64.rpm` |
| Arch | `makepkg -si` in `packaging/linux/arch` |
| Anything else | `chmod +x Omoio_0.6.0_amd64.AppImage` and run it. Without FUSE, run it with `--appimage-extract-and-run`. |

**What is needed.** A graphics driver with Vulkan and OpenGL, PulseAudio or
PipeWire, the accessibility bus (`at-spi2-core`, which the portal menus work
the emulators through), `bash` and `xdg-utils`. The packages ask for the rest. The emulators
are installed by Omoio, inside its own data folder
(`~/.local/share/Omoio`), so your own emulators are left alone.

**X11.** Games run inside Omoio's window, which Wayland doesn't allow between
programs, so Omoio and the emulators run on X11. In a Wayland session they run
under XWayland.

**Fullscreen.** F11 puts the game over the whole screen and back. A fullscreen
game is a window of its own to your desktop: it is in the overview and the
taskbar, Super and Alt+Tab take you elsewhere and the game stays there, without
taking the screen back. Come back to it the way you would to any window. In a
game with a figure menu, open the menu (PS or Guide button, or Tab) and press
View, Share or Minus (G on the keyboard) for Game: invite a friend, leave
fullscreen, go to Big Picture or stop the game with the controller. Games without
a figure menu have no such button: use F11 and Stop in Omoio's window.

PlayStation controllers work through SDL in RPCS3. With no controller chosen for
player 1, Cemu and Dolphin also hear one that is plugged in after Play.

**Controllers and the Skylanders portal.** The .deb, .rpm and Arch packages
install a udev rule that gives you the virtual controller a friend needs in a
PS3 game, PlayStation and Nintendo controllers, and a real Skylanders portal
("My own portal"; the Xbox 360 portal doesn't work). On your own portal the game
writes progress to your real figures, as on a console. With the AppImage, put the
same rule in place once, then plug the devices in again:

```
./Omoio_0.6.0_amd64.AppImage --appimage-extract 'usr/lib/udev/rules.d/*'
sudo cp squashfs-root/usr/lib/udev/rules.d/60-omoio-uinput.rules /etc/udev/rules.d/
echo uinput | sudo tee /etc/modules-load.d/omoio-uinput.conf
sudo modprobe uinput
sudo udevadm control --reload-rules
sudo udevadm trigger --name-match=uinput --action=add
rm -r squashfs-root
```

**Updates.** Omoio itself does not update on Linux: install a newer package. The
emulators update from inside Omoio as on Windows.

**Known limits.**

- Emulators and portal menus have been tested on virtual displays with
  homebrew. Full real-game sessions on a real desktop display, real
  controllers in-game, and the Steam Deck have not been tested end to end yet.
- Plug in your controller before pressing Play where you can. A controller you
  chose and saved is found again by Dolphin and RPCS3 when plugged in later,
  and Azahar takes any controller at any time. Unplugging a PlayStation
  controller and plugging it back in during an RPCS3 game has not been tried on
  real hardware since it was changed.
- Fullscreen, Super and Alt+Tab were tested with openbox, xfwm4 and GNOME's
  Mutter on virtual displays, not yet with a real game on a real desktop.
- The udev rule was verified on Fedora 45 with `/dev/uinput` (creating and
  reading the virtual Xbox 360 controller) and read-only USB access to a real
  Wii Skylanders portal; playing a game with a real portal has not been tested
  yet.
- Hiding the figure menus from streams is not available.
- How an emulator ended is told from its exit and the system's journal. Seeing
  that the system ran out of memory needs the right to read the journal
  (the `adm` or `systemd-journal` group).

## Play with a friend (beta)

![Skylanders Spyro's Adventure on your PC and on your friend's PC](design/screenshots/readme/friend.webp)

Your friend sees and hears the game on their own PC and plays with their own
controller, or keyboard and mouse. It works in PS3, Wii U and Wii games, and only you need the game.

1. Open a game's page and choose **Play with a friend**. You get a code.
2. Your friend chooses **Join a friend** in their Omoio and types it.
3. You say yes, and start the game.

Already playing? Press **Invite a player** in Omoio's window. A PS3 game goes on
while your friend gets in. Other games may have to restart first, so save before
you say yes.

There are no accounts. You both need Omoio 0.5.0 or newer. This is new. We've
played it with two copies of Omoio on one PC, not between two homes, and some
home networks can't connect to each other, so tell us how it goes.

<details>
<summary>Two players, taking turns, duels and the PS3 driver</summary>
<br>

- **Two players:** your friend is player 2. This works in games with two players
  on one TV.
- **Your controller:** you keep yours when a friend joins, also when it was set up as
  player 2's. If player 1 is set to the keyboard, Omoio says how to change that.
- **Take turns:** you share one controller and pass it with a button. This works
  in one-player games too, and you can always take it back.
- **A friend who drops out:** Omoio tries to get them back for five minutes. After
  that, or if they left, they press **Join again** and you let them in, without a
  new code, while the game runs and within an hour. For this you both need 0.6.0 or newer.

In a Skylanders game on PS3 or Wii, you put on the figures for both of you. In
the Wii U games, as two players, your friend can also put their own Skylanders on
your portal, and what they earn goes home with them. This has been tried in SWAP
Force and Imaginators.

You can also duel: best of three, with fully upgraded Skylanders that Omoio
lends you both. You fight in Spyro's Adventure on Wii, Giants on PS3 and SWAP
Force on Wii U, and race in Imaginators on Wii U, in the game's own vehicles.
They are gone after the duel, though the game may still count them in the host's
collection. There are no duels in Trap Team or SuperChargers.

A PS3 game needs a Windows driver on your PC, called ViGEmBus, so RPCS3 can see
your friend's controller. Omoio downloads its makers' own installer when you
press the button for it, and Windows asks for your permission. The makers stopped
updating it in 2023. Your friend doesn't need it, and no other console does.
Since 0.5.1 Omoio should find your friend's controller also when your own Xbox
controller is on. In 0.5.0 it could miss it.

What your friend and our server get to see is on the
[privacy page](https://omoio.app/privacy#friend).

</details>

## Skylanders

Skylanders games need figures on a portal. Omoio opens a menu over the game
instead: press your controller's home button (Guide, PS or Home), or Insert or
Tab on the keyboard, pick a character, and it goes on the portal. It keeps what
it earns.

Most of the games came out on several consoles, and one version usually runs
better than the others.

| Game | Play this one | The others |
|---|---|---|
| Spyro's Adventure | **Wii.** Played with the portal menu, and as both host and friend, and in duels, on one PC. Rated Perfect in Dolphin. | PS3: has the menu, but a fault in RPCS3 can freeze the picture at random. Wii U: sold in Japan only, has the menu, not tested. |
| Giants | **PS3.** Played with the portal menu, and as both host and friend, and in duels, on one PC. Rated Playable in RPCS3. Some players get stuck after a level or after changing figures. On the European disc Omoio turns on two patches of its own against one cause. [What to do](https://omoio.app/skylanders#giants). | Wii and Wii U: have the menu, not tested. On the Wii U, only player 1 can play for now. |
| SWAP Force | **Wii U.** Played with the portal menu, and as both host and friend, and in duels, on one PC. | PS3: played with the portal menu too. Wii: has the menu, not tested. |
| Trap Team | **Wii U.** Played with the portal menu and its villains. Player 2 has to join with a button. [How](https://omoio.app/skylanders#trap-team). | PS3: has the menu, but the game runs poorly in RPCS3, with drops and lag. Wii: has the menu, not tested. |
| SuperChargers | **Wii U.** Played with the portal menu. Rated Perfect in Cemu. | PS3: has the menu, not tested. Wii: a different game, SuperChargers Racing, which has the menu, not tested. |
| Imaginators | **Wii U.** Played with the portal menu, a Sensei and new Creation Crystals, and in duels on one PC. | PS3: has the menu, not tested. Senseis and Creation Crystals made in an emulator don't work there, so play it with Skylanders from the earlier games. Nobody knows yet whether the story starts without a crystal. |

Omoio also says which version to play when you set it up, in the catalogue and
on a game's page.

<sub>Played means that version was played in Omoio, not that its whole story was finished. Ratings come from the emulators' own compatibility lists. Omoio doesn't run the Xbox 360 versions yet.</sub>

<details>
<summary>Using the portal menu</summary>
<br>

During the game, press your controller's home button (Guide, PS or Home), or
Insert or Tab on the keyboard, and the menu opens. You can pick another button
on the game's page. Choose a
character and it goes on the portal, and the same menu takes it off again. The
first time, the emulator's own figure maker makes the figure, and Omoio saves it
so the figure keeps what it has earned. Giants and Trap Masters come first in
each element and Minis last, and a newer game's own come before them: the
SuperChargers in SuperChargers, the Senseis in Imaginators. Trap Masters,
SuperChargers, Senseis and Minis carry a mark, and Giants show the game's own
Giant badge once the pictures are read. In
SWAP Force, swappers can be mixed: pick a top, then a bottom, and each one shows
how it moves.

The Special editions tab has the Christmas, Halloween, Easter and other holiday
figures first, then the Legendary ones, the alternate looks and the chase
variants, such as Snow Flocked Eruptor. A chase variant looks like the ordinary
Skylander in the game, and its tile says so. To find any figure by typing, press
F3, or the right trigger on the pad, or click Search: a name, an element or a
word such as Christmas will do.

On PS3 and Wii U the menu talks to the emulator's own portal server, so a
figure goes on in a moment and no emulator window opens for it. On PS3 that's
RPCS3's server, in RPCS3 builds from 10 October 2026 on. On Wii U it's the
server in Omoio's build of Cemu. Before a figure goes on, Omoio keeps a copy of
its file in a Backups folder inside your figures folder. If a figure loses its
level or a game calls it broken, pick it under Saved, press F2, or Menu on the
pad, and choose Earlier copies to put one back.

The same list makes a figure a favourite, which puts it first in Saved and in a
Favourites tab, a whole swapper as one. It also renames a figure, makes another
of the same Skylander, or starts it over as a new one. The old figure then goes to the Recycle Bin, and a copy stays in Backups, as it does for
a figure you delete. L, or the left trigger on the pad, brings
back the Skylander that was on the portal before this one.

In Spyro's Adventure on Wii, the menu works Dolphin's own Skylanders Manager out
of sight: it puts figures on, takes them off and makes new ones. A figure made
in Cemu or RPCS3 works in Dolphin too.

</details>

<details>
<summary>Traps and villains in Trap Team</summary>
<br>

![The Villains tab in Trap Team, with 2 of 46 villains caught and Sheep Creep in a Shrub Shrieker trap](design/screenshots/portal-villains.jpg)

In Trap Team, traps go on one at a time, as on a real portal. The Villains tab
shows all 46 villains, which ones you've caught and which of your traps holds
each, and picking a villain puts its trap on. A variant, such as Outlaw Brawl
and Chain, shows under its own name. Omoio reads the villain from what the game
saved in the trap. It only reads, and never changes what a game saved.

The Skylanders page in Omoio lists them too: which trap each is in, whether its
quest is done, and where to find the quest.

</details>

<details>
<summary>Vehicles in SuperChargers</summary>
<br>

In SuperChargers, the Vehicles tab is a garage with a column each for land, sea
and sky vehicles, your saved ones first. The game uses one vehicle at a time, so
a vehicle you put on takes the place of the one on the portal. Each vehicle
shows the SuperCharger made for it, and the top face button (Y on an Xbox pad)
puts the two on together, which SuperCharges the vehicle. A saved vehicle keeps
the mods you bought for it. Trophies have a tab of their own, and traps, items
and adventure packs from the earlier games come last, each saying what it does
in this game.

</details>

<details>
<summary>Senseis and Creation Crystals in Imaginators</summary>
<br>

In Imaginators, the Imaginators tab holds your Creation Crystals, the one you
used last first, and choosing one puts it on. Under them is a blank crystal of
each element and design. It always makes a new crystal in a new file, and the
game then asks you to make an Imaginator in it, so a crystal you have is never
used for another. The Senseis tab has a column for each battle class, so a
Knight or a Sorcerer is one look away, and each Sensei says which realms it
opens and what it teaches. Imaginators checks a factory signature on its own
figures that a figure made by an emulator doesn't have, so Omoio turns on
Cemu's Signature Patch, a community pack that takes that check away. It shows
in the game's Community packs, where you can turn it off. On PS3 nothing takes
that check away, so Senseis and Creation Crystals made in an emulator don't work
there, and Omoio says so before you import Imaginators. Figures, traps,
items, vehicles and trophies from the earlier games work too, each saying what
it does in this game.

</details>

<details>
<summary>Where the figures' pictures come from</summary>
<br>

Omoio doesn't come with the figures' pictures. It reads them from your own copy
of the game when you press Get pictures once on the game's page. In Spyro's
Adventure on Wii the magic items and adventure packs get pictures too, small
sprites from the game. A Wii U game imported as an unpacked folder or a .wua
file is read as it is. A Wii U or Wii disc image can't be read as it is, so
Omoio asks first, then has the emulator make a temporary copy, reads the
pictures from it and deletes it again: Cemu makes it for a Wii U game, and
Dolphin's own DolphinTool for a Wii game. Omoio never decrypts a game itself.
It says how much room the copy needs for the few minutes it takes. For a PS3 game it reads the game's folder, or for a disc image copies out the few files that hold the pictures. An encrypted PS3 disc image can't give them. A small
separate program, [omoio-portraits](https://github.com/Bertrram/omoio-portraits), does the reading.
Omoio downloads it only when you ask and checks it before it runs. The pictures
stay on your computer.

</details>

<details>
<summary>Where the menu isn't tested</summary>
<br>

All six games have the menu on PS3, Wii U and Wii, wherever they came out, but
nobody has played some of them with it: SuperChargers and Imaginators on PS3,
Spyro's Adventure and Giants on Wii U, and Giants, SWAP Force, Trap Team and
SuperChargers Racing on Wii. The game's page and the catalogue say so. If you
have one of them, tell us how it goes. In those versions the menu shows Omoio's
own drawings, or the pictures it has read from another of your games.

In Trap Team on Wii, a villain you catch shows in the menu once its trap is off
the portal. The 3DS games and the other Skylanders games aren't supported, and
importing one warns you and names the version where the menu works.

</details>

## Disney Infinity and LEGO Dimensions

On PS3, Disney Infinity 1.0, 2.0 and 3.0 get an Infinity Base menu and LEGO
Dimensions a Toy Pad menu, laid out as the real ones and opened with the same
buttons as the portal menu. They aren't on Wii U or Wii yet.

<details>
<summary>Using the two menus</summary>
<br>

Disney Infinity and LEGO Dimensions on PS3 get menus of their own, through
RPCS3: an Infinity Base and a Toy Pad, laid out as the real ones. They open
with the same buttons as the portal menu. Pick a place on the base or the pad,
then a figure, and it goes on. The first time, RPCS3's own figure maker makes
it, and Omoio saves it so it keeps what it has earned.

In Disney Infinity 1.0, 2.0 and 3.0, each place offers only what fits it in that
game: characters on Player One and Player Two, power discs under them, and play
sets and Toy Box discs on the hexagon. RPCS3 draws these games too bright unless
its colour and depth buffer settings are on, so Omoio switches those on for 1.0
and for the releases of 2.0 and 3.0 that RPCS3 names. Other releases may still
look too bright, and all three games can show blocky squares.

In LEGO Dimensions, minifigures go on any pad and can be moved from one pad to
another when the game asks. For a vehicle or gadget, put a Blank Tag on the
centre pad and build it in the game, which writes it to the tag. The tag then
shows the vehicle's name. On PS3 Omoio can't see the colours the game lights
the pads in.

To name one of your own tags or figures, select it and press F2, or Menu on the
pad. Type the name, then Enter to save or Esc to leave.

Get pictures on the game's page reads the figures' pictures from your own copy
of Disney Infinity 1.0 or LEGO Dimensions, as it does for Skylanders. The menus
aren't on Wii U or Wii yet. They are new, so tell us how they go.

</details>

## Q&A

<details>
<summary>I already use RPCS3, Cemu or Dolphin. What does Omoio add?</summary>
<br>

The emulators do the emulation, so a game doesn't run faster. Omoio adds a portal
menu over the game for Skylanders, and on PS3 for Disney Infinity and LEGO
Dimensions too, playing with a friend online, one controller layout for PS3, Wii U,
Wii and 3DS games, copies of your saves after you play, and one library. It keeps its
emulators in folders of its own, so yours stay as they are, and it can bring your
games, saves and figures over from them.

</details>

<details>
<summary>Does Omoio come with games, or say where to find them?</summary>
<br>

No. Omoio plays dumps of games you own. It won't download games, link to them
or help you find them.

</details>

<details>
<summary>Which systems does it run?</summary>
<br>

PS3 through RPCS3, Wii U through Cemu, Wii and GameCube through Dolphin, and
3DS through Azahar.
Emulators in Settings lists what comes next: PS2, PSP, PS1, Game Boy Advance,
PS Vita and DS, and Xbox 360 is on the plan too. Each one is added once
its download and its licence have been checked. PS4 isn't among them: its emulator
runs only games that are already decrypted, and a PS4 game you bought is locked to
Sony's keys.

![Emulators in Settings, with RPCS3, Dolphin and Cemu installed](design/screenshots/emulators.png)

</details>

<details>
<summary>Does Omoio run the PC version of Skylanders?</summary>
<br>

No. Omoio plays the console versions of Skylanders, for PS3, Wii U and Wii, not the
PC version.

</details>

<details>
<summary>Do I need to install RPCS3, Cemu, Dolphin or Azahar first?</summary>
<br>

No. Omoio downloads them when it first starts, or from Emulators in Settings:
RPCS3's, Dolphin's and Azahar's official builds, and for Cemu, Omoio's own build of Cemu
2.6, which is Cemu 2.6 with a portal server, Imaginators' last level pieces
and Mystery Chests, and Trap Team's portal speaker added
([source](https://github.com/Bertrram/Cemu/tree/omoio-portal-ipc)). It keeps
RPCS3 up to date, and updates Cemu, Dolphin and Azahar to the newest version Omoio has
been tested with, so a new release waits until Omoio has been checked against
it, and your controllers keep working. Omoio checks
Dolphin's and Azahar's downloads before it installs them, and keeps all four
emulators in folders of its own, apart from any you already have. It runs them as
separate programs, and you never have to open any of them.

A crash that closed Cemu as a Wii U game started should be gone in 0.5.1. If a game
still crashes as it starts, you can switch to the official Cemu under Emulators in
Settings. Your saves stay. The portal menu is slower there, and
playing Wii U games with a friend needs Omoio's build.

</details>

<details>
<summary>I already play in RPCS3, Dolphin, Cemu or Azahar. Can I bring my things over?</summary>
<br>

Yes. When Omoio starts for the first time it asks, and later you find **Bring
over** in Settings, under Emulators. Omoio looks for the emulator you had, or you
choose its folder, and shows a list of what it can bring. Your games are added
from where they are, so don't delete them. Your saves, a PS3 game's trophies and
your figures are copied, and your play time and the community packs you had on
come too. Citra and Lime3DS work as well.

Your old emulator is only read, so nothing in it changes. When a game has a save
in both places, Omoio's stays in use unless you choose the other, and the one you
don't use is kept under Saved games. Settings, controllers and save states stay
behind, and so do PS3 games installed inside RPCS3.

</details>

<details>
<summary>Where does the PS3 firmware come from?</summary>
<br>

From Sony. Omoio looks for `PS3UPDAT.PUP` in your Downloads folder and installs it.
If it isn't there, Omoio opens Sony's official firmware page, you download the file,
and Omoio installs it when it is finished. If you saved it somewhere else, choose the
file yourself. Omoio never downloads the firmware.

</details>

<details>
<summary>What do PS3 games need?</summary>
<br>

A disc game's folder with PS3_GAME inside, or an installed game's folder. A
.zip or .7z of one works too, and so does a disc image (.iso), which Omoio
plays where it is. An encrypted image needs the .dkey file that came with the
dump, named like the image and in the same folder. RPCS3 reads the key, and
Omoio never supplies one.

</details>

<details>
<summary>Why won't my Wii U disc image import?</summary>
<br>

Wii U disc images (.wud and .wux) are encrypted, and Cemu needs your disc's key
to read one. Add your own keys file under Emulators in Settings. Omoio hands the keys
to Cemu and never supplies any. Unpacked game folders and .wua files (Cemu's own
archive) need no keys. Downloads in NUS form aren't supported.

</details>

<details>
<summary>Which Wii and GameCube files import?</summary>
<br>

Disc images in the forms Dolphin reads: .iso, .gcm, .wbfs, .rvz, .wia, .gcz,
.ciso and .tgc. Omoio plays them where they are, as it does a Wii U .wua, and a
disc's files unpacked into a folder work too. Scanning a folder finds them. A
Wii channel (.wad) won't import: a channel is installed into the console's own
storage rather than played from a disc, and Omoio doesn't do that.

</details>

<details>
<summary>Which 3DS files import?</summary>
<br>

Decrypted dumps named .3ds, .cci or .cxi, which Omoio plays where they are, and
.cia files, which it unpacks into your games folder first. Homebrew in .3dsx
form works too. When 0.5.0 came out, only a small test program had been run in it,
not a real game, so tell us how yours run. An encrypted dump won't import: Omoio doesn't decrypt 3DS games.
Neither will a game's update, its add-on content or a compressed file (.zcci and
the like).

The upper screen is large and the lower one sits beside it. Click the lower
screen to touch it, press F9 to swap the two, and F10 to lay them out another
way.

</details>

<details>
<summary>Which controllers work?</summary>
<br>

Xbox controllers, and other pads that speak XInput, work on every system. So do
PS5 and PS4 controllers (DualSense, DualSense Edge and DualShock 4), without
DS4Windows, over a cable or Bluetooth, and the Switch Pro Controller. An 8BitDo
pad works set to its XInput mode, and in RPCS3 and Cemu set to its Switch mode
too. Other pads work in RPCS3 and Azahar through SDL, but not in Cemu or
Dolphin yet. Switch 2 controllers don't work yet, and Omoio says so when one is
plugged in. A Switch Pro Controller works in Omoio's menus with Steam running
too. Plug a pad in before you press Play, since Omoio tells Cemu and Dolphin
about the pads it finds then. A 3DS game takes one plugged in later too. A
PlayStation or Switch pad on its own is player 1 without being picked. You set
one layout under Controllers in Settings and Omoio uses it everywhere, for up to
four players. Every button is labelled with what it does on PS3, Wii U, Wii,
GameCube and 3DS, and you change one by picking its label and pressing the new
button. Big Picture has the same screen, used with the pad.

A Wii game plays as a Wii Remote with a Nunchuk. The left stick is the
Nunchuk's stick, and the right stick moves the pointer. A and B are the bottom and right
buttons, with B on the right trigger too. The Nunchuk's Z is the left button and
the left trigger, C is the top button, and the right shoulder shakes the remote.
A GameCube game uses Dolphin's own layout for a gamepad.

A 3DS game has one player. Its buttons go by where they sit, so A is the right
one, the left stick is the Circle Pad and the right one the C Stick. Any pad
that is plugged in plays. With the keyboard, the mouse clicks the lower screen.

Any player can be set to Keyboard and mouse instead. W A S D move, Space jumps,
the left and right mouse buttons (or J and K) attack, E confirms, Q and R are
the shoulders, F and G the triggers, and the mouse turns the camera or aims: the
right stick on PS3, the pointer on Wii, and on Wii U a stick or the GamePad's
tilt, chosen in the game's settings. Click a button under Controllers
and press any key to change it. While you play, the cursor is hidden and
stays in the game, and a pad plugged in goes to the next player.

![Controllers in Settings, with an Xbox pad and what each button does on PS3, Wii U, Wii, GameCube and 3DS](design/screenshots/controller.png)

</details>

<details>
<summary>How do two people play?</summary>
<br>

On one PC, with up to four players. Plug both pads in before you press Play, or
set one player to Keyboard and mouse under Controllers in Settings. In a Skylanders
game, open the portal menu and put a second figure on the portal for player 2. In
Trap Team on Wii U, player 2 joins first: when the game shows Join Game, press B
on an Xbox controller, or Circle on a PlayStation one, and then put the second
figure on. Leave Who has the GamePad, in the game's settings, on its default there.

</details>

<details>
<summary>Can I play online with a friend?</summary>
<br>

Yes, in beta, in PS3, Wii U and Wii games. The game runs on one PC, and the
friend plays along from the other. See
[Play with a friend](#play-with-a-friend-beta). It isn't there for GameCube and
3DS games, and it doesn't use the games' own online play.

</details>

<details>
<summary>Is it safe to play with a friend?</summary>
<br>

Only let in someone you know. A code works for one friend, and nobody gets in
before you say yes. Your PCs connect straight to each other, so you see each
other's internet address. Your friend sees the game's window and hears the
emulator, not the rest of your screen. The picture, sound and controller presses
are encrypted on the way.

A short code goes through a small server of ours, which helps the two PCs find
each other. It can't read what they say, and it forgets the code within about 10
minutes. A long code, sent in a private chat, doesn't use it. The
[privacy page](https://omoio.app/privacy#friend) has the rest.

</details>

<details>
<summary>Can I use my own Portal of Power?</summary>
<br>

Omoio can get one for PlayStation, Wii or Wii U ready. Players have written that
theirs works in Omoio, but we haven't tested it with one ourselves. An Xbox portal won't work. Plug it in and Omoio asks
whether to get it ready. Press **Get it ready** and say yes to Windows, then
**Play them on it** to use it in all your Skylanders games. **Portal** in a
game's settings changes just that one. The portal menu doesn't work while your
own is plugged in.
Trap Team only takes its own, the Traptanium Portal, and SWAP Force doesn't take
the ones from Spyro's Adventure and Giants.

This changes which driver Windows uses for the portal on this PC, to one that
comes with Windows. The portal itself isn't changed, so it goes on working on
your console. Other programs on the PC may not find it until you press **Put
Windows' driver back** on the Controllers page, so do that before you remove
Omoio. Without Omoio, open Windows' Device Manager, find the portal under
**Universal Serial Bus devices**, choose **Uninstall device**, then unplug the
portal and plug it in again.

</details>

<details>
<summary>Where are my saves?</summary>
<br>

In Omoio's own copy of the emulator: PS3 saves in RPCS3, Wii U saves in Cemu,
Wii and GameCube saves in Dolphin, and 3DS saves in Azahar. Omoio copies
them after you play and keeps the newest ten of those. Saved games on the game's
page makes a copy at any time and puts an older one back, and reinstalling the
emulator leaves the copies alone. **Start over** there copies the saves and then
clears them, so the game begins as new. For PS3 games, Omoio also backs up the
saves before every game update.

</details>

<details>
<summary>Can I start a game from the command line or another launcher?</summary>
<br>

Yes, any game in your library. Run Omoio with `--play` and the game's path or its
title ID:

```
"%LOCALAPPDATA%\Omoio\omoio.exe" --play "D:\Games\My game"
"%LOCALAPPDATA%\Omoio\omoio.exe" --play BLES01234
```

If Omoio is open already, the game starts in it. **Make a desktop shortcut** on a
game's page does the same with one press.

</details>

<details>
<summary>Does Omoio change the emulators' settings?</summary>
<br>

Only where it has a reason it can point to. It writes your controller layout. For
PS3 games it also sets a resolution that fits your screen, and switches on a
short list of fixes for named games, each with its reason shown. For Wii and
GameCube games it sets Dolphin's internal resolution once, to the one Dolphin
itself suggests for your screen, kept within what your graphics card's memory
allows, and only if you haven't chosen one. It switches off Dolphin's
first-start questions, its update check and its keyboard shortcuts, so nothing
comes up over the game, and makes sure the game hears the pad only while its
window is in front, so presses in Big Picture and the portal menu don't reach
it. For 3DS games it does the same with Azahar's questions, update check and
most of its shortcuts, lays the two screens out for a wide display and sizes the
picture, unless you've chosen those yourself, and pauses the game while Big
Picture is over it. Everything else stays at the emulator's defaults, and for PS3
and Wii U games you can change any setting for each game. A Wii or GameCube game
has its own resolution, VSync, shader compilation, anti-aliasing, anisotropic
filtering, manual texture sampling, textures of your own, graphics backend and CPU
speed. When you pick more frames a second for a Wii U game than your screen shows,
Omoio turns Cemu's VSync off for that game if it would hold the game back, unless
you have chosen VSync there yourself.

</details>

<details>
<summary>What are community packs?</summary>
<br>

Changes the emulators' communities make for a game: RPCS3's patches for PS3
games, Cemu's graphic packs for Wii U games, such as a sharper picture or
60 fps, and the patches and cheat codes that come with Dolphin for Wii and
GameCube games. Open a game and choose Community packs. For PS3 and Wii U
games, press Download packs. They come from RPCS3's and Cemu's own sources, and
Cemu's are checked against the checksum GitHub publishes. When one of Omoio's own
fixes for a PS3 game is a patch, Omoio fetches RPCS3's list by itself. Dolphin's
come with Dolphin, so there's nothing to download, apart from one small patch for
Skylanders SWAP Force on the Wii, which Omoio gets from Dolphin's source the first
time you play it. A pack stays off until you turn it on,
unless it's a fix or Dolphin has it on for that game, and then it says why it's
on.

Wii and GameCube games also get the graphics mods Dolphin comes with, under
Graphics mods in the same list. A game only gets the ones that change something
in it, and each is switched on for that game alone. Omoio turns on Dolphin's
graphics mods for the game while one of them is on. In Skylanders: Spyro's
Adventure and Giants that's Bloom Removal, Bloom Blurred and Native Resolution
Bloom.

</details>

<details>
<summary>Can I add my own mods?</summary>
<br>

Yes, to a Wii U game, as a Cemu graphic pack: a folder with a file called rules.txt
in it, or a .zip or .7z of one. Drop it onto Omoio, or open the game's Community
packs and choose **Add a pack of your own**. It stays off until you turn it on, you
can remove it again, and it stays when you check for new packs. Omoio looks for
programs in it and checks that it is for the game, but can't tell what it does, so
only add one you trust. A mod can still make a game crash.

A Wii or GameCube game can be drawn with textures of your own. Turn on **Your own
textures** in the game's settings, and put the files in the folder that **Open
folder** shows. Omoio comes with none.

</details>

<details>
<summary>Can a Wii U game run at 60 frames a second or more?</summary>
<br>

Yes, when a community pack for the game has it, and all six Skylanders games have
one. Download the packs once under Community packs. Then **Frames a second** in the
game's settings lets you pick 60, 120, 144, 165 or 244. The packs for Spyro's
Adventure and Giants start at 120. Your screen decides how much of it you see.

On our PC, SWAP Force, Trap Team and Imaginators held 60 in 4K. Above that, SWAP
Force and Imaginators ran at 60 to 115 while playing, at the right speed, so higher
rates need a very fast PC.

It can change how the game plays. In Imaginators three parts can't be finished
above the original rate: the wrecking ball in Sky Fortress, target shooting in
Golden Arcade and the water cannon near the end of Enchanted Elven Forest. Pick
Original for those and start the game again. SWAP Force can have faults, most of
all above 120. The game's settings say what is known for each.

</details>

<details>
<summary>Can the Wii's Skylanders games run at 60 frames a second or more?</summary>
<br>

Yes. Spyro's Adventure held 60 on our PC, at the right speed. At 120 the game ran slow
there, and the other four haven't been tried yet. **Frames a second** in the game's
settings offers 60 and 120 for Spyro's Adventure, Giants and Trap Team, and 60, 120,
144 and 240 for SWAP Force and SuperChargers Racing. The first three would run too
fast above 120. For SWAP Force the choice is there only for the two revisions of the
disc that have a code. A European disc that runs at 50 gives 50, 100, 120 and 200
instead.

Omoio writes a code by SuperSamus from Dolphin's wiki into the game's own settings
in Dolphin, with the console's processor at 150% unless you have set it yourself.
Trap Team needs no code. Above 60 it also uses Dolphin's VBI Frequency Override,
which Dolphin's makers warn can break a game, and which makes the emulated processor
that many times faster again, so it takes a very fast PC. Original takes out
everything Omoio wrote and leaves what is yours. Don't load a saved state from
before you changed it: use the game's own saves.

</details>

<details>
<summary>Where do the covers come from?</summary>
<br>

Without a RAWG key, Omoio shows the game's own picture from your dump: ICON0
for PS3 games, the boot picture for Wii U games, the banner for GameCube games
and the icon for 3DS games. A Wii U disc image's files are encrypted, so it gets
the game's icon from its save once you've played it. A Wii game's banner is in the encrypted part of
the disc, so Omoio shows the one its save carries, once you've played and saved.
Until then, or when a game has no picture, Omoio draws a tile. Turn covers on
in Settings and add a free RAWG key, and Omoio shows RAWG's pictures instead.

</details>

<details>
<summary>Does it run on Mac or Linux?</summary>
<br>

Linux has a [community port](#linux), which is not an official Omoio release. It
is untested on the Steam Deck. A Mac version comes after it, with no date.

</details>

<details>
<summary>Something broke. What should I send?</summary>
<br>

Open an issue that says which game it was and what happened. Logs in
Settings keeps a log of every play session. Find the one from when it went wrong
and press Save a report, which makes one file to send. Look it over for personal
details first.

</details>

## The plan

What Omoio is aiming for, in rough order. It can change, and nothing here has a
date.

**Being worked on**

- Playing with a friend, which is in beta
- Giants on PS3, where some players get stuck. The European disc has patches against
  one cause, and the American disc has none yet

**Next**

- Testing the portal menu in the Skylanders versions nobody has tried it in
- The Disney Infinity and LEGO Dimensions menus on Wii U
- A signed installer
- A Mac version
- Xbox 360 games
- More emulators: PS2, PSP, PS1, Game Boy Advance, PS Vita and DS

**Not planned**

- PS4 games, which are locked to Sony's keys
- Downloading games, or helping anyone find them

## Build

Needs Rust, Node 20 or newer, CMake, and the Tauri prerequisites for Windows.
The Visual Studio Build Tools have CMake with them. If it isn't on your PATH, set
`CMAKE` to where its `cmake.exe` is.

```
npm install
npm run tauri icon Images/Icon/omoio-icon-1024.png    # the app icons, once
npm run tauri dev      # run locally
npm run tauri build -- --no-bundle    # build omoio.exe
```

The installer also needs the key its updates are signed with, in
`TAURI_SIGNING_PRIVATE_KEY`, so it's built for releases only.

### Linux

Docker or Podman builds the AppImage, .deb and .rpm in Ubuntu 22.04 (pass
`DOCKER=podman` to use Podman). Omoio's own Cemu
([packaging/cemu](packaging/cemu)) goes in the packages, so build it first and
copy it in:

```
packaging/cemu/build.sh /somewhere/with/6GB
cp /somewhere/with/6GB/out/cemu-2.6-4-linux-x64.tar.zst* src-tauri/resources/emulators/
packaging/linux/build.sh            # packages in out/
```

To run from source instead, install the Tauri prerequisites for Linux
(`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libudev-dev`, `libpulse-dev`, CMake,
NASM), then `npm install` and `npm run tauri dev`.

## Support

Omoio is free and stays free. If it saved you some setup and you want to help,
you can buy me a coffee on [Ko-fi](https://ko-fi.com/omoio). It goes into
getting the installer code signed and adding the next emulators.

## The small print

Omoio doesn't come with games and won't help you find any, so bring your own
dumps of games you own. It doesn't crack anything: Wii U disc images need your
own keys file, and Cemu does the decrypting, as Dolphin does for Wii discs and RPCS3 for
an encrypted PS3 disc image with the .dkey that came with it. PS3 firmware comes from Sony's page,
downloaded by you. Covers come only from RAWG or your own games and saves, and the
Skylanders, Disney Infinity and LEGO Dimensions pictures only from your own copy of the game. Omoio has
no connection with Activision, who publish Skylanders, Disney, or the LEGO Group and Warner Bros.,
who make Disney Infinity and LEGO Dimensions. RPCS3, Cemu, Dolphin and Azahar are separate projects, and all
credit for the emulation goes to them. RPCS3, Dolphin and Azahar run as their
official builds. Cemu runs as Omoio's build of Cemu 2.6, which mainly adds a portal server,
Imaginators' last level pieces and Mystery Chests, and Trap Team's portal speaker;
it is under Cemu's licence, the MPL 2.0, with its source on
[GitHub](https://github.com/Bertrram/Cemu/tree/omoio-portal-ipc). Emulators
in Settings shows each emulator's own icon, unchanged, under its project's
licence; [the notice beside them](src/icons/emulators/NOTICE.md) lists which.

## Licence

[MIT](LICENSE). RPCS3, Cemu, Dolphin, Azahar, the ViGEmBus driver, the community packs and the emulators'
icons keep their own licences. So do the codes for more frames a second on the Wii, by
SuperSamus on Dolphin's wiki, under CC BY-SA 3.0:
[the notice](src-tauri/licences/dolphin-wiki-codes.txt) lists the pages.
