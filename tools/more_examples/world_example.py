from datetime import UTC, datetime

from schema import base_sections, hash_word, jsav, script_properties, wrapped


SIMPLE = 0x765FB4E3
PERSIST = 0x5399D3F4
SPAWN = 0xEC2A7CE9
PED = 0xE528FE31
APPEARANCE = 0x9653B39D
TIME = datetime(2026, 5, 17, 13, 24, 38, tzinfo=UTC)
JASON, LUCIA = 0x072B3FF4, 0xD058819F


def clock():
    return {
        "$0x9ebbbabf": TIME.year, "$0xbb64a995": TIME.month - 1, "$0xdbcb068b": TIME.day,
        "$0xc8893d05": TIME.hour, "$0xfb8c5018": TIME.minute, "$0xae65d6cb": TIME.second,
    }


def armour(player, values):
    return {
        "$key": hash_word(player),
        "$0x5e8a4ee1": [{"$0x45b925e3": carried, "$0x9f8e2fa0": limit} for carried, limit in values],
    }


def fixture():
    sections = base_sections("world", 0x20160400, (205, 385))
    sections[SIMPLE] = wrapped(SIMPLE, clock())
    sections[PERSIST] = wrapped(PERSIST, clock())
    sections[SPAWN] = script_properties(SPAWN, {
        "$0xdee94c27": {"$0x98775f68": int(TIME.timestamp()), "$0x72f469e2": JASON},
    })
    sections[PED] = wrapped(PED, {"$0x0834e1d0": 89.5, "$0x4e97df33": JASON})
    sections[APPEARANCE] = wrapped(APPEARANCE, {"$0x32fe6867": [
        armour(JASON, ((4, 10), (0, 0))), armour(LUCIA, ((7, 15), (9, 6))),
    ]})
    return jsav(sections)


def oracle_digests():
    return ()
