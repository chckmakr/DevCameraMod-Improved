# DevCameraMod [Improved]

A casting mod for Gorilla Tag on PC, by Ollie. Based on [DevCameraMod](https://github.com/developer9998/DevCameraMod) by dev9998.

![The menu's themes](theme-preview.png)

## Features

- Five camera modes: Regular, First Person, Enhanced, Spectator and Player Focus
- Autopilot that picks which player to watch
- Name tags with platform and Hz
- Auto referee: sorts teams, runs the timer and keeps score
- Time of day, FPS uncap and player smoothing
- Nine themes with animated scenery

## Install

1. Install [BepInEx 5](https://github.com/BepInEx/BepInEx/releases) for Gorilla Tag.
2. Download `DevImproved.dll` from [Releases](../../releases/latest) and put it in `Gorilla Tag\BepInEx\plugins`.
3. Start the game and press F1 to open the menu.

## Build it yourself

You need the .NET SDK, Rust and BepInEx installed in the game.

```powershell
dotnet build -c Release
```

If your game isn't in the default Steam folder, add `-p:GameDir="your folder"`.

## Credits

- [dev9998](https://github.com/developer9998/DevCameraMod): the original DevCameraMod, used under the MIT license in [LICENSE](LICENSE)
- sollie: Mic Toggle, which the mic mute is based on

Fan-made. Not affiliated with or endorsed by Another Axiom.