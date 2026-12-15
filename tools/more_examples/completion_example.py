from schema import base_sections, data_word, game_hash, jsav, script_properties, typed, wrapped


TRACKERS = 0x3000010D
UNLOCKS = 0x6DF5D2CF
RADIO = 0x1ED95B5E
CONTACTS = 0x96F1A1C3
CONTACT_INDEX = 0xE576E2F2
SOCIAL = 0x557E6AEF
STORY_ACCESS = 0xCA39875F
TALK_STATION = 0xA7E557A1
LUCIA_SIM, JASON_SIM = 0x1786051B, 0x87435872
# Numeric unlock/tracker pairs from the VIce cheat catalogue contract.
CHEATS = (
    (0x7F287FC1, 0x93C167E8), (0x1DBF68A3, 0x731194DA), (0x008ED056, 0xEB403CEB),
    (0xB4D6E48E, 0x6EA8045F), (0x5469BC9C, 0x0C7D4AE2), (0xC8EBD173, 0x1C461386),
    (0x19129EC4, 0x91A70A6B), (0x469E81EC, 0xE29BC6D2), (0xAA4633E9, 0x33AC72C7),
    (0xD0A22D4C, 0x9A79A2B4), (0xFDE0F9EE, 0x25F5CA4F), (0x9DEE5781, 0x69EA7515),
    (0x3ADB11E6, 0xAB40EBC9), (0x813BB5B8, 0x45114A22), (0x6F326B08, 0xE7FB8D9D),
    (0x65F55E03, 0xB47E7A74), (0x92817186, 0x3AD12871), (0x64957D65, 0x4D256389),
    (0xF57F51BF, 0x2185857E), (0x6C8E9CD4, 0x7251A43B), (0x56BB6E7C, 0x357874B7),
    (0x1E0527B4, 0x9B29A915), (0x8D026B8A, 0x03ACE5ED), (0x139E9B12, 0xF01756A3),
    (0xB92C5887, 0xD40C07AA), (0xF0623E2A, 0x69D73F42), (0x2891BFCC, 0xFB6C7959),
    (0xAFBB1143, 0x73049A44), (0x17F89863, 0x95E3FACA), (0xD6B40416, 0x81B4C218),
    (0x298F1645, 0xCC6427BC), (0x04D370A8, 0xCE2B3393), (0x2429A411, 0xCCDA9645),
    (0x9CD9EBEF, 0xA976680F), (0x474DB6D9, 0x869E9AA8), (0x26404EC9, 0x71D02E27),
    (0xE13DE1D8, 0x5D5DC42E), (0x6A5DE5C5, 0xFBD6B7FE), (0xA7AD0FDA, 0xD67C8051),
    (0xC6D9590B, 0x6CA2E622), (0xBB1B89C4, 0xC2737D73), (0x0E0AC767, 0xE9902A97),
    (0x2F1E4968, 0x9896D0E2), (0xE117791C, 0xD7C77713), (0xD5998D92, 0x6AE016A0),
    (0x9B194B6F, 0x676BE3FA), (0xD32171B5, 0x95F34935), (0xA43F93F2, 0xC77C2C46),
    (0xB5FE376F, 0xB0F97F25), (0x7EC5C8FF, 0x9F3BDBAA), (0x90676C42, 0x8194A05C),
    (0x5B080184, 0x7F9C9C6C), (0x6CD2A519, 0x6683EA3B), (0x8053CBF3, 0x5428C585),
    (0x91E96F1E, 0x1BB8D4BE), (0x5B9E0288, 0x38D30EDA), (0xBB75EDDF, 0x54A75AA0),
    (0xA8D04890, 0x5AE6671E), (0xBB7EEDED, 0x303291B7), (0x853F816F, 0x4664BE1B),
    (0x980126F2, 0xFE29ADB2), (0xF1BBDA66, 0x0BFC4957),
)
ACTIVITIES = (
    0x016D229F, 0x2E3041C2, 0xCC1652C7, 0xEE48EBC0, 0x7EFB3C56, 0x00FD99BF, 0xF02A9431, 0xEEDFADAF,
    0x11158C72, 0xF11C2F33, 0xA6FC9164, 0xC74BE3E7, 0xC52E4FBE, 0xC1C5AE31, 0xCE7D6D3E, 0x7A771ECC,
    0x7877AD26, 0x9A77AD5E, 0x47094AF7, 0xFC2EDB2C, 0xA16902B2, 0xC24A963E, 0x31DA7953, 0x490134E2,
    0xF27F1787, 0xE70C60AC, 0xDAC773B8, 0x644A2F68, 0x062FF891, 0x42CF9475, 0xD92CA95E, 0xC6558264,
)


def tracker(identifier):
    return {
        "$type": "0x209f39e2", "$0xb96168ee": data_word(identifier), "$0x5b6d61b8": False,
        "$0xb7440b46": {"$type": "0x209f39e2"},
    }


def radio_row(station, track):
    return {"$0x3a1b32bb": data_word(station), "$0x30712217": data_word(track), "$0xfc48fc80": False}


def contact(identifier, targets):
    return {"$0xd9cd190c": identifier, "$0x6c35465f": [data_word(sim) for sim in targets], "$0x26ca8c5c": False}


def fixture():
    sections = base_sections("completion", 0x20160500, (145, 300))
    sections[TRACKERS] = wrapped(TRACKERS, {"$0x0d01aa6b": [{
        "$0xe3232852": data_word(0xD6D53427),
        "$0x272d68ad": [tracker(identifier) for _, identifier in CHEATS],
    }]})
    unlock_ids = [*(identifier for identifier, _ in CHEATS), STORY_ACCESS, *ACTIVITIES]
    sections[UNLOCKS] = wrapped(UNLOCKS, {
        "$0xc17a88eb": typed("int_array", unlock_ids), "$0xd681b464": typed("char_array", [4] * len(unlock_ids)),
    })
    sections[RADIO] = script_properties(RADIO, {"$0xbc15b440": [
        radio_row(game_hash("practice_music_station"), game_hash("practice_music_track")),
        radio_row(TALK_STATION, game_hash("practice_talk_segment")),
    ]})
    sections[CONTACTS] = script_properties(CONTACTS, {
        "$0x3c6eac0e": [contact(0x6F1BAC7B, ()), contact(0x3389FAE9, (LUCIA_SIM, JASON_SIM))],
        "$0x30aa3b16": [{"$0xdba48883": data_word(sim)} for sim in (LUCIA_SIM, JASON_SIM)],
    })
    sections[CONTACT_INDEX] = wrapped(CONTACT_INDEX, {"$0xb75e2e50": []})
    sections[SOCIAL] = script_properties(SOCIAL, {
        "$0x480afae2": [{"$0x08a36043": data_word(0x5F5EEB7E), "$0x56350faf": 0}],
    })
    return jsav(sections)


def oracle_digests():
    return ()
