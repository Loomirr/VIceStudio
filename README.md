<img width="1600" height="320" alt="Logo1" src="https://github.com/user-attachments/assets/04d951cc-35fe-4d5f-9bf5-831b9aa06610" />

[Download for Windows](https://github.com/Loomirr/VIceStudio/releases/latest) · [GarlicTransfer](https://github.com/earthonion/GarlicTransfer/releases) · [Report a bug](https://github.com/Loomirr/VIceStudio/issues)

I made VIce Studio so I could mess around with my GTA VI story saves without starting over. Pick one save, make your edits and export a copy. You can work on your garage, put together outfits, try NPC looks, change money and stats, and more.

**GarlicTransfer is required for PS5.** It handles downloads, decryption, encryption and sending your save back. VIce handles the edits on your PC. If you use remote workers, they receive the save you send.

## Quick setup

1. Download the Windows ZIP from **Releases**, extract it and open **VIce Studio.exe**. If you just wanna look around, try a sample first.
2. In **Settings**, choose a saves folder separate from your GarlicTransfer library. In **PS5 transfer**, use **Locate client** to pick GarlicTransfer if needed. VIce recognizes the Windows builds of 0.4.26 and 0.4.23 it was tested against. You can also open GarlicTransfer yourself.
3. Download your GTA VI saves in GarlicTransfer. **Back up the full download before editing.** In GarlicTransfer, go to **Library → Browse Saves → GTA VI → More → Decrypt and export**.
4. Drop the decrypted ZIP into VIce and pick your slot by mission and time. Make your changes, then hit **Export slot for PS5**.
5. Follow **PS5 transfer** to encrypt that slot in GarlicTransfer and prepare the upload. Check the slot and the rest of the set before confirming on your console. A PS5 transfer can replace the whole GTA VI save set.

This is the first public build. Try a spare manual save first, especially for NPC swaps. If a look only half loads, try loading the same slot again. That worked for me with Mandy and Kodak.

**Privacy mode** starts on every time. It hides paths and filenames in VIce. Windows file pickers, your clipboard and GarlicTransfer can still show them. Please keep personal info and save files out of bug reports.

The VIce branding is placeholder art from **VIce Capture** for now. [Image credits](assets/IMAGE-CREDITS.md) · [Project credits](CREDITS.md)

### Building from source

On Windows x64 with Rust stable, Visual Studio C++ Build Tools and the Windows SDK, run `cargo test --locked --release` and `cargo build --locked --release`. The app is in `target/release/vice-studio.exe`. The included samples are synthetic.

### Credits

Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage)

VIce Studio is an unofficial modified version by Loomirr with a Rust editor and its own UI. NotHGM doesn't maintain or support this version. [Support the original project](https://savegarage.dev/support).

[GPL v3](LICENSE) · [Additional terms](NOTICE) · [Dependency licenses](THIRD-PARTY.txt). GTA VI belongs to Rockstar Games and Take-Two Interactive. This is an independent fan project.
