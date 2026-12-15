"""Build test slots from authored values and VIce's readable JSAV schema."""

import argparse
import json
from pathlib import Path
import struct


INVENTORY = 0xD3F59A5E
STATISTICS = 0x0635CBD9
LEDGER = 0x6296C122
SAMPLE_MARKER = 0xFFCE0007
LIST_KEYS = ("$0xfc8f2620", "$0x6ebbccb1", "$0xc500ddf4", "$0x9098d12e", "$0x1085013f")
COLUMN_KEYS = (
    "$0xb4bfeab1", "$0xc5730137", "$0xbe8e255c", "$0x12ae4287", "$0xe3fead7a", "$0x63b44f39",
)


def game_hash(name):
    mask = 0xFFFFFFFF
    value = 0
    for byte in name.encode("ascii"):
        value = ((value + byte) * 1025) & mask
        value ^= value >> 6
    value = (value * 9) & mask
    return ((value ^ (value >> 11)) * 32769) & mask


def typed(values, kind="int_array"):
    return {"$content": kind, "$data": values}


def columns(rows, raw_quantities):
    values = list(zip(*rows)) if rows else [()] * len(COLUMN_KEYS)
    return {
        key: list(value) if raw_quantities and i == 4
        else typed(list(value), "int64_array" if i == 0 else "int_array")
        for i, (key, value) in enumerate(zip(COLUMN_KEYS, values, strict=True))
    }


def character_inventory(owner, cash, generic_pocket):
    # GUIDs are fixed synthetic values. A parent column stores an index into
    # the inventory's parent list. Root is also its own parent.
    prefix = (0x11111111 * (owner + 1)) << 32
    player, character = prefix + 101, prefix + 102
    main = [
        (player, 0, game_hash("sp_player"), 0, 1, False),
        (prefix + 103, 0, game_hash("currency_cash"),
         game_hash("slotid_currency_cash_20000"), cash, False),
    ]
    if generic_pocket:
        main.append((prefix + 104, 1, 0xFA110017, game_hash("slotid_pocket"), owner + 2, False))
    root = [(character, 0, game_hash("character"), game_hash(f"slotid_character_{owner}"), 1, False)]
    lists = (main, [], [], [], root)
    entries = {key: columns(rows, raw_quantities=owner == 1) for key, rows in zip(LIST_KEYS, lists, strict=True)}
    entries.update({
        "$0x3e226822": 0xC0000002 + owner,
        "$0xd558e4da": typed([player, character], "int64_array"),
        "$0xabb1e011": typed([
            row * 16 + kind
            for kind, table in enumerate(lists, 1)
            for row in range(len(table))
        ]),
    })
    return entries


def make_slot(name, cash, generic_pocket):
    inventory = {"$0x7a47cb05": {"$0xd3f59a5e": {"$0x789bdd41": [
        character_inventory(owner, amount, generic_pocket) for owner, amount in enumerate(cash)
    ]}}}
    statistics = {"$0x7a47cb05": {"$0x0635cbd9": {
        "$0x50983a95": [game_hash("moneyownednowpocket"), game_hash("moneyownednow")],
        "$0x97232209": {
            "$0x92f37a48": typed([0, 1, 0, 1, 0]),
            "$0x46be9d78": typed([1, 1, 2, 2, 0]),
            "$0x450ce2f0": typed([cash[0], cash[0] + 15000, cash[1], cash[1] + 15000, 15000],
                                 "int64_array"),
        },
    }}}
    ledger = {"$0x24d043f2": {"$0x6296c122": {"$0x45a134ec": {}}}}
    return serialize({
        INVENTORY: inventory,
        STATISTICS: statistics,
        LEDGER: ledger,
        SAMPLE_MARKER: {"synthetic": "VIce independent inventory fixture", "sample": name},
    })


def serialize(documents):
    table = bytearray(b"JSAV\x03\0\0\0" + struct.pack("<2I", len(documents), 0))
    body = bytearray()
    body_start = len(table) + 20 * len(documents)
    for section, document in documents.items():
        payload = json.dumps(document, separators=(",", ":"), ensure_ascii=True).encode("ascii")
        table.extend(struct.pack("<5I", section, 0, 0, body_start + len(body), len(payload)))
        body.extend(payload)
    result = table + body + b"]\r\n}"
    result.extend(bytes(2 + (-(len(result) + 2) % 16)))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path)
    args = parser.parse_args()
    args.output_directory.mkdir(parents=True, exist_ok=True)
    for name, cash, with_pocket in (
        ("studio-wallet", (500, 725), False),
        ("inventory-independent", (53, 83), True),
    ):
        (args.output_directory / f"{name}.jsav").write_bytes(make_slot(name, cash, with_pocket))


if __name__ == "__main__":
    main()
