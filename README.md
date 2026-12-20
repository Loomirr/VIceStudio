<p align="center">
  <img src="assets/art/motel-neon.png" width="580" alt="VIce Studio">
</p>

<h1 align="center">A GTA 6 Story Save Editor for Xbox, PlayStation 5, and PC</h1>

Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage)

VIce Studio is an unofficial modified version of Save Garage by Loomirr. NotHGM doesn’t maintain, review or support VIce Studio.

**Moving away from Save Garage — 94.2%** · VIce now handles **49 of 52** tracked inputs independently. Two vehicle tables and one wardrobe permissions table remain. This count covers editor data. The final code and artwork review is separate.

**Weaponsmith** · Pick a weapon and a build, then change fitted parts and materials or edit the kit finish. For an unfamiliar kit, select the saved kit by ID and row. Creating a weapon normally requires discovery. The experimental option asks you to confirm an early addition and leaves discovery flags alone.

**Wardrobe** · The outfit board shows your selected pieces over a blurred character portrait. Hover for names. Where a matching picture is missing, VIce shows a label or marks a shape preview.

**Garage update** · The shared livery catalog includes 1,652 designs. Review the design and target vehicle before applying. The 929 extra designs may fit differently across models. Use Undo to revert the draft. Pick the exact space when adding a car, or confirm the car and its current spot when replacing one. VIce checks 22 locations for owned garages and supported bays. Occupied and reserved spaces stay unavailable for new cars. The expanded locations have been tested offline. Keep a backup for in-game testing.

<p align="center">
  <a href="https://github.com/Loomirr/VIceStudio/releases/latest">Windows download</a> ·
  <a href="#getting-started">Setup</a> ·
  <a href="https://github.com/Loomirr/VIceStudio/issues">Report a bug</a>
</p>

I made VIce Studio so I could mess around with my story saves without starting over. Pick a slot, make your changes and export a copy. I rewrote the editor in Rust. It runs locally on Windows.

My favorite thing so far is getting Dook’s cross-patch jeans and Kodak’s 1800 chain working together on a saved outfit for regular Jason. I tested that combo on PS5. You can keep the fit without swapping characters.

**On GitHub now · `0.17.0-dev`** · The [Windows download](https://github.com/Loomirr/VIceStudio/releases/latest) is still the last published build. Some features below are only on `main`.

### Road to 1.0.0

| Milestone | What it means |
| --- | --- |
| `0.17.0-dev` · In progress | Costume browser, NPC decorations and shareable outfits. The version stays put between milestones. |
| `1.0.0-rc.1` · Planned | All 52 replacements checked, credits and assets reviewed, and a clean Windows package ready for testing. |
| `1.0.0` · Planned | Editing, exporting, restoring backups and the supported console workflows pass final testing. |

See [what changed](CHANGELOG.md) or [the commit history](https://github.com/Loomirr/VIceStudio/commits/main/) for individual fixes.

## What you can edit

- **Garage** — Replace a parked car, change its plate, browse model-specific parts and wheels, and customize paint, finishes, liveries and tint. Copy a fitted look between cars or share a look code.
- **Wardrobe** — Build outfits, mix NPC pieces with player clothes, and add jewelry to a specific saved outfit. NPC pieces can clip through the clothes underneath. Saving a piece on an outfit doesn't unlock it in shops.
- **Costumes** — Open **Wardrobe → Browse presets**. Choose a title and a combination, preview the pieces and stage the outfit. Jason has a quick pick for the five-piece Mascot. Story looks have their own tab.
- **NPC decorations** — Switch individual prints on or off where the garment data supports it. Try the black crosses on Dook’s jeans. The game shares a garment’s appearance across looks, so VIce blocks changes that would alter another outfit.
- **Share outfits** — Choose **Copy outfit code**. Your friend can pick the same character and an unworn slot, then choose **Import recipe → Preview**. Check the clothing and any inventory additions before applying. JSON files work too. Both installations need matching NPC visuals. Character swaps, story progress and account details stay out of the recipe.
- **Characters** — Try NPC looks, hairstyles, tattoos and cosmetics. If a swap only partly loads, load the same slot again. That worked for me with Mandy and Kodak.
- **Inventory and stats** — Edit loadouts, finishes, cash, savings, fitness, relationship and criminal profile.
- **Phone contacts** — Open Completion > Phone > Phone contacts. Search 368 game IDs, pick the phones and add or restore a number. Use Both for Jason and Lucia. Reverse order puts Lucia first. Some contacts may never answer or may disappear as the story progresses.
- **Progress** — Browse story flags and collectibles, then export a checklist of what you still need.
- **Save tools** — Choose a slot by mission and time, undo edits, back up a set and export a separate copy.

Some options are experimental. Hover over a platform checkmark for the exact in-game result. Reference photos don't update to show every edit.

## Getting started

Download the Windows ZIP, extract it and open **VIce Studio.exe**. Try a practice save if you just want to look around. Already have a readable story save? Drag the file or ZIP into VIce and pick a slot.

**Make a spare manual save first.** Loading a test save can change what the game writes to your autosave. Keep a fresh backup of the entire set, especially if you’re sending it back to a console.

### PlayStation 5

**[GarlicTransfer](https://github.com/earthonion/GarlicTransfer/releases) is required for PS5 transfers.**

1. In VIce, choose a saves folder in **Settings**. Keep it separate from the GarlicTransfer library.
2. Download your GTA VI saves in GarlicTransfer and back up the complete download. Go to **Library → Browse Saves → GTA VI → More → Decrypt and export**.
3. Drop the decrypted ZIP into VIce. Check the mission, date and time before choosing your slot.
4. Make your changes and choose **Export for PS5**. This saves a ZIP containing the selected slot. Nothing uploads when you click it.
5. Open **PS5 transfer** to encrypt the edit and prepare a return ZIP. Review the full set in GarlicTransfer before confirming on your PS5. A transfer can replace the whole GTA VI set. If you’ve played since downloading it, start from a fresh download.

You can encrypt in GarlicTransfer or use **Connect GarlicSaves** in VIce on Windows. The optional beta requires [save job access](https://garlicsaves.com/api/docs). Approving a remote job shares the selected save and its PS5 metadata, including your account ID, with the service and a worker. Remembered approval uses Windows Credential Manager. Use **Forget approval** and revoke the installation on GarlicSaves to disconnect.

For a lost autosave, open **PS5 transfer → Downloads & manual tools → Autosave recovery**. Choose an earlier VIce restore point for the same account and a fresh download. Review the new ZIP before transferring it. Recovery keeps the current manual slots and can only recover progress you backed up.

### Xbox Series X|S · Experimental

On Windows, VIce downloads your GTA VI cloud saves and sends edited slots back through the **Xbox app** on your PC. You don't need a separate tool.

1. Sign in to the Xbox app on this PC with the account you play GTA VI on. On the Xbox, save, fully quit GTA VI and let it sync.
2. Open **PC & Xbox saves → Download from Xbox cloud**. VIce keeps an untouched copy and an editable copy in `Local/xbox-cloud/downloads/<date>` next to the program.
3. Choose **Edit in VIce** on a slot and follow the prompt for the [ASAV reference](https://github.com/alfizari/GTA-6-Save-decrypt/blob/ea3b8f4b83cd50c49c253016258994c5e912d7a9/gta6_save_tool.py). VIce reads the reference as text. Make your changes and choose **Prepare for Xbox**.
4. Review the slots, stage them, then choose **Send to Xbox**. VIce takes the cloud's lock, backs up the cloud again (`Local/xbox-cloud/transfers`), refuses if a save changed since your download, replaces only the staged slots and reads them back to check them. Then it downloads the cloud again and checks that the untouched slots are still the same.
5. Sending closes GTA VI if it is running on the Xbox, and anything unsaved is lost. If another device holds the saves, VIce waits up to three minutes.

How it works: a PowerShell script runs inside the Xbox app's package as you, never as administrator. It signs each request with the Xbox app's own sign-in and sends it. No password, token or cookie reaches VIce or is written to disk. It only reads and writes GTA VI's cloud storage (title `7952987A`) for the signed-in account. Microsoft doesn't offer this to other apps, so it may stop working at any time, and Microsoft doesn't support replacing cloud saves this way. Keep a backup. The approach is LotteWS's from Save Garage (see [Credits](CREDITS.md)).

Downloads from [Save Garage](https://savegarage.dev/guide#xbox-series-x-and-s) still work: use **Open Xbox download** or **Watch downloads**, then send from Save Garage as before.

### PC ports

For a compatible VIctory-style ZIP, open **PC & Xbox saves → Local story conversion**. Select the slot and supply the [ASAV parameters](https://github.com/Noamb15/gta6-ps5-to-victory/blob/main/src/params.rs) when prompted. Export a JSAV, edit a copy, then rebuild the ZIP using the same slot. Back up the original profile before importing.

## Building from source

Use Windows x64, stable Rust, Visual Studio C++ Build Tools and the Windows SDK. No game installation is needed to build the editor.

```powershell
cargo test --locked --release
cargo build --locked --release
```

Open `target/release/vice-studio.exe`. The [practice files](fixtures/README.md) are synthetic. Keep real saves, account details, logs and private paths out of bug reports. Privacy mode hides paths in VIce, but file pickers and other apps can still show them.

## Artwork and license

The neon logo and intro capture are by Loomirr. Some artwork is temporary and comes from VIce Capture. GTA VI belongs to Rockstar Games and Take-Two Interactive.

[Credits](CREDITS.md) · [Image credits](assets/IMAGE-CREDITS.md) · [GPL v3](LICENSE) · [Notice](NOTICE) · [Additional terms](notices/Save-Garage/NOTICE) · [Third-party licenses](THIRD-PARTY.txt)
