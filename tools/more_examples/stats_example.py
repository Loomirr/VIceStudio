from hashlib import sha256

from schema import STATISTICS, base_sections, game_hash, jsav, typed, wrapped


CASH = (225, 460)
OWNERS = ("story000", "charlucia", "charjason")
BASES = (
    "sidetaskscompleted", "points", "dist", "ownednow", "found", "timescompleted",
    "lifetimemoneyearned", "moneyownednowpocket", "moneyownednow",
)
QUALIFIERS = ("", "healthmax", "tasks", "baller_base_spec")
GROUPS = (
    "$0x085ee24c", "$0x0d49085d", "$0x77096582", "$0x21b27639", "$0x456ae73c",
    "$0xa17a2c2b", "$0x40ee3695", "$0x97232209", "$0x35e4daa8",
)


def group(rows, value_kind):
    bases, quals, owners, values = zip(*rows, strict=True)
    return {
        "$0x92f37a48": typed("int_array", [BASES.index(value) for value in bases]),
        "$0x4d20ff5b": typed("int_array", [QUALIFIERS.index(value) for value in quals]),
        "$0x46be9d78": typed("int_array", owners),
        "$0x450ce2f0": typed(value_kind, values),
    }


def owner_rows(base, qualifier, values):
    return [(base, qualifier, owner, value) for owner, value in enumerate(values)]


def stats_sections(*, earned=False, decimal=False):
    sections = base_sections("statistics", 0x20160300, CASH)
    side_tasks = owner_rows("sidetaskscompleted", "", (8, 3, 5))
    distance = ("raw_decimal:5.062500", "raw_decimal:2.062500", 3.0) if decimal else (4.125, 1.125, 3.0)
    earned_tasks = (605, 305, 300) if earned else (500, 200, 300)
    earned_total = (1205, 605, 600) if earned else (1100, 500, 600)
    groups = (
        group([*side_tasks, ("points", "healthmax", 1, 50)], "int_array"),
        group(owner_rows("dist", "", distance), "float_array"),
        group([("ownednow", "baller_base_spec", 0, False)], "bool_array"),
        group([("found", "", 1, True)], "bool_array"),
        group([("timescompleted", "", 0, 2)], "char_array"),
        group([("timescompleted", "", 1, 9)], "short_array"),
        group([("timescompleted", "", 2, 12)], "int_array"),
        group([
            *owner_rows("lifetimemoneyearned", "tasks", earned_tasks),
            *owner_rows("lifetimemoneyearned", "", earned_total),
            ("moneyownednowpocket", "", 1, CASH[0]), ("moneyownednow", "", 1, CASH[0]),
            ("moneyownednowpocket", "", 2, CASH[1]), ("moneyownednow", "", 2, CASH[1]),
        ], "int64_array"),
        group([("timescompleted", "", 0, 9007199254740993)], "int64_array"),
    )
    sections[STATISTICS] = wrapped(STATISTICS, {
        "$0x50983a95": [game_hash(name) for name in BASES],
        "$0x592f1d24": [game_hash(name) for name in QUALIFIERS],
        "$0xe93457ea": [game_hash(name) for name in OWNERS],
        **dict(zip(GROUPS, groups, strict=True)),
    })
    return sections


def fixture():
    return jsav(stats_sections())


def oracle_digests():
    yield "earnings", sha256(jsav(stats_sections(earned=True))).hexdigest()
    yield "decimal", sha256(jsav(stats_sections(decimal=True), ("5.062500", "2.062500"))).hexdigest()
