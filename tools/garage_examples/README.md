# Synthetic garage practice slots

Run from the repository root.

```powershell
python tools/garage_examples/generate.py
```

The generator writes `garage-story.jsav`, `garage-full.jsav`, and `garage-edit-digests.json` to `target/independent-garage-examples` by default. It uses the existing synthetic inventory generator for JSAV serialization and common helpers. It takes no game archive, saved slot, or external catalogue as input. GUIDs, vehicle record keys and serials, plates, wallet balances, and the placement of the vehicles are authored for the examples.

| File | Coverage |
| --- | --- |
| `garage-story.jsav` | Chavos XS and Tulip with paint and tint layers, one open parking space, and a discovered Baller. |
| `garage-full.jsav` | The same two cars and a Baller in the last space. The Baller has a linked tracker for nested-inventory tests. |
| `garage-edit-digests.json` | Whole-file SHA-256 expectations for a plate change, three upgrades, a livery, and two bumper options. The generator constructs each expected state directly from the authored values. |

The garage property, container, and bay field values were verified against the hierarchy of a game-written inventory. The vehicle item IDs and paint, glass, and shop component identifiers were checked against the local Xbox story inventory and component tables. These identifiers describe game data and record compatibility. The generated files carry a synthetic marker and contain no player data.
