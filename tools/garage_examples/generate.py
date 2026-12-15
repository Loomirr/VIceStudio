"""Generate independently authored practice garages for the VIce JSAV reader."""

import argparse
from dataclasses import dataclass, replace
from hashlib import sha256
import json
from pathlib import Path
import struct
import sys
import zlib


TOOLS = Path(__file__).resolve().parents[1]
sys.dont_write_bytecode = True
sys.path.insert(0, str(TOOLS / "fixtures_native"))
from generate import (  # noqa: E402
    COLUMN_KEYS, INVENTORY, LEDGER, LIST_KEYS, SAMPLE_MARKER, STATISTICS,
    game_hash, serialize, typed,
)


DISCOVERY = 0xDBF71C51
VEHICLES = 0x7E56D644
CAR_COLUMNS = COLUMN_KEYS + (
    "$0x3ac987de", "$0xc63eb2eb", "$0x851442d9", "$0xb3d46c50",
    "$0xa5a2cfed", "$0xd65b1f97", "$0x28ce0fff", "$0xfb1eff6a",
    "$0xb4ca9f4d", "$0xa0481ea1", "$0xcba9e511", "$0x953769aa", "$0x6a775761",
)


@dataclass(frozen=True)
class Vehicle:
    name: str
    inventory_item: int
    plate: bytes
    paint: str
    finish: str


@dataclass(frozen=True)
class ExpectedEdit:
    plate: bytes | None = None
    words: tuple[int, ...] = ()
    receipt: tuple[int, str] | None = None


# These item IDs occur in the native story inventory table. Model hashes
# are derived below from their names. Plates and paint combinations are authored.
CHAVOS = Vehicle("chavosxs", 0x87A27C3B, b"VC2  146", "alpine_white", "gloss")
TULIP = Vehicle("tulip", 0xFF93B502, b"TL7  382", "amber_orange", "gloss_smooth")
BALLER = Vehicle("baller2", 0x689E38FB, b"BA6  473", "black_steel", "gloss")

# Game-written inventory confirms these property and container item pairs all
# use the same regular container slot and garage bay item, with one spot each.
GARAGE_PROPERTIES = (
    (0x03A8C82A, 0x1FAE1F1C),
    (0xD11302F8, 0x7B8B2CCA),
    (0x3CE76600, 0xEAAF1456),
)
CONTAINER_SLOT = 0x8D67A626
BAY_ITEM = 0xB614395B
TRACKER_WORD = game_hash("integrated_tracker")
TRACKER_ITEM = game_hash("vehiclemod_integrated_tracker")


def scoped(section, fields):
    return {"$0x7a47cb05": {f"$0x{section:08x}": fields}}


def packed_words(vehicle):
    paint = [game_hash(f"cmn_paint{channel}_{role}_{suffix}")
             for channel in range(1, 4)
             for role, suffix in (("colour", vehicle.paint), ("specular", vehicle.paint),
                                  ("type", vehicle.finish))]
    panes = [game_hash(f"cmn_window_tint{channel}_black_{shade:02}")
             for channel, shade in ((2, 5), (3, 10), (1, 0))]
    # The editor recognizes this pair along with the three tint channels.
    return [*paint, *panes, 0x951D9C0C, 0x3D6B5B2B]


def vehicle_record(vehicle, key, serial, words):
    packed_parts = struct.pack(f"<{len(words)}I", *words)
    plate_tlv = struct.pack("<III8s", 7, len(vehicle.plate), 0, vehicle.plate)
    end_tlv = struct.pack("<III", 0xFFFFFFFF, 2, 0)
    record_size = 42 + len(packed_parts) + len(plate_tlv) + len(end_tlv)
    header = struct.pack("<6IH4I", record_size, 0, 10, 1,
                         game_hash(f"{vehicle.name}_base_spec"), game_hash(vehicle.name),
                         serial & 0xFFFF, 1, len(packed_parts) + 4, 0, len(words))
    record = header + packed_parts + plate_tlv + end_tlv
    return {"$0x1b60404d": key, "$0x68c27e33": 1, "$0x5405a4f4": zlib.crc32(record),
            "$0x08ccb621": typed(list(record), "char_array")}


def basic_item(guid, parent, item, slot, quantity=1):
    return (guid, parent, item, slot, quantity, False)


def inventory(owner, cash, cars, expected):
    prefix = (0x47260101 + owner) << 32
    player, wallet, ammo, storage = range(prefix + 1, prefix + 5)
    main = [basic_item(player, player, game_hash("sp_player"), 0),
            basic_item(wallet, player, game_hash("currency_cash"),
                       game_hash("slotid_currency_cash_20000"), cash),
            basic_item(ammo, player, game_hash("ammo_pistol"), 0, 17 + owner)]
    parked, records = [], []
    if owner == 0:
        main.append(basic_item(storage, player, game_hash("property_storage"), game_hash("slotid_property_storage")))
        for index, (property_item, container_item) in enumerate(GARAGE_PROPERTIES):
            property_id, container, bay = range(prefix + 10 + index * 3, prefix + 13 + index * 3)
            main.extend((
                basic_item(property_id, storage, property_item, game_hash("slotid_property")),
                basic_item(container, property_id, container_item, CONTAINER_SLOT),
                basic_item(bay, container, BAY_ITEM, game_hash("slotid_garage")),
            ))
            if index >= len(cars):
                continue
            car = cars[index]
            guid, key, serial = prefix + 50 + index, 0x16CE7001 + index, 0x517A2101 + index
            slot = game_hash("slotid_vehicle_0")
            parked.append(basic_item(guid, bay, car.inventory_item, slot) +
                          (0, slot, serial, 0, 0, key, 32, 0, property_item, 0,
                           game_hash(f"{car.name}_base_spec"), True, 0))
            words = packed_words(car)
            if car == BALLER:
                words.append(TRACKER_WORD)
                main.append(basic_item(prefix + 80, guid, TRACKER_ITEM,
                                       game_hash(f"slotid_vmod_{car.name}_base_tracker")))
            if index == 0:
                words.extend(expected.words)
                if expected.plate is not None:
                    car = replace(car, plate=expected.plate)
            records.append(vehicle_record(car, key, serial, words))
    added_receipt_index = len(main)
    if expected.receipt is not None:
        item, mount = expected.receipt
        main.append(basic_item(prefix + 1051, prefix + 50, item,
                               game_hash(f"slotid_vmod_chavosxs_base_{mount}")))
    tables = (main, parked, [], [], [])
    original_tables = (main[:added_receipt_index], *tables[1:])
    parents = list(dict.fromkeys(row[1] for table in original_tables for row in table))
    registry = [16 * index + table_id for table_id, table in enumerate(original_tables, 1)
                for index in range(len(table))]
    if expected.receipt is not None:
        parents.append(prefix + 50)
        registry.append(16 * added_receipt_index + 1)
    sections = {}
    for table_id, (name, table) in enumerate(zip(LIST_KEYS, tables, strict=True)):
        schema = CAR_COLUMNS if table_id == 1 else COLUMN_KEYS
        columns = {field: [] for field in schema}
        for row in table:
            row = (row[0], parents.index(row[1]), *row[2:])
            for field, value in zip(schema, row, strict=True):
                columns[field].append(value)
        sections[name] = {
            field: values if field in (COLUMN_KEYS[-1], CAR_COLUMNS[-2])
            else typed(values, "int64_array" if field == COLUMN_KEYS[0] else "int_array")
            for field, values in columns.items()
        }
    sections.update({"$0x3e226822": 0xC0000002 + owner,
                     "$0xd558e4da": typed(parents, "int64_array"),
                     "$0xabb1e011": typed(registry)})
    return sections, records


def make_slot(name, cars, expected=ExpectedEdit()):
    cash = (358, 941)
    player, records = inventory(0, cash[0], cars, expected)
    other, _ = inventory(1, cash[1], (), ExpectedEdit())
    statistics = {
        "$0x50983a95": [game_hash(name) for name in ("moneyownednowpocket", "moneyownednow", "ownednow")],
        "$0x592f1d24": [0, game_hash("baller2_base_spec")],
        "$0xe93457ea": [game_hash(name) for name in ("story000", "charlucia", "charjason")],
        "$0x77096582": {
            "$0x92f37a48": typed([2]),
            "$0x4d20ff5b": typed([1]),
            "$0x46be9d78": typed([0]),
            "$0x450ce2f0": [BALLER in cars],
        },
        "$0x97232209": {
            "$0x92f37a48": typed([0, 1, 0, 1]),
            "$0x4d20ff5b": typed([0, 0, 0, 0]),
            "$0x46be9d78": typed([1, 1, 2, 2]),
            "$0x450ce2f0": typed([cash[0], cash[0] + 3500, cash[1], cash[1] + 6500], "int64_array"),
        },
    }
    discovery = [{"$0x53786a88": 3,
                  "$0x872289a1": typed([game_hash("baller2")]),
                  "$0x4b621302": typed([1])}]
    return serialize({
        INVENTORY: scoped(INVENTORY, {"$0x789bdd41": [player, other]}),
        VEHICLES: scoped(VEHICLES, {"$0x74b31be3": records}),
        STATISTICS: scoped(STATISTICS, statistics),
        LEDGER: {"$0x24d043f2": {"$0x6296c122": {"$0x45a134ec": {}}}},
        DISCOVERY: scoped(DISCOVERY, {"$0x1b02caf4": discovery}),
        SAMPLE_MARKER: {"synthetic": "VIce practice garage", "sample": name},
    })


def edit_digests():
    livery = 0x13AE22DB
    expectations = {
        "plate": ExpectedEdit(plate=b"VI   321"),
        "turbo": ExpectedEdit(words=(0x03B0DBD7,), receipt=(0xD543D54B, "induction")),
        "transmission": ExpectedEdit(words=(0x20D4DD0A,), receipt=(0xD82793DF, "transmission")),
        "nitrous": ExpectedEdit(words=(0x587B20F4,), receipt=(0x0E238755, "boost")),
        "livery": ExpectedEdit(words=(livery,)),
        "livery_single_bar": ExpectedEdit(words=(livery, 0x3CDA748B), receipt=(0x3310761C, "bumper_f")),
        "livery_double_bar": ExpectedEdit(words=(livery, 0x67DDE3D2), receipt=(0xDDC789ED, "bumper_f")),
    }
    return {key: sha256(make_slot("garage-story", (CHAVOS, TULIP), expectation)).hexdigest()
            for key, expectation in expectations.items()}


def main():
    default_output = TOOLS.parent / "target" / "independent-garage-examples"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path, default=default_output, nargs="?")
    args = parser.parse_args()
    args.output_directory.mkdir(parents=True, exist_ok=True)
    for name, cars in [("garage-story", (CHAVOS, TULIP)), ("garage-full", (CHAVOS, TULIP, BALLER))]:
        (args.output_directory / f"{name}.jsav").write_bytes(make_slot(name, cars))
    manifest = json.dumps(edit_digests(), indent=2) + "\n"
    (args.output_directory / "garage-edit-digests.json").write_text(manifest, encoding="ascii", newline="\n")


if __name__ == "__main__":
    main()
