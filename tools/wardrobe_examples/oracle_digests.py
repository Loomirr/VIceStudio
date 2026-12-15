"""Serialize the expected layouts for wardrobe regression tests using the fixture schema."""

from hashlib import sha256
import json

from generate import (
    APPEARANCE, BASE_STATE, EQUIPPED, GUID, INVENTORY, ITEM, LUCIA_BOTTOM, LUCIA_SPARE, MAIN,
    NAMED, PARENT, QUANTITY, SLOT, WARDROBE, WEAR_STATE, WORN, data_word, jsav, story_sections,
    word_hex,
)


def inventory_for(sections, owner):
    return sections[INVENTORY]["$0x7a47cb05"]["$0xd3f59a5e"]["$0x789bdd41"][owner]


def look(sections, owner, key):
    players = sections[APPEARANCE]["$0x7a47cb05"]["$0x9653b39d"]["$0x32fe6867"]
    return next(record for record in players[owner]["$0x05d6ce7c"] if record["$key"] == word_hex(key))


def append_wardrobe_row(character, item, layer, guid, registry):
    values = {GUID: guid, PARENT: 2, ITEM: item, SLOT: layer, QUANTITY: 1, WEAR_STATE: 0}
    for column, value in values.items():
        character[WARDROBE][column].setdefault("$data", []).append(value)
    character[WARDROBE][EQUIPPED].append(False)
    character["$0xabb1e011"]["$data"].append(registry)


def kits(*garments):
    return [
        {"$0x65121749": data_word(item), "$0x3eaddcd7": data_word(BASE_STATE)}
        for item, _ in garments
    ]


def slot_digest(sections):
    return sha256(jsav(sections)).hexdigest()


def cases():
    lucia_uid = 0x20061000 << 32
    jason_uid = 0x20061001 << 32

    sections = story_sections()
    append_wardrobe_row(inventory_for(sections, 0), 0x068C4C99, 0x259C49AF, lucia_uid + 52, 36)
    yield "lucia_grant", slot_digest(sections)

    sections = story_sections()
    jason = inventory_for(sections, 1)
    append_wardrobe_row(jason, 0x0008A1AE, 0x022BD537, jason_uid + 41, 4)
    jason["$0xd558e4da"]["$data"].append(jason_uid + 30)
    yield "jason_first_grant", slot_digest(sections)

    sections = story_sections(equipped=True)
    inventory_for(sections, 0)[WARDROBE][EQUIPPED] = [False, True, True]
    inventory_for(sections, 0)[WARDROBE][WEAR_STATE]["$data"] = [0, 0, BASE_STATE]
    look(sections, 1, WORN)["$0xfb5bb20d"] = kits(LUCIA_BOTTOM, LUCIA_SPARE)
    yield "lucia_current_replacement", slot_digest(sections)

    for name, key in (("lucia_composes_in_empty", 0x563E915A), ("lucia_composes_in_occupied", NAMED)):
        sections = story_sections()
        append_wardrobe_row(inventory_for(sections, 0), *LUCIA_SPARE, lucia_uid + 52, 36)
        slot = look(sections, 1, key)
        slot["$0xfb5bb20d"] = kits(LUCIA_SPARE, LUCIA_BOTTOM)
        slot["$0xce95106e"] = data_word(0xC0D82033)
        yield name, slot_digest(sections)

    sections = story_sections(equipped=True)
    jason = inventory_for(sections, 1)
    # The new equipped tattoo is Jason's fourth main-inventory row. The root
    # row retains its existing position in the registry.
    tattoo = {GUID: jason_uid + 41, PARENT: 2, ITEM: 0xF2FB1FC8, SLOT: 0x1E13E02C, QUANTITY: 1}
    for column, value in tattoo.items():
        jason[MAIN][column]["$data"].append(value)
    jason[MAIN][EQUIPPED].append(True)
    jason["$0xd558e4da"]["$data"].append(jason_uid + 30)
    jason["$0xabb1e011"]["$data"].append(49)
    inventory = json.dumps(sections[INVENTORY], separators=(",", ":")).encode("ascii")
    yield "jason_equipped_tattoo_inventory", sha256(inventory).hexdigest()


if __name__ == "__main__":
    for test, digest in cases():
        print(f"{test} {digest}")
