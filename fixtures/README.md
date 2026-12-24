# VIce Studio practice saves

These files contain synthetic records. Never use them for a console transfer. VIce recognizes earlier practice saves by their preserved fingerprints, even after a cash edit or filename change.

Run `python -B tools/check_examples.py` from the project root. It builds the examples in a temporary folder and checks the bytes against this directory. No game installation, personal saves, account, or network connection is needed.

| Example | Generator in tools | Checks |
| --- | --- | --- |
| Wallet | fixtures_native | Both characters and linked totals |
| Wardrobe | wardrobe_examples | Equipped and spare clothes, named outfits, tattoos and a two-slot ZIP |
| Garage | garage_examples | Parked vehicles, a full garage, component edits and seven edit digests |
| Character | character_examples | Capacity, skills, relationship and physique |
| Inventory | armory_examples | Game inventory, discovery and an expected inventory document |
| Appearance, statistics, world and completion | more_examples | Synthetic slot state, linked counters, timers, contacts and progress |
| Practice loadout, looks and story | write_armory_sample and write_appearance_sample tests, private generator | Built from the fixtures above with made-up progress |

The ZIP contains two distinct Caught Slipping slots with separate metadata, stamped 21:06 and 21:07 Eastern on December 6, 2026. Export tests compare the untouched sibling.

[Garage fixture details](../tools/garage_examples/README.md) explain the independent edit digests. The separate `garage-build-digests.json` freezes three VIce output hashes for each of 75 stock builds and seven replacements. These snapshots catch changes to VIce’s own output.

See [Credits](../CREDITS.md) and [Notice](../NOTICE) for the project’s sources.
