"""Generate the VIce character practice slot from authored values and the readable JSAV schema."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct


INVENTORY = 0xD3F59A5E
STATISTICS = 0x0635CBD9
LEDGER = 0x6296C122
CHARACTERS = 0x22A87829
PHYSIQUE = 0x46F14889
DISCOVERY = 0xDBF71C51
SAMPLE_MARKER = 0xFFCE0007
PEOPLE = ("lucia", "jason")
ACTORS = ("$0x149f1b42", "$0x6e3c5198")
CAPACITIES = ("healthmax", "staminamax", "meleestaminamax", "specialabilitymax")
SKILL_SLOTS = (9, 10, 13, 15, 19, 20, 35)
SKILLS = ((12, 18, 9, 16, 24, 11, 30), (19, 13, 16, 8, 27, 14, 21))
CASH = (370, 640)
DEFAULT_BARS = ((50, 50, 50, 50), (50, 50, 50, 50))
EDITED_BARS = ((83, 50, 50, 50), (50, 50, 91, 50))
# Muscle, weight, cardio and focus levels for each character.
TRAINING = ((1, 0, 0, 1), (2, 1, 1, 0))
TRAINING_COLUMNS = ("muscle", "weight", "cardio", "focus")


def game_hash(name):
    word = 0
    mask = 0xFFFFFFFF
    for byte in name.encode("ascii"):
        word = ((word + byte) * 1025) & mask
        word ^= word >> 6
    word = (word * 9) & mask
    return ((word ^ (word >> 11)) * 32769) & mask


def section_key(section):
    return f"$0x{section:08x}"


def wrapped(section, value):
    return {"$0x7a47cb05": {section_key(section): value}}


def script_properties(section, value):
    return {"$0x24d043f2": {section_key(section): {"$0x45a134ec": value}}}


def typed(kind, values):
    return {"$content": kind, "$data": list(values)}


def inventory_columns(rows):
    columns = list(zip(*rows, strict=True)) if rows else [()] * 6
    return {
        key: typed(kind, values) if kind else list(values)
        for (key, kind), values in zip((
            ("$0xb4bfeab1", "int64_array"),
            ("$0xc5730137", "int_array"),
            ("$0xbe8e255c", "int_array"),
            ("$0x12ae4287", "int_array"),
            ("$0xe3fead7a", "int64_array"),
            ("$0x63b44f39", None),
        ), columns, strict=True)
    }


def character_inventory(owner):
    # The two inventories use invented GUID namespaces. Parent slots resolve
    # through the parent table, and registry rows identify their source lists.
    uid = (0x23140800 + owner) << 32
    player, character = uid + 1, uid + 20
    rows = [
        (player, 0, game_hash("sp_player"), 0, 1, False),
        (uid + 4, 0, game_hash("currency_cash"), game_hash("slotid_currency_cash_20000"), CASH[owner], False),
        (uid + 5, 1, game_hash("wardrobe"), game_hash("slotid_wardrobe"), 1, False),
        (uid + 6, 1, game_hash("weapon_container"), game_hash("slotid_weapon_container"), 1, False),
        (uid + 7, 1, game_hash("ammo_pistol"), game_hash("slotid_ammo"), 10 + owner * 7, False),
        (uid + 8, 1, game_hash("consumable_pocket_pills_001"), game_hash("slotid_pocket"), 1 + owner, False),
    ]
    root = [(character, 0, game_hash("character"), game_hash(f"slotid_character_{owner}"), 1, False)]
    tables = {"$0xfc8f2620": rows, "$0x6ebbccb1": [], "$0xc500ddf4": [], "$0x9098d12e": [], "$0x1085013f": root}
    tables = {name: inventory_columns(values) for name, values in tables.items()}
    tables["$0x9098d12e"]["$0x9dac6294"] = typed("int_array", [])
    return {
        "$0x3e226822": 0xC0000002 + owner,
        "$0xd558e4da": typed("int64_array", [player, character]),
        "$0xabb1e011": typed("int_array", [*(16 * row + 1 for row in range(len(rows))), 5]),
        "$0x62edb0ef": [],
        **tables,
    }


def character_record(person, bars):
    muscle, weight, _, _ = TRAINING[person]
    attributes = [0] * 36
    attributes[0:4] = bars
    attributes[30:34] = bars
    for index, value in zip(SKILL_SLOTS, SKILLS[person], strict=True):
        attributes[index] = value
    attributes[14] = (40, 60, 80, 100)[weight]
    attributes[24] = (32, 47)[person]
    attributes[29] = (40, 60, 80, 90, 100)[muscle] if person == 0 else (40, 60, 80, 100)[muscle]
    return {
        "$0xacec22be": {"$data": f"0x{game_hash(PEOPLE[person]):08x}"},
        "$0x749dbb9e": typed("int_array", attributes),
        "$0x177caa16": (-27.0, 4.0)[person],
        "$0x5a5b3473": (2, 0)[person],
    }


def physique_record(person):
    muscle, weight, cardio, focus = TRAINING[person]
    return {
        "$0x98a91935": 4 * muscle + weight,
        "$0x2c4379f2": muscle,
        "$0x6d5fdcac": 4 + person,
        "$0x9e5680ec": 1,
        "$0x1f03ac22": weight,
        "$0x08afad69": 3 + person,
        "$0x381bd0ae": cardio,
        "$0xbbacaf36": 2 + person,
        "$0x62d12a89": person,
        "$0xd3de8c6b": focus,
        "$0x168792d9": 1 + person,
    }


def statistics(bars):
    bases = ("points", "rank", "currentlevel", "numlevelups", "numleveldowns", "moneyownednowpocket", "moneyownednow")
    qualifiers = (*CAPACITIES, *TRAINING_COLUMNS, "")
    owners = ("story000", "charlucia", "charjason")

    def group(rows):
        basis, qualifier, owner, value = map(list, zip(*rows, strict=True))
        return {
            "$0x92f37a48": basis,
            "$0x4d20ff5b": qualifier,
            "$0x46be9d78": owner,
            "$0x450ce2f0": value,
        }

    bar_and_training = []
    wallet = []
    for person, owner in enumerate((1, 2)):
        for qualifier, value in enumerate(bars[person]):
            bar_and_training.extend(((0, qualifier, owner, value), (1, qualifier, owner, value)))
        for qualifier, level in enumerate(TRAINING[person], start=len(CAPACITIES)):
            bar_and_training.append((2, qualifier, owner, level))
            if qualifier != len(CAPACITIES):
                bar_and_training.extend(((3, qualifier, owner, level), (4, qualifier, owner, 0)))
        wallet.extend(((5, 8, owner, CASH[person]), (6, 8, owner, CASH[person])))
    return wrapped(STATISTICS, {
        "$0x50983a95": [game_hash(name) for name in bases],
        "$0x592f1d24": [game_hash(name) for name in qualifiers],
        "$0xe93457ea": [game_hash(name) for name in owners],
        "$0x085ee24c": group(bar_and_training),
        "$0x97232209": group(wallet),
    })


def sections(bars):
    return {
        INVENTORY: wrapped(INVENTORY, {"$0x789bdd41": [character_inventory(n) for n in range(2)]}),
        STATISTICS: statistics(bars),
        LEDGER: script_properties(LEDGER, {}),
        CHARACTERS: wrapped(CHARACTERS, {
            "$0xdad204f6": [character_record(person, values) for person, values in enumerate(bars)],
            "$0xab1347a3": 73,
            "$0xe32a3fbf": 40,
            "$0x41319109": 98,
            "$0x650b110b": 2,
            "$0x5a51aa09": False,
            "$0xa166f47a": False,
        }),
        PHYSIQUE: script_properties(PHYSIQUE, {actor: physique_record(person) for person, actor in enumerate(ACTORS)}),
        DISCOVERY: wrapped(DISCOVERY, {"$0x1b02caf4": [{
            "$0x53786a88": 5,
            "$0x872289a1": [game_hash("weaponspec_pistol_civilian_default")],
            "$0x4b621302": [1],
        }]}),
        SAMPLE_MARKER: {"synthetic": "VIce character practice story", "schema": 1},
    }


def jsav(documents):
    payload = bytearray()
    table = bytearray(b"JSAV\x03\0\0\0" + struct.pack("<II", len(documents), 0))
    offset = 16 + 20 * len(documents)
    for section, data in documents.items():
        encoded = json.dumps(data, separators=(",", ":")).encode("ascii")
        table.extend(struct.pack("<IIIII", section, 0, 0, offset + len(payload), len(encoded)))
        payload.extend(encoded)
    result = table + payload + b"]\r\n}"
    return bytes(result + bytes(2 + (-(len(result) + 2) % 16)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--print-capacity-digest", action="store_true", help="Print the regression oracle SHA-256")
    args = parser.parse_args()
    args.output_directory.mkdir(parents=True, exist_ok=True)
    (args.output_directory / "character-story.jsav").write_bytes(jsav(sections(DEFAULT_BARS)))
    if args.print_capacity_digest:
        print(sha256(jsav(sections(EDITED_BARS))).hexdigest())


if __name__ == "__main__":
    main()
