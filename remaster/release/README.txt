Deja Vu: Reimagined {version} (Windows)
====================================

The NES detective game Deja Vu (1990), presented anew: widescreen rooms repainted with AI art, a 1940s
detective's desk for an interface, the game's words in a typewriter face, and mouse play. Underneath
it is the original game, unchanged, rebuilt in C by geno55 (github.com/geno55/deja-vu).

Want to play it exactly as it was on the NES? Use geno55's faithful port:
https://github.com/geno55/deja-vu

YOU NEED YOUR OWN COPY OF THE GAME
----------------------------------
A dump of Deja Vu (USA) for the NES (.nes). Nothing from the game is included here.

TO PLAY
-------
1. Unzip this folder anywhere (keep the "art" folder next to the program).
2. Run DejaVu-Reimagined.exe.
3. The first time, it asks for your ROM: choose your Deja Vu (USA) .nes file. It checks it and keeps
   what it needs next to the program (dejavu_assets.dat), so you only do this once.
   (Or drop the ROM onto the program, or put it beside it named "Deja Vu (USA).nes".)

Or install it from RecompLauncher (recomplauncher.com): it sets up the ROM for you, and backs up your
saves.

Windows may warn that the program isn't recognized, because it isn't signed. Choose "More info",
then "Run anyway".

CONTROLS
--------
Mouse: click a command plaque, then click something in the room or in the notebook. Right click is B.
Esc lets the mouse go; click the window to take it back.
Keyboard / controller: arrows or WASD move, X is A, Z is B, Enter is Start.

F3          switch between the new desk layout and the original screen
F2          next look (sharp, CRT, LCD; RetroArch .slangp presets in a "shaders" folder here)
F1          settings menu
F11         full screen          M  mute          P  pause          F12  screenshot
F5 / F9     keep this moment / go back to it (not a save)

Settings are in dejavu.ini (each one explained there). Saves are in the "saves" folder.

ABOUT THE ART
-------------
All of the art was created by AI: the room paintings, the door and object layers, and the interface
pieces, made from the game's own pictures and fitted back so every clickable spot is where it always
was. Rooms without art fall back to the original NES picture.

CREDITS
-------
geno55 and contributors: the decompilation and C port this is built on (MIT).
Deja Vu was created by ICOM Simulations (1985) and brought to the NES by Kemco (1990). This is a fan
project, not affiliated with or endorsed by the game's owners.
Courier Prime font: the Courier Prime Project Authors, SIL Open Font License (licenses folder).
Built with wgpu, winit, cpal, gilrs, fontdue, png and librashader (see licenses folder).

Discord: chrono.trigger   Community: R.A.I.D. - Retro AI Development, https://discord.gg/Ad9BwSzctP
Source: https://github.com/rages4calm/deja-vu-reimagined
