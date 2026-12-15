"""Generate the fictional Armory practice slot and its inventory test oracle."""

import argparse
import json
from pathlib import Path
import struct


INVENTORY = 0xD3F59A5E
STATISTICS = 0x0635CBD9
LEDGER = 0x6296C122
DISCOVERY = 0xDBF71C51
SAMPLE_MARKER = 0xFFCE0007
MAIN, STORAGE, WEAPONS, WARDROBE, ROOT = (
    "$0xfc8f2620", "$0x6ebbccb1", "$0xc500ddf4", "$0x9098d12e", "$0x1085013f",
)
GUID, PARENT, ITEM, SLOT, QUANTITY, EQUIPPED = (
    "$0xb4bfeab1", "$0xc5730137", "$0xbe8e255c", "$0x12ae4287", "$0xe3fead7a", "$0x63b44f39",
)
BASE_COLUMNS = (
    (GUID, "int64_array"), (PARENT, "int_array"), (ITEM, "int_array"),
    (SLOT, "int_array"), (QUANTITY, "int64_array"), (EQUIPPED, None),
)
WEAPON_COLUMNS = (*BASE_COLUMNS,
    ("$0x4b22373a", "int_array"), ("$0xc0251e62", "int_array"),
    ("$0x73d707b5", "char_array"), ("$0xce559722", "int_array"),
    ("$0x37cd3fc1", "int_array"), ("$0xc84eb3e9", None), ("$0x0882cd47", None), ("$0x590ad213", None),
)
CASH = (315, 515)
# The 16 ordinary recipe identifiers advertised by VIce's Armory catalogue.
# The remaining catalogue items use separate unlock logic.
DISCOVERED_RECIPES = (
    0x2E40179C, 0x3A7F4DE1, 0x40C2BFB8, 0x42A2194A, 0x5EA6E528, 0x63701876,
    0x6B992EEE, 0x6EE185AC, 0x817F229B, 0x8D6185FC, 0x9B877501, 0x9FCAD864,
    0xA0F6D6A7, 0xA4C51AAE, 0xBB98E9A9, 0xEC26DA4A,
)
CIVILIAN = 0xA0F6D6A7
# Fixed base-kit and child IDs. Each pair identifies an in-game record and its slot.
CIVILIAN_BASE_KIT = (0xB4728725, 0xF9C2DF2E)
CIVILIAN_PARTS = (
    (0x007CC8A4, 0xC771068F), (0x2367DC88, 0xD2F8CC54), (0x2D2BE48E, 0x9649F2DF),
    (0x36D1DBA0, 0x67AA8E9C), (0x6A89A4D9, 0xE4698365), (0xA73204B2, 0xD2D947AE),
    (0xFA32DEC2, 0x8A374CC4),
)


def game_hash(name):
    value = 0
    mask = 0xFFFFFFFF
    for byte in name.encode("ascii"):
        value = ((value + byte) * 1025) & mask
        value ^= value >> 6
    value = (9 * value) & mask
    return ((value ^ (value >> 11)) * 32769) & mask


def typed(kind, data):
    return {"$content": kind, "$data": list(data)}


def columnar(rows, columns):
    values = list(zip(*rows, strict=True)) if rows else [()] * len(columns)
    return {
        key: typed(kind, column) if kind else list(column)
        for (key, kind), column in zip(columns, values, strict=True)
    }


def inventory(owner, *, civilian=False):
    # Invented GUID namespaces. Appendable registry rows point into one of five lists.
    namespace = (0x42060910 + owner) << 32
    player, character, weapon_container = namespace + 8, namespace + 40, namespace + 22
    main = [
        (player, 0, game_hash("sp_player"), 0, 1, False),
        (namespace + 14, 0, game_hash("currency_cash"), game_hash("slotid_currency_cash_20000"), CASH[owner], False),
        (namespace + 16, 1, game_hash("wardrobe"), game_hash("slotid_wardrobe"), 1, False),
        (weapon_container, 1, game_hash("weapon_container"), game_hash("slotid_weapon_container"), 1, False),
        (namespace + 35, 1, game_hash("consumable_pocket_vape_001"), game_hash("slotid_pocket"), 1, False),
    ]
    root = [(character, 0, game_hash("character"), game_hash(f"slotid_character_{owner}"), 1, False)]
    parents = [player, character]
    registry = [*(16 * index + 1 for index in range(len(main))), 5]
    history = []
    weapons = []
    if civilian:
        # The oracle explicitly places the one weapon, its base kit and the
        # seven kit children in their expected separate lists and parent slots.
        weapon, kit = namespace + 41, namespace + 42
        parents.extend((weapon_container, weapon, kit))
        weapons.append((
            weapon, 2, CIVILIAN, game_hash("slotid_owned_weapons_0"), 1, False,
            0, 0xFFFFFFFF, 0, 0, 0xC0000002 + owner, True, True, False,
        ))
        registry.append(3)
        kit_rows = [(kit, 3, *CIVILIAN_BASE_KIT, 1, True)]
        kit_rows.extend(
            (namespace + 43 + index, 4, item, slot, 1, True)
            for index, (item, slot) in enumerate(CIVILIAN_PARTS)
        )
        registry.extend((len(main) + index) * 16 + 1 for index in range(len(kit_rows)))
        main.extend(kit_rows)
        history.append({"$data": f"0x{CIVILIAN:08x}"})
    wardrobe = columnar([], (*BASE_COLUMNS, ("$0x9dac6294", "int_array")))
    return {
        "$0x3e226822": 0xC0000002 + owner,
        "$0xd558e4da": typed("int64_array", parents),
        "$0xabb1e011": typed("int_array", registry),
        "$0x62edb0ef": history,
        MAIN: columnar(main, BASE_COLUMNS),
        STORAGE: columnar([], BASE_COLUMNS),
        WEAPONS: columnar(weapons, WEAPON_COLUMNS),
        WARDROBE: wardrobe,
        ROOT: columnar(root, BASE_COLUMNS),
    }


def wrapped(section, value):
    return {"$0x7a47cb05": {f"$0x{section:08x}": value}}


def sections():
    return {
        INVENTORY: wrapped(INVENTORY, {"$0x789bdd41": [inventory(0), inventory(1)]}),
        STATISTICS: wrapped(STATISTICS, {
            "$0x50983a95": [game_hash("moneyownednowpocket"), game_hash("moneyownednow")],
            "$0x592f1d24": [0],
            "$0xe93457ea": [game_hash("story000"), game_hash("charlucia"), game_hash("charjason")],
            "$0x97232209": {
                "$0x92f37a48": [0, 1, 0, 1], "$0x4d20ff5b": [0, 0, 0, 0], "$0x46be9d78": [1, 1, 2, 2],
                "$0x450ce2f0": typed("int64_array", [CASH[0], CASH[0], CASH[1], CASH[1]]),
            },
        }),
        LEDGER: {"$0x24d043f2": {"$0x6296c122": {"$0x45a134ec": {}}}},
        DISCOVERY: wrapped(DISCOVERY, {"$0x1b02caf4": [{
            "$0x53786a88": 5,
            "$0x872289a1": typed("int_array", DISCOVERED_RECIPES),
            "$0x4b621302": typed("int_array", [1] * len(DISCOVERED_RECIPES)),
        }]}),
        SAMPLE_MARKER: {"synthetic": "VIce armory practice story", "schema": 1},
    }


def jsav(documents):
    payload = bytearray()
    table = bytearray(b"JSAV\x03\0\0\0" + struct.pack("<II", len(documents), 0))
    offset = 16 + 20 * len(documents)
    for section, document in documents.items():
        encoded = json.dumps(document, separators=(",", ":")).encode("ascii")
        table.extend(struct.pack("<IIIII", section, 0, 0, offset + len(payload), len(encoded)))
        payload.extend(encoded)
    result = table + payload + b"]\r\n}"
    return bytes(result + bytes(2 + (-(len(result) + 2) % 16)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path)
    args = parser.parse_args()
    args.output_directory.mkdir(parents=True, exist_ok=True)
    (args.output_directory / "armory-story.jsav").write_bytes(jsav(sections()))
    gold = json.dumps(inventory(1, civilian=True), indent=2, ensure_ascii=True)
    (args.output_directory / "armory-jason-civilian.json").write_bytes(gold.encode("ascii") + b"\n")


if __name__ == "__main__":
    main()
