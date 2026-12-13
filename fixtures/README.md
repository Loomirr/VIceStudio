# Local synthetic story-slot fixtures

The world example combines the synthetic clocks, active health, armour and spawn fields from the local world tests with the wallet example’s synthetic inventory. None of the examples use private save data.

The statistics fixture uses the wallet example's container with artificial values in all nine statistics groups. It includes matched story and character totals, linked earnings, two protected mirrors and a 64-bit integer above the exact range of a floating-point number. The Rust tests compare an edited earnings example and a decimal example against full-file SHA-256 hashes produced by the Save Garage 1.52.0 reference.

These files were built from test data and contain no console, account, or player data. The garage fixture combines the synthetic garage builder from the upstream plate and upgrade tests with a Jason wallet, a carried pistol-ammo row and an already-discovered Baller. The wardrobe fixture uses the upstream outfits test builder with Lucia's two-piece test outfit. Both use the JSAV story container and a synthetic ledger.

Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage)

The armory fixture uses the synthetic inventories and weapon compendium from the same pinned upstream revision's tests/test_guns_copy_recipes.py and a synthetic ledger. The character fixture combines this synthetic inventory with progress and capacity records for both characters. Neither contains player data.

The two-slot ZIP uses synthetic copies of the wardrobe fixture with separate metadata and companion files. Both slots display Caught Slipping (57%). Their test save times in US Eastern are 21:06 and 21:07 on December 6, 2026.

The fixture builders came from revision 4277df7f25944b2b17ee228bdadd9c92bbcce275. See [Licence](../LICENSE) and [Notice](../NOTICE).
