"""Generate synthetic wardrobe practice slots and a two-slot ZIP without input files."""

import argparse
from io import BytesIO
import json
from pathlib import Path
import struct
from zipfile import ZipFile, ZipInfo


INVENTORY = 0xD3F59A5E
STATISTICS = 0x0635CBD9
LEDGER = 0x6296C122
APPEARANCE = 0x9653B39D
SAMPLE_MARKER = 0xDBF71C51
WORN = 0x9D26590D
NAMED = 0xE251A9C6
BASE_STATE = 0x44E21C90
GENERIC_LABEL = 0xCBE62F7C
LUCIA_TOP = (0x49B92D9F, 0x025DD593)
LUCIA_BOTTOM = (0xAE5DBC02, 0x7B3AF719)
LUCIA_SPARE = (0x03CA8EE1, 0x025DD593)
SAVED_SLOTS = (
    0x563E915A, 0x6D89BEDC, 0x880274E1, 0x9C0B9D3B, 0x9DC7A0B3, 0xA1205245,
    0xB8A05664, 0xCA6379EA, NAMED, 0xFD375F91, 0xFEFD631D,
)
MAIN, STASH, WEAPONS, WARDROBE, ROOT = (
    "$0xfc8f2620", "$0x6ebbccb1", "$0xc500ddf4", "$0x9098d12e", "$0x1085013f",
)
GUID, PARENT, ITEM, SLOT, QUANTITY, EQUIPPED, WEAR_STATE = (
    "$0xb4bfeab1", "$0xc5730137", "$0xbe8e255c", "$0x12ae4287", "$0xe3fead7a",
    "$0x63b44f39", "$0x9dac6294",
)


def word_hex(number):
    return f"0x{number:08x}"


def wrapped(section, body):
    return {"$0x7a47cb05": {f"${word_hex(section)}": body}}


def game_hash(name):
    mask = 0xFFFFFFFF
    result = 0
    for byte in name.encode("ascii"):
        result = ((result + byte) * 1025) & mask
        result ^= result >> 6
    result = (result * 9) & mask
    return ((result ^ (result >> 11)) * 32769) & mask


def typed(content, values, *, omit_empty_data=False):
    result = {"$content": content}
    if values or not omit_empty_data:
        result["$data"] = list(values)
    return result


def inventory_columns(rows, *, wardrobe=False):
    """Turn inventory rows into the parallel arrays consumed by Rust."""
    keys = [GUID, PARENT, ITEM, SLOT, QUANTITY, EQUIPPED]
    if wardrobe:
        keys.append(WEAR_STATE)
    values = list(zip(*rows, strict=True)) if rows else [()] * len(keys)
    columns = {}
    for key, column in zip(keys, values, strict=True):
        if key == EQUIPPED:
            columns[key] = list(column)
        else:
            content = "int64_array" if key in (GUID, QUANTITY) else "int_array"
            columns[key] = typed(content, column, omit_empty_data=wardrobe)
    return columns


def inventory(owner, cash, garments, worn_count):
    # Fixed invented namespaces and counters. The registry encodes a table number and row index.
    uid = (0x20061000 + owner) << 32
    player, character, wardrobe = uid + 10, uid + 20, uid + 30
    main = [
        (player, 0, game_hash("sp_player"), 0, 1, False),
        (uid + 40, 0, game_hash("currency_cash"), game_hash("slotid_currency_cash_20000"), cash, False),
        (wardrobe, 1, game_hash("wardrobe"), game_hash("slotid_wardrobe"), 1, False),
    ]
    root = [(character, 0, game_hash("character"), game_hash(f"slotid_character_{owner}"), 1, False)]
    clothing = [
        (uid + 50 + index, 2, garment, layer, 1, index < worn_count, 0)
        for index, (garment, layer) in enumerate(garments)
    ]
    tables = {MAIN: main, STASH: [], WEAPONS: [], WARDROBE: clothing, ROOT: root}
    return {
        "$0x3e226822": 0xC0000002 + owner,
        "$0xd558e4da": typed("int64_array", [player, character, wardrobe] if clothing else [player, character]),
        "$0xabb1e011": typed("int_array", [
            (row << 4) | table_number
            for table_number, rows in enumerate(tables.values(), 1)
            for row in range(len(rows))
        ]),
        **{table: inventory_columns(rows, wardrobe=table == WARDROBE) for table, rows in tables.items()},
    }


def data_word(value):
    return {"$data": word_hex(value)}


def outfit_record(key, garments=(), label=0):
    return {
        "$key": word_hex(key),
        "$0xce95106e": data_word(label),
        "$0xd690d968": 0,
        "$0x890aca98": [],
        "$0xfb5bb20d": [
            {"$0x3eaddcd7": data_word(BASE_STATE), "$0x65121749": data_word(garment)}
            for garment, _ in garments
        ],
    }


def character_appearance(owner, worn, named):
    # Empty game-controlled looks allow tattoo tests to add their own data.
    records = [outfit_record(WORN, worn, GENERIC_LABEL if worn else 0)]
    records.extend(outfit_record(key) for key in (0x13CBED55, 0xA714BF1A, 0x2750D0B2, 0x3DB5F65A))
    records.extend(
        outfit_record(key, named, GENERIC_LABEL) if key == NAMED and named else outfit_record(key)
        for key in SAVED_SLOTS
    )
    return {
        "$key": word_hex(game_hash(f"player_{owner}")),
        "$0x6a7e136d": data_word(WORN),
        "$0x8272bc03": data_word(WORN),
        "$0xcabbe057": [],
        "$0x05d6ce7c": records,
    }


def story_sections(*, equipped=False, jason_cash=730):
    lucia_cash = 420
    named = (LUCIA_TOP, LUCIA_BOTTOM)
    worn = named if equipped else ()
    owned = (*named, LUCIA_SPARE) if equipped else named
    return {
        INVENTORY: wrapped(INVENTORY, {"$0x789bdd41": [
            inventory(0, lucia_cash, owned, len(worn)),
            inventory(1, jason_cash, (), 0),
        ]}),
        STATISTICS: wrapped(STATISTICS, {
            "$0x50983a95": [game_hash("moneyownednowpocket"), game_hash("moneyownednow")],
            "$0x97232209": {
                "$0x92f37a48": typed("int_array", [0, 1, 0, 1]),
                "$0x46be9d78": typed("int_array", [1, 1, 2, 2]),
                "$0x450ce2f0": typed("int64_array", [lucia_cash, lucia_cash, jason_cash, jason_cash]),
            },
        }),
        LEDGER: {"$0x24d043f2": {"$0x6296c122": {"$0x45a134ec": {}}}},
        APPEARANCE: wrapped(APPEARANCE, {"$0x32fe6867": [
            character_appearance("jason", (), ()),
            character_appearance("lucia", worn, named),
        ]}),
        SAMPLE_MARKER: {"synthetic": "VIce wardrobe practice story", "schema": 1},
    }


def jsav(sections):
    table = bytearray(b"JSAV\x03\0\0\0" + struct.pack("<II", len(sections), 0))
    payload = bytearray()
    offset = 16 + 20 * len(sections)
    for key, body in sections.items():
        encoded = json.dumps(body, separators=(",", ":")).encode("ascii")
        table.extend(struct.pack("<IIIII", key, 0, 0, offset + len(payload), len(encoded)))
        payload.extend(encoded)
    slot = table + payload + b"]\r\n}"
    return bytes(slot + bytes(2 + (-(len(slot) + 2) % 16)))


def metadata(seconds):
    """Write only the subtitle and timestamp consumed by the package reader."""
    title = b"Caught Slipping (57%)\0"
    params = bytes(0x68) + struct.pack("<q", seconds)
    keys, values, entries = bytearray(), bytearray(), bytearray()
    for key, kind, value in ((b"SUBTITLE", 0x0204, title), (b"PARAMS", 0x0004, params)):
        entries.extend(struct.pack("<HHIII", len(keys), kind, len(value), len(value), len(values)))
        keys.extend(key + b"\0")
        values.extend(value)
    key_at = 20 + len(entries)
    return b"\0PSF" + struct.pack("<IIII", 0x0101, key_at, key_at + len(keys), 2) + entries + keys + values


def two_slot_zip(story):
    output = BytesIO()
    with ZipFile(output, "w") as archive:
        archive.comment = b"VIce synthetic wardrobe examples"
        for name, timestamp, slot in (
            ("SARC0000", 1796609160, story),
            ("SARC0001", 1796609220, jsav(story_sections(jason_cash=765))),
        ):
            base = f"slots/{name}"
            for member, value in (
                (name, slot),
                ("sce_sys/param.sfo", metadata(timestamp)),
                ("sidecar.bin", f"Practice wardrobe companion for {name}.\n".encode("ascii")),
            ):
                info = ZipInfo(f"{base}/{member}")
                info.create_system = 3
                info.external_attr = 0o100644 << 16
                archive.writestr(info, value)
    return output.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path)
    args = parser.parse_args()
    args.output_directory.mkdir(parents=True, exist_ok=True)
    story = jsav(story_sections())
    for name, contents in (
        ("wardrobe-story.jsav", story),
        ("wardrobe-equipped-story.jsav", jsav(story_sections(equipped=True))),
        ("two-slot-outfits.zip", two_slot_zip(story)),
    ):
        (args.output_directory / name).write_bytes(contents)


if __name__ == "__main__":
    main()
