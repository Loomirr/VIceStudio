<p align="center">
  <img src="https://raw.githubusercontent.com/Loomirr/VIceStudio/main/assets/art/motel-neon.png" width="560" alt="VIce Studio">
</p>

<h1 align="center">Your GTA VI save, your rules.</h1>

<p align="center">
  A story save editor for Windows, made for PlayStation 5 saves.<br>
  Fresh paint, new fits, a different face. Every edit goes into a copy.
</p>

<p align="center">
  <a href="https://github.com/Loomirr/VIceStudio/releases/latest"><b>Download</b></a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#send-it-back-to-your-ps5">PS5</a> ·
  <a href="https://github.com/Loomirr/VIceStudio/issues">Report a bug</a>
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/Loomirr/VIceStudio/main/docs/overview.png" width="900" alt="The VIce Studio overview with Lucia and Jason side by side">
</p>

> **`0.17.0-dev` is still in the works.** The download is the last finished release, so it won't have everything below yet. [See what's new](CHANGELOG.md).

## What you can do

| | |
| --- | --- |
| 🚗 **Garage** | Paint, finishes, tint, wraps, wheels and parts. Repair a wreck or swap the whole car. |
| 👕 **Wardrobe** | Mix player and NPC clothes, save the outfit, then share it with a code. |
| 💇 **Characters** | Hair, tattoos, body shape and more than 1,500 NPC looks. |
| 🔫 **Weaponsmith** | Build a gun part by part, then pick its camo and finish. |
| 💵 **Pockets and stats** | Cash, supplies, skills and maximum bars. |
| 🌴 **World** | Time of day and the explored map. |
| ✅ **Completion** | See what's left to do. Missions you haven't reached stay hidden. |

A small PS5 tick marks looks, paint and camos that have been seen working in the game. Anything marked **Experimental** hasn't.

## Quick start

1. [Download the ZIP](https://github.com/Loomirr/VIceStudio/releases/latest), extract it and open VIce Studio. There is nothing to install.
2. Pick a **practice save** to look around. They're made up, so you can't break anything.
3. Drop in your own decrypted save and choose a slot.
4. Edit away. **Undo** has your back.
5. Press **Export copy**. The save you opened stays as it was.

> [!IMPORTANT]
> Back up your full save set first and test in a spare manual slot. Loading an edited save can change what the game writes to your autosave.

Windows may warn you about the app because it isn't signed. Only download it from this page.

## Updates

Open **Settings**, then **Updates** and press **Check for update**. VIce downloads the new version from this page, checks it and restarts. Your settings stay, and you can go back to the version you had.

Version 0.16.37 can't do this yet, so download the next release by hand.

## Send it back to your PS5

You need [GarlicTransfer](https://github.com/earthonion/GarlicTransfer/releases) on your PC and a [GarlicSaves](https://garlicsaves.com) account. No modded console.

1. **Set up.** Open **Transfer**, connect GarlicSaves, find GarlicTransfer and pair your PS5. VIce can check for GarlicTransfer updates here too.
2. **Get your saves.** Download them in GarlicTransfer, then choose **Decrypt and open** in VIce.
3. **Send them back.** Tick the slots you edited, press **Send to PS5** and follow the steps on screen.

GarlicSaves handles the encryption online, so the slots you send go to its service along with your PS5 account ID. If the send from VIce doesn't work, you can finish in the GarlicTransfer window.

## Your files stay yours

- VIce goes online only when you use a transfer or press an update button.
- Privacy mode hides file names and folders, and it's on every time you start.
- If VIce crashes, it writes a small `vice-crash.txt` on your PC. Nothing is sent anywhere.

## Build it yourself

You need 64-bit Windows, stable Rust and the Visual Studio C++ Build Tools.

```powershell
cargo build --locked --release
```

The app lands in `target\release\vice-studio.exe`. Some menu backgrounds and clothing pictures aren't in the repository, so your build shows simpler art in those spots.

## Credits

Made by **Loomirr**. Thanks to [Save Garage](https://github.com/NotHGM/save-garage) by NotHGM for inspiring this project, and to everyone in the [credits](CREDITS.md).

Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage)

VIce Studio is an unofficial modified version by Loomirr. NotHGM doesn’t maintain, review or support it.

[License (GPL v3)](LICENSE) · [Notice](NOTICE) · [Save Garage terms](notices/Save-Garage/NOTICE) · [Credit history](CREDIT-HISTORY.md) · [Image credits](assets/IMAGE-CREDITS.md) · [Third-party licenses](THIRD-PARTY.txt)

VIce Studio is a fan project. It isn't made or approved by Rockstar Games, Take-Two or Sony. GTA VI and its imagery belong to Rockstar Games and Take-Two Interactive.
