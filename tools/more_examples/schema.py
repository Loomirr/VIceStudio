"""Readable JSAV fixture records with deterministic, authored inventory IDs."""

import json
import struct


INVENTORY = 0xD3F59A5E
STATISTICS = 0x0635CBD9
LEDGER = 0x6296C122
MARKER = 0xFFCE0007


def game_hash(name):
    mask = 0xFFFFFFFF
    value = 0
    for byte in name.encode("ascii"):
        value = ((value + byte) * 1025) & mask
        value ^= value >> 6
    value = (9 * value) & mask
    return ((value ^ (value >> 11)) * 32769) & mask


def wrapped(section, body):
    return {"$0x7a47cb05": {f"$0x{section:08x}": body}}


def script_properties(section, body):
    return {"$0x24d043f2": {f"$0x{section:08x}": {"$0x45a134ec": body}}}


def hash_word(value):
    return f"0x{value:08x}"


def data_word(value):
    return {"$data": hash_word(value)}


def typed(kind, data):
    return {"$content": kind, "$data": list(data)}


def columns(rows):
    keys = ("$0xb4bfeab1", "$0xc5730137", "$0xbe8e255c", "$0x12ae4287", "$0xe3fead7a", "$0x63b44f39")
    values = list(zip(*rows, strict=True)) if rows else [()] * len(keys)
    types = ("int64_array", "int_array", "int_array", "int_array", "int64_array", None)
    return {
        key: typed(kind, value) if kind else list(value)
        for key, kind, value in zip(keys, types, values, strict=True)
    }


def inventory(namespace, owner, cash, items):
    uid = (namespace + owner) << 32
    player, character, wardrobe = uid + 3, uid + 17, uid + 21
    main = [
        (player, 0, game_hash("sp_player"), 0, 1, False),
        (uid + 12, 0, game_hash("currency_cash"), game_hash("slotid_currency_cash_20000"), cash, False),
        (wardrobe, 1, game_hash("wardrobe"), game_hash("slotid_wardrobe"), 1, False),
    ]
    main.extend((uid + 30 + i, 2, item, slot, 1, False) for i, (item, slot) in enumerate(items))
    root = [(character, 0, game_hash("character"), game_hash(f"slotid_character_{owner}"), 1, False)]
    return {
        "$0x3e226822": 0xC0000002 + owner,
        "$0xd558e4da": typed("int64_array", [player, character, wardrobe] if items else [player, character]),
        "$0xabb1e011": typed("int_array", [*(16 * i + 1 for i in range(len(main))), 5]),
        "$0xfc8f2620": columns(main),
        "$0x6ebbccb1": columns([]),
        "$0xc500ddf4": columns([]),
        "$0x9098d12e": {**columns([]), "$0x9dac6294": typed("int_array", [])},
        "$0x1085013f": columns(root),
    }


def base_sections(name, namespace, cash, items=((), ())):
    return {
        INVENTORY: wrapped(INVENTORY, {"$0x789bdd41": [
            inventory(namespace, index, amount, carried)
            for index, (amount, carried) in enumerate(zip(cash, items, strict=True))
        ]}),
        STATISTICS: wallet_statistics(cash),
        LEDGER: script_properties(LEDGER, {}),
        MARKER: {"synthetic": f"VIce {name} practice story", "schema": 1},
    }


def wallet_statistics(cash):
    return wrapped(STATISTICS, {
        "$0x50983a95": [game_hash("moneyownednowpocket"), game_hash("moneyownednow")],
        "$0x592f1d24": [0],
        "$0xe93457ea": [game_hash(name) for name in ("story000", "charlucia", "charjason")],
        "$0x97232209": {
            "$0x92f37a48": [0, 1, 0, 1], "$0x4d20ff5b": [0, 0, 0, 0], "$0x46be9d78": [1, 1, 2, 2],
            "$0x450ce2f0": typed("int64_array", [cash[0], cash[0], cash[1], cash[1]]),
        },
    })


def jsav(documents, tokens=()):
    payload = bytearray()
    table = bytearray(b"JSAV\x03\0\0\0" + struct.pack("<II", len(documents), 0))
    offset = 16 + 20 * len(documents)
    for section, document in documents.items():
        encoded = json.dumps(document, separators=(",", ":")).encode("ascii")
        for token in tokens:
            # A Rust statistics edit deliberately uses exactly six decimal places.
            encoded = encoded.replace(f'"raw_decimal:{token}"'.encode("ascii"), token.encode("ascii"))
        table.extend(struct.pack("<IIIII", section, 0, 0, offset + len(payload), len(encoded)))
        payload.extend(encoded)
    result = table + payload + b"]\r\n}"
    return bytes(result + bytes(2 + (-(len(result) + 2) % 16)))
