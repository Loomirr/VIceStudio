# VIce Studio credits

VIce Studio is made and maintained by Loomirr.

## What ships in this build

The editors read and write local story saves with VIce's own Rust code. Field identities come from game data, game-written saves and the research credited below. The garage uses native configurations and user-built recipes. Clothing imports review each inventory addition. Ammunition uses native shop pack quantities. The pocket roster uses story item IDs and English names from LeonidaPedia's catalog_consumables.jsonl. VIce sets its own editing ranges and asks for review on increases.

## Data and research

- [LeonidaPedia](https://leonidapedia.wiki/downloads/game-data) game data for build 1.0.2.1: shop, wardrobe and menu metadata, the [vehicle modification catalog](https://leonidapedia.wiki/catalog/vehicle-mods/) (item, component and color names, roof pairs in category A01BCD22, headlight pairs in category C9FAD96F), vehicle Progress and handling records used for base ratings and upgrade effects, and the phone, menu and script data behind contact story points and the progress list.
- [GTA VI Explorer](https://six.mics.dev) by Mic Scripts: vehicle slot identifiers, labels and model associations for the surface index, roof slot 1966440B, lighting slots, design identifiers, sticker counts, mesh references and build names, and the [outfit data](https://six.mics.dev/clothes/outfits) behind `assets/npc-cast-clothing.json` and `assets/npc-streetwear.json`.
- [Kerosene](https://kerosene.gg/) by ACDevkit and contributors: fitted component catalogue, vehicle parts and kit names, vehicle labels and wardrobe award data. See the [MIT notice](notices/Kerosene/LICENSE.txt).
- [gta6-hash-database](https://github.com/NotHGM/gta6-hash-database) by NotHGM, revision f58d100: exact Joaat names for saved words, paint names and texture field names. See the [MIT notice](assets/garage-hash-index-LICENSE.txt).
- DurtyFree's historical vehicle color labels: candidates for the packed paint table, each matched to a readable vehicle record.
- [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) by jeanropke: save index and labels for robbery vaults, relics, underwater discoveries, stunts and meditation locations.
- [GTA6 Fashion](https://gta6fashion.com/), GameMapa and NiaMeowDB: color names and salon previews. Reference pages cited in the source include GTA Town, Heist Notes, GTA6 Data, GTA Vice Guides, PC Gamer and GamesRadar.
- [ttpf-viewer](https://github.com/paryzius/ttpf-viewer) by paryzius: shared texture format notes for the read-only texture indexer.
- CoreyLyu76 ([gta6-save-editor](https://github.com/CoreyLyu76/gta6-save-editor)): money-box and ledger research. someasshole: in-game physique and criminal-profile readings. [Neon Tide](https://github.com/NeonTideVI/neon-tide): breaking-point field mapping.

## Platforms and transfers

- [gta6-ps5-to-victory](https://github.com/Noamb15/gta6-ps5-to-victory) by Noamb15 (MIT): ASAV header, sidecar and PC ZIP container research.
- [GTA-6-Save-decrypt](https://github.com/alfizari/GTA-6-Save-decrypt) by alfizari: save container encryption research. VIce reads a parameter file the user supplies and doesn't ship it.
- earthonion and LilBigJP ([ztrx-ps5-save-import](https://github.com/LilBigJP/ztrx-ps5-save-import)): save container and sidecar findings.
- [GarlicTransfer](https://github.com/earthonion/GarlicTransfer) by earthonion handles PS5 transfers. The GarlicSaves client follows the [GarlicSaves API docs](https://garlicsaves.com/api/docs).

## Artwork

Loomirr made the VIce logos and captured the Cortez background. GTA VI imagery belongs to Rockstar Games and Take-Two Interactive. See [image credits and indexes](assets/IMAGE-CREDITS.md) for the source of each collection. The application and its artwork have separate terms.

## Terms

[License](LICENSE) · [Notice](NOTICE) · [Libraries](THIRD-PARTY.txt) · [Kerosene](notices/Kerosene/LICENSE.txt) · [Hash database](assets/garage-hash-index-LICENSE.txt)

PS5 uploads run the engine from the user's own installed copy of [GarlicTransfer](https://github.com/earthonion/GarlicTransfer) by earthonion (GPL-3.0). VIce Studio does not include or change it. Transfer keys and encryption use the public GarlicSaves API. VIce Studio is not affiliated with either.
