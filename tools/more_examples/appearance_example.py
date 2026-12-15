from hashlib import sha256

from schema import base_sections, data_word, hash_word, jsav, script_properties, wrapped


APPEARANCE = 0x9653B39D
SPAWN = 0xEC2A7CE9
PED = 0xE528FE31
BASE = 0x44E21C90
MISSION_STATE = 0x5981C47E
LUCIA, JASON = 0xD058819F, 0x072B3FF4
LUCIA_STYLE, LUCIA_COLOUR = 0xA187DEC1, 0xFC48B3FD
JASON_STYLE, JASON_COLOUR = 0x4C4ECAE2, 0xCA00E972
BRAID, DARK = 0x6680F06E, 0xB9691420
NAMED_SLOTS = (
    0x563E915A, 0x6D89BEDC, 0x880274E1, 0x9C0B9D3B, 0x9DC7A0B3, 0xA1205245,
    0xB8A05664, 0xCA6379EA, 0xE251A9C6, 0xFD375F91, 0xFEFD631D,
)


def kit(item, state=BASE):
    return {"$0x65121749": data_word(item), "$0x3eaddcd7": data_word(state)}


def look(key, kits, label=0):
    return {
        "$key": hash_word(key),
        "$0xfb5bb20d": kits,
        "$0xce95106e": data_word(label),
        "$0xd690d968": 0,
        "$0x890aca98": [],
    }


def character(player, style, colour, saved_style, saved_colour, mission_style):
    active = 0x3DB5F65A
    named = [kit(saved_style), kit(saved_colour)]
    return {
        "$key": hash_word(player),
        "$0x6a7e136d": data_word(active),
        "$0x8272bc03": data_word(active),
        "$0xcabbe057": [],
        "$0x05d6ce7c": [
            look(active, [kit(style), kit(colour)]),
            look(0x13CBED55, [kit(mission_style, MISSION_STATE), kit(saved_colour)]),
            look(NAMED_SLOTS[0], named, 0xCBE62F7C),
            *(look(slot, []) for slot in NAMED_SLOTS[1:]),
        ],
    }


def appearance_sections(edited=False):
    items = (
        ((LUCIA_STYLE, 0x68146FBF), (LUCIA_COLOUR, 0xC428C925)),
        ((JASON_STYLE, 0x68146FBF), (JASON_COLOUR, 0xC428C925)),
    )
    sections = base_sections("appearance", 0x20160200, (280, 395), items)
    sections[APPEARANCE] = wrapped(APPEARANCE, {"$0x32fe6867": [
        character(LUCIA, BRAID if edited else LUCIA_STYLE, DARK if edited else LUCIA_COLOUR,
                  LUCIA_STYLE, LUCIA_COLOUR, BRAID if edited else LUCIA_STYLE),
        character(JASON, JASON_STYLE, JASON_COLOUR, JASON_STYLE, JASON_COLOUR, JASON_STYLE),
    ]})
    sections[PED] = wrapped(PED, {"$0x4e97df33": LUCIA, "$0x0834e1d0": 90})
    sections[SPAWN] = script_properties(SPAWN, {"$0xdee94c27": {"$0x72f469e2": LUCIA - (1 << 32)}})
    return sections


def fixture():
    return jsav(appearance_sections())


def oracle_digests():
    yield "lucia_long_braid", sha256(jsav(appearance_sections(edited=True))).hexdigest()
