# Credits

## VIce Studio 0.17 development

Thanks to [Save Garage by NotHGM](https://github.com/NotHGM/save-garage), [Kerosene](https://kerosene.gg/) by ACDevkit and contributors, LeonidaPedia and the researchers credited below. The [notice](NOTICE), [additional terms](notices/Save-Garage/NOTICE), [GPLv3](LICENSE) and [Kerosene MIT notice](notices/Kerosene/LICENSE.txt) remain in place.

### Xbox cloud saves

VIce's Xbox cloud download and send (`src/xbox_cloud.rs`, `src/xbox_cloud_broker.rs` and the two scripts in `assets/xbox-cloud`) are adapted from Save Garage's `engine/xbox_cloud`, written by [LotteWS](https://github.com/LotteWS) for [Save Garage by NotHGM](https://github.com/NotHGM/save-garage) ([#120](https://github.com/NotHGM/save-garage/pull/120)) under the GPL v3. That includes the broker that signs requests with the Xbox app's own sign-in, the Connected Storage calls, the cloud lock handling, and the backup, workspace and send layout. VIce writes the same folder layout, so a download works in either app.

### Weapon components and saved kits

VIce uses native component definitions, fitted parts, shop entries and slot names to label weapon parts and identify kit roles. Some display names are inferred. The editor checks the selected weapon and its saved kit again before applying a finish. Remaining inherited weapon models and extra recipes are still covered by the credits above.

### Garage locations and parked vehicles

VIce matches native property links, location descriptions and saved bay types against the selected inventory. It checks the actual parking spot again before writing. La Perle Garage and Salton Garage (SS50) are location descriptions. The previous aliases could not be linked to these exact property records. The parked vehicle lookup derives model and item IDs from 327 native base names, a police handling alias and a train carriage identifier corroborated by the GTAZone published Train catalogue.

### Weapon labels

Native component groups and model identifiers supply 900 technical part names. Existing shop labels take priority. The inventory displays 209 additional slot names alongside 99 fitted headings used by the picker. Save Garage research informed some naming hypotheses. The component roster, role decisions, two remaining literal labels and compatibility rules still require attribution.

### Armory materials

VIce matches game profile and kit membership with [Kerosene’s fitted component catalogue by ACDevkit and contributors](https://github.com/ACDevkit/Kerosene/blob/b18f3ea9ec5c04229f85cdc3e94469a6f2aa81f3/src/weapon_mods_catalog.inc). See the [Kerosene license](notices/Kerosene/LICENSE.txt). The catalogue also supplies component and slot names used elsewhere in the Armory.

The 96 choices in `native-materials.json` include 95 exact catalogue matches and one fitted Wood variant observed in a story save. Its name comes from the same item in another kit. VIce groups the parts by native component type and gives each slot a short display name. These are editor labels. In-game appearance may vary.

VIce uses game profiles, shop records and fitted parts to build weapons and spares. Save Garage remains credited for the earlier inventory format research and comparison baseline.

### Owned weapon switches

`native-switches.json` combines Kerosene fitted parts, game profiles, observed inventory relationships and the LeonidaPedia menu index. VIce checks model, kit and part identifiers, including standard numbered part families. A kit’s slot can be inferred from its model. The editor requires two distinct items on the same weapon and checks shared locker flags for named kits. The switch changes only two equipped flags.

Save Garage’s item-name research informed the naming investigation. Earlier switch behavior is the comparison baseline. VIce now checks discovery and builds the selected weapon from native data.

### Costume browser

- `costume-picker-choices.tsv` contains 4,072 profiles from game variations, item bundles and shop data, plus 12 experimental Lucia combinations. VIce pairs five pieces of a caped costume with compatible gloves and boots. These fitted combinations support manual layer order. Their appearance in game still needs testing.
- `costume-picker-titles.tsv` keeps game text keys for each caption. Some captions require an explicit choice. `costume-picker-labels.json` contains descriptions of fitted pieces. These labels don’t establish mission unlock timing.
- The Mascot shortcut looks for Jason’s complete five-piece kit in game order. The separate story browser reads 487 profiles from `outfit-story.tsv`. Its game data and research credits still apply.
- VIce generates the costume picker without reading personal saves, old menu tables or the previous generated files. The 49 former presets and the retired mission tables remain historical references for comparing edit results.

### Wardrobe catalogue

VIce identifies Lucia’s Bathrobe as a complete saved outfit from the LeonidaPedia shop catalogue and the game’s recorded outfit appearance. The clothing editor keeps it protected. Save Garage remains credited for 722 wardrobe decisions and the other material identified in these credits.

### NPC decorations

VIce reads item and state decorations directly from wardrobe appearance records. Thanks to the SixNG reader authors and contributors for their work on game data, including cloth, palettes and material definitions. The VIce parser preserves repeated fields and the original order of unaffected layers. A decoration is distinct from the garment’s fabric, tint and model.

### Garage configurations and registration

VIce derives 53 registration equipment positions from typed game inventory items and mounts across 444 expanded garage plans. In 54 custom builds, 7,415 ordered part positions come from game configurations. The retained part choices, omissions, additions, moves, vehicle eligibility, child selection, placement, and unresolved labels remain credited to Save Garage.

The Enforcer Coquette, Valiant Tempesta, and Police '19 Buffalo slicktop use complete factory part vectors from game configurations and retain their paint-source names. Valiant Tempesta uses the previously credited Police Tempesta attachment order. The slicktop label retains the editor alias and uses the native configuration index. The three custom emergency builds, shared attachment order, and remaining selection and placement choices remain credited to Save Garage. The existing vehicle research and notice credits continue to apply.

### Stock vehicles and garage parking

VIce builds 149 factory stock choices from GTA VI vehicle configurations, the story inventory and English game text, using LeonidaPedia’s vehicle discovery and shop exports to select priced, discoverable cars. The compact catalogue links each model to its existing native specification and title. Add and Replace ask for a cargo choice using the game’s trunk templates. [LeonidaPedia game data](https://leonidapedia.wiki/downloads/game-data)

Garage property and container links come from game records checked against local save observations. The property research used map filename clues from NotHGM’s GTA 6 hash database. Garage captions use Xbox English and game script or catalogue bindings where available. Eight shop captions use price and locality matches corroborated by GTADb, The Games Wiki, Leonidaguide, Informant and GTA 6 Player Tools. Other captions describe the recovered property keys. [NotHGM hash database](https://github.com/NotHGM/gta6-hash-database/tree/f58d10098c6dab3f8de94d867db4d8accb24abb0) · [GTADb](https://gtadb.io/gta-6/properties/class/garage) · [The Games Wiki](https://thegameswiki.com/gta6/wiki/garages) · [Leonidaguide](https://leonidaguide.gg/en/map/poi/property-gellhorn-02/) · [Informant](https://map.informant.gg/places/store-n-bolt) · [GTA 6 Player Tools](https://gta6playertools.com/locations/garages)

[GTACulture](https://gtaculture.com/map/safehouses-garages), [GTA Base](https://www.gtabase.com/gta-6/properties) and [GTA 6 Smash](https://gta6smash.com/map/garages/) informed four parking capacity checks in Balsero, Salton and Stockyard. Both Salton rewards have the same capacity. Their individual names remain uncertain. VIce also checks the bay stored in the save.

[Save Garage](https://github.com/NotHGM/save-garage) is credited for the earlier garage implementation and placement research. The new location reader retires the previous 17-property list, three fallback capacities and two title overrides. [Original terms](notices/Save-Garage/NOTICE)


## Earlier versions

Release and research notes mentioned in this archive were local working documents. The entries below preserve the findings and contributor credits.

<details>
<summary>VIce Studio 0.16 credits</summary>

<details>
<summary>VIce Studio 0.16.120–0.16.128</summary>

### VIce Studio 0.16.128 · Contact picker

The phone picker uses 368 game IDs and the native names, roles and aliases credited below. VIce uses observed handset lists when available, plus the separately inferred story route described below. Choose the recipients and review the directory entry before adding a contact. A name in the catalog does not guarantee a working call. Prior editor choices are kept outside the app for comparison.

### VIce Studio 0.16.127 · Phone contacts

VIce uses game calls and conversations to infer Lucia as Nate's handset. Five other single-recipient routes agree with observations. The registry entry for Nate comes from a modified save. His handset remains an inference. Save Garage still supplies the menu selection, 13 phone assignments and 13 registration choices.

### VIce Studio 0.16.126 · Emergency vehicle parts

The Police Lowline and Police Tempesta now use 248 parts in the order recorded by the game for those models. The custom changes, inventory placements and menu selections remain credited to Save Garage. The Police Buffalo keeps its previous parts list.

### VIce Studio 0.16.125 · Registered clothing variations

One helmet and two hazmat suit entries now use matching player appearances, clothing records, LeonidaPedia shop metadata and Kerosene award flags. Save Garage remains credited for 723 wardrobe decisions and other inputs. These checks cover the editor grant rules. They do not establish story unlock timing.

Phone observations now cover 81 handset associations and 33 explicit registry entries from local saves and the modified Company Cars sample. The Save Garage menu selection, 14 handset choices and 13 registration rules remain credited.

### VIce Studio 0.16.124 · Named wardrobe sets

Ten more entries use garment identities and appearance requirements from game records, a local inventory comparison, LeonidaPedia shop metadata and Kerosene award flags. The application contains only the resolved catalogue fields. Save Garage remains credited for 726 wardrobe exceptions and other inputs. These editor rules do not establish when a mission unlocks clothing in the game.

### VIce Studio 0.16.123 · Personal wardrobe awards

Seven wardrobe entries now use game records for garment fit and identity, LeonidaPedia shop and wardrobe menu metadata, and the Kerosene award data credited below. The editor preserves existing paired reward protections. Other compatibility rules still use Save Garage data.

### VIce Studio 0.16.122 · Vehicle configurations

VIce rebuilds the factory portion of 47 custom vehicles from game configuration records. Each choice checks the model, specification, configuration and ordered components before applying the remaining exceptions. The selected builds, exclusions, extra parts and their placement still use credited Save Garage data.

### VIce Studio 0.16.121 · Kit IDs and shared parts

VIce checks native shop and inventory records against LeonidaPedia vehicle product tags to reserve four special kit item IDs when generating a vehicle serial. Fourteen hood and front bumper parts appear under one model in the component pack and under a second vehicle ID in the variation records. The editor recognizes these parts without expanding the installation menus. The 142 remaining recognition choices, livery exclusions and roof light exceptions still use credited Save Garage data.

### VIce Studio 0.16.120 · Factory parts and shop inventory

VIce now checks vehicle specifications, shop components, geometry and factory configurations to rebuild 21 menus and recognize 1,842 components outside the picker. The shop research also uses the LeonidaPedia snapshot and [Kerosene](notices/Kerosene/LICENSE.txt) labels described below. Save Garage still supplies eligibility decisions for 27 livery exclusions, two roof light groups and 156 components recognized across menus.

</details>

<details>
<summary>VIce Studio 0.16.100–0.16.119</summary>

### VIce Studio 0.16.119 · Vehicle inventory mounts

VIce builds mount names from native component types, story inventory items and model identifiers. The technical vocabulary also uses [Kerosene](https://kerosene.gg/) vehicle labels by ACDevkit and contributors ([MIT notice](notices/Kerosene/LICENSE.txt)), checked against game hashes. The LeonidaPedia vehicle product snapshot corroborates the global registration product and kit category. This replaces 542 stored mount numbers. The build selection, parts lists, item selection, order, offsets, equipment flags and cargo decisions still retain the earlier Save Garage attribution.

### VIce Studio 0.16.118 · Vehicle component labels

VIce groups 11,247 component IDs by 47 unambiguous native vehicle slots. Part identification is separate from fitment. VIce now builds the remaining livery and roof-light menus from game templates. The shop catalog supplies shared designs and two optional roof-light pairs. Structural parts found on a different model require review before replacement or removal. Expanded and special vehicle recipes still include credited Save Garage data.

### VIce Studio 0.16.117 · Wardrobe evidence

VIce matched three more pairs of personal awards, four mission pieces and one accessory fit using native story outfits, the LeonidaPedia shop index and the [Kerosene wardrobe index](https://kerosene.gg/research/database/wardrobe/) by ACDevkit and contributors. See the [MIT notice](notices/Kerosene/LICENSE.txt). All 4,805 garment permissions are unchanged. The remaining 743 decisions still use the credited Save Garage research.

### VIce Studio 0.16.115 · Startup sign

Loomirr designed the VIce Studio motel wordmark and neon script. The startup animation uses the original block letters, a smoothed raster rendering of the Rage Italic lettering from the logo design and Loomirr’s Cortez Hotel night capture from GTA VI. The editable artwork stays private.

### VIce Studio 0.16.111 · Matching wardrobe awards

VIce compares the game wardrobe records with LeonidaPedia shop data and the [Kerosene wardrobe index](https://kerosene.gg/research/database/wardrobe/) by ACDevkit and contributors. See the [MIT notice](notices/Kerosene/LICENSE.txt). The paired award rule covers 26 matching designs for Jason and Lucia. It preserves editor permissions and makes no claim about unlock timing. The remaining 754 decisions still use the credited Save Garage research.

### VIce Studio 0.16.110 · Shared garage options

VIce uses the [Kerosene parts list](https://github.com/ACDevkit/Kerosene/blob/main/data/vehicle_parts.txt) by ACDevkit and contributors to distinguish stock and alternate calipers in native factory records. See the [MIT notice](notices/Kerosene/LICENSE.txt). The tuner exhaust check uses the LeonidaPedia shop names and typed factory parts. The two compatibility inferences reproduce menu availability. Their behavior in the game needs testing. Earlier selection rules and remaining fitments still require attribution.

### VIce Studio 0.16.109 · Base vehicle names

VIce checks [Kerosene vehicle kit names](https://kerosene.gg/research/database/vehicle-kits/) by ACDevkit and contributors against native model and configuration records. Sixteen base names differ from the factory labels. See the [MIT notice](notices/Kerosene/LICENSE.txt). The earlier selection and equipment data still require attribution.

### VIce Studio 0.16.108 · Wardrobe and garage

The [Kerosene wardrobe research](https://kerosene.gg/research/database/wardrobe/) by ACDevkit and contributors, dated December 14, 2026, supplies shop and award evidence for VIce's comparison with game records and LeonidaPedia. See the [MIT notice](notices/Kerosene/LICENSE.txt). VIce keeps 96 personal menu items and 22 story awards separate. The earlier Save Garage rules still cover 806 exceptions and unverified decisions.

The garage uses native model, configuration and handling records to keep both upgrade menus on vehicles with separate display and configuration identities. These are editor options. Their presence does not establish a gameplay effect on a trailer.

### VIce Studio 0.16.107 · Vehicle options

VIce now derives the full aerial selection, two additional livery menus and seven more saved part identifiers from vehicle packs, variation groups, rendering records and the credited LeonidaPedia shop data. Earlier Save Garage compatibility choices remain for unresolved vehicles and parts. No selection or ordering has changed.

### VIce Studio 0.16.106 · Story clothing

VIce checks paired clothing records against game outfit variations, wardrobe entries and item slots. Fourteen earlier protection decisions now use that evidence. The other 924 compatibility decisions still use the credited Save Garage research. The rules preserve existing editing behavior. They do not establish when an item unlocks in the game.

### VIce Studio 0.16.105 · Cosmetic channels

VIce now uses game profile groups, game text, native color records and observed saved channels to build its color and coating menus. The color families shown with hex codes are VIce estimates. Older channel labels and remaining appearance recipes retain the Save Garage credits below.

### VIce Studio 0.16.104 · Cosmetic palette

The appearance picker now uses native game profile groups, game text, [LeonidaPedia shop data](https://leonidapedia.wiki/downloads/game-data) and saved channel observations. Color samples come from linked game palette records. The previous 28 compatibility choices were replaced. Other appearance data and earlier references remain credited below.

### VIce Studio 0.16.103 · Cosmetic palette

VIce uses game text, [LeonidaPedia shop data](https://leonidapedia.wiki/downloads/game-data), native profile records and saved appearance observations for wrap choices. The comparison includes the previously credited Company Cars example. Save Garage remains the source of 28 compatibility choices.

### VIce Studio 0.16.102 · Wardrobe

VIce now uses game pickup records for twelve more clothing decisions. The standalone editor includes fifty clothing slot assignments from the local game index. These assignments contain no models or textures. The 938 remaining compatibility decisions still use Save Garage research.

### VIce Studio 0.16.101 · Mission search

VIce links local player variation IDs to individual scene titles using native game text and the existing [LeonidaPedia](https://leonidapedia.wiki/downloads/game-data) script and program summary snapshots. No scripts are bundled. These secondary search terms do not change the saved caption or replace the earlier Save Garage compatibility choices.

### VIce Studio 0.16.100 · Phone directory

VIce derives additional phone labels using local text, contact keys and the credited phone snapshot. Regional spellings were researched using OpenRAGE entries in the [NotHGM hash index](https://github.com/NotHGM/gta6-hash-database) at f58d10098c6dab3f8de94d867db4d8accb24abb0. A separate comparison checks the location codes. Previous Save Garage credit for the remaining assignments and action selection stays in effect.

</details>

<details>
<summary>VIce Studio 0.16.80–0.16.99</summary>

### VIce Studio 0.16.99 · Wardrobe menu evidence

VIce uses the existing pinned LeonidaPedia shop snapshot and native garment evidence to distinguish clothing listings from wardrobe-only records. The 950 remaining wardrobe decisions still carry the earlier Save Garage attribution.

### VIce Studio 0.16.98 · Special outfit profiles

VIce pairs native base layers using the wardrobe tags and registered variations. Three new pairings are VIce designs informed by compatibility research. Save Garage attribution continues for the earlier preset selection, ordering, identifiers, caption decisions, one flag and wardrobe exceptions.

### VIce Studio 0.16.97 · Vehicle kit selection

VIce uses native model and configuration keys for 223 kit titles and classifies 294 expanded entries by specification. Save Garage attribution continues for retained selections, ordering, other labels, custom assemblies and exceptions.

### VIce Studio 0.16.96 · Vehicle bases and service items

VIce matches vehicle model names to their base specifications in local game data. Additional inventory items can identify existing vehicles in the equipment viewer. Saved service items use game part types and the LeonidaPedia vehicle mod listing. The Save Garage selection, item exceptions, incomplete part lists and menu rules remain credited.

### VIce Studio 0.16.95 · Phone contact search

VIce checks in-game cast resource names against the phone directory. Seven additional search names include Gustavo Herrera and Baelux. Prior Save Garage menu selection, assignment rules and unresolved display labels remain credited.

### VIce Studio 0.16.94 · Special outfits

VIce assembles two themed combinations from native garment states, palette data and registered player appearances. The descriptive uniform caption comes from localized game text and script context. These are editor combinations. The prior Save Garage selection, IDs and remaining overrides retain their existing credits.

### VIce Studio 0.16.93 · Exterior parts and livery placements

VIce matches model bindings and shop items with factory records and sticker placements from local game data. The earlier Save Garage research notes on parts and purchases informed the comparison. Remaining menu data and notices retain their existing credits.

### VIce Studio 0.16.92 · Garage categories and shared chassis

VIce uses typed factory configurations, part groups, native vehicle specifications and the shop index to recreate 11 complete menu families. Shared train menus preserve earlier combined choices across two distinct models in each family. In-game fit across those models remains unverified. Remaining menu selection and exceptions still include credited Save Garage data.

### VIce Studio 0.16.91 · Supplemental phone observations

The local Company Cars example credits a NextGenUpdate community uploader for a modified PS5 save. Four additional handset assignments and registration states match that sample. These observations do not establish unmodified defaults. No save data is distributed. Prior Save Garage menu selection, residual rules and aliases remain credited.

### VIce Studio 0.16.90 · Independent statistics directory

VIce builds stat names and controls from game counter lists and English text, checked LeonidaPedia catalogs, pool venue and mission identifiers, and the prior feature requirements. The numeric editor limits are compatibility choices. Historical Save Garage research, selection and linked-total behavior remain credited pending the separate implementation and notice review.

### VIce Studio 0.16.89 · Statistics and model names

Statistics use native menu labels, catalog identities and typed counters with the existing LeonidaPedia references. The candidate spellings and section joins are partly inferred. The earlier selection, seven residual names and 245 featured rules still depend on Save Garage research and data.

### VIce Studio 0.16.88 · Costume and wardrobe checks

VIce checks the outfit inventory in garment order using wardrobe eligibility and story roster evidence. The wardrobe still uses Save Garage compatibility decisions. Remaining costume selection, labels and inline looks retain their existing credits.

### VIce Studio 0.16.87 · Expanded garage catalogue

VIce uses native base vehicle configurations for 71 expanded model choices and recognizes fixed plate IDs across 332 expanded factory builds. Compatibility selections, inline lists, labels and inventory overrides still use Save Garage data.

### VIce Studio 0.16.86 · Garage inventory links

VIce matched property and container IDs using inventory relationships and game text. Map-code research used unrelated game file names from [NotHGM’s GTA 6 hash database](https://github.com/NotHGM/gta6-hash-database/tree/f58d10098c6dab3f8de94d867db4d8accb24abb0). The compatible property list, labels and seven unobserved parking capacities still use Save Garage data.

### VIce Studio 0.16.85 · Stock vehicle selection

VIce chooses the base factory configuration by its colour field and configuration ID. Some vehicle eligibility, titles, parking, serial and cargo rules still use Save Garage material.

### VIce Studio 0.16.84 · Vehicle choices and story contacts

Wheel ordering now follows factory stock, model specifications and VIce’s picker preferences. Phone assignments use additional local observations. Some menu selections, slot assignments and contact aliases still use Save Garage data.

### VIce Studio 0.16.83 · Vehicle handling and saved parts

The garage uses model handling and configuration data, shop records and native variation groups to identify compatible menu proposals. Some selection rules, fitments and exceptions still include Save Garage material.

### VIce Studio 0.16.82 · Factory parts and wheel grouping

Vehicle menus now use confirmed factory parts to separate shared upgrades from local options. Wheel groups follow verified component names. The remaining vehicle choices and exceptions still include Save Garage material.

### VIce Studio 0.16.81 · Outfit titles and requirements

The editor uses localized game titles and numbers repeat outfits separately for Jason and Lucia. Hair and costume armor stay in the visual layer. Some title assignments, ownership requirements and the preset selection still come from Save Garage.

### VIce Studio 0.16.80 · Finding progress counters

VIce pairs native menu labels with the ID counters seen in two story slots. The stats search includes the associated menu section. Some labels, key choices and featured editing rules still come from Save Garage. The menu reference is credited below.

</details>

<details>
<summary>VIce Studio 0.16.60–0.16.79</summary>

### VIce Studio 0.16.79 · Mission outfits and contact search

VIce reconstructs two more outfit sequences using related scenes and the order of clothing layers. The new phone search terms use the original contact identifiers and game text. The selection of presets, remaining aliases and phone registration rules still include Save Garage material.

### VIce Studio 0.16.78 · Wardrobe storefronts

The clothing browser uses store prices from the credited game shop data. VIce checks wearable identities, event stock, paired acquisition patterns and collectible links. Prior selection exceptions and remaining wardrobe decisions still use Save Garage 1.52.0 research.

### VIce Studio 0.16.77 · Vehicle assembly

VIce resolves matching factory parts from game configuration and specification records. The existing selection rules, unsupported kits, property data and inventory exceptions still rely on Save Garage 1.52.0. Earlier acknowledgements remain in effect.

### VIce Studio 0.16.76 · Activity and service vehicle names

Game counter identities, native list membership, ordered sightings and [LeonidaPedia shop data](https://leonidapedia.wiki/downloads/game-data) supplied additional vocabulary. Compatibility checks determined which earlier display variants to retain. The remaining selection and rules still rely on the research credited below.

### VIce Studio 0.16.75 · Challenge locations and vehicle search

Native stunt records, English text, vehicle specifications, the district index and [LeonidaPedia vehicle menus](https://leonidapedia.wiki/downloads/game-data) add search vocabulary. Existing statistics permissions, menu membership and unresolved text remain credited below.

### VIce Studio 0.16.74 · Special outfit records

Native player variations, game bundles and saved appearance observations supply 42 ordered garment sequences. The compatibility menu still uses Save Garage 1.52.0 selections, names, remaining presets and policy overrides. See the original credits below.

### VIce Studio 0.16.73 · Collectible story finishes

[LeonidaPedia menu data](https://leonidapedia.wiki/downloads/game-data), native game records and observed inventory relationships provide the rebuilt directory. The inventory badge cites [huoadf’s PS5 report](https://github.com/NotHGM/save-garage/pull/167). The report covers inventory visibility without the award entry. VIce console behavior still needs verification. Original research and implementation credits below remain applicable.

### VIce Studio 0.16.72 · Stat search and factory menus

The game records and [LeonidaPedia](https://leonidapedia.wiki/downloads/game-data) provide menu names, inventory references and technical statistics vocabulary. [Script metadata](https://leonidapedia.wiki/downloads/scripts-and-code) helps identify additional terms. Matching against prior spellings informed the dictionary. Supported keys, remaining vehicle compatibility rules, scoring labels and limits retain their earlier attribution.

### VIce Studio 0.16.71 · Phone directory

The contact browser uses the native story contact and English text resources. The supported edit choices retain the existing Save Garage contact policy and aliases where needed. Original gameplay observations corroborate 34 assignment rules. No private slot or account information is included.

### VIce Studio 0.16.70 · Garage component labels

Typed component, vehicle and shop records identify the paint and livery that collided with unrelated map names. The Shifter design uses a descriptive label and its original ID. The part menus still use attributed fitment rules.

### VIce Studio 0.16.69 · Save data search

VIce infers display labels from case-sensitive field hashes, shapes, subsystem terms and related records. Comparison with the former labels guided research and review of ambiguous names. The new generator uses original game data, common code vocabulary, [LeonidaPedia metadata](https://leonidapedia.wiki/downloads/scripts-and-code), [.NET](https://github.com/dotnet/runtime) reference terms and SixNG schema research. A label is a hypothesis. It grants no editing permissions. The bounds and write rules remain credited separately.

### VIce Studio 0.16.68 · Wardrobe and garage lookups

VIce resolves clothing slots and character assignments from game storefront data, original inventory observations and mesh associations. This includes 45 items sold only at the Mud Club. The storefront data comes from [LeonidaPedia](https://leonidapedia.wiki/downloads/game-data), build 1.0.2.1. Vehicle fragment tags, shop data and paired name hashes support 4,804 component labels. Prior menu rules, 78 technical names and 4,760 clothing grant rules retain the attribution below.

### VIce Studio 0.16.67 · Salon and tattoo menus

VIce matches native game wardrobe and inventory records with the [LeonidaPedia shops catalog](https://leonidapedia.wiki/downloads/game-data) for Xbox build 1.0.2.1. The game supplies item names, variant labels and menu locations. VIce derives character fit from observed game records. Thanks to [GTA6 Fashion](https://gta6fashion.com/catalogue) and [GTA6 Help](https://gta6help.com/api/clothing/appearance/) for supporting appearance research. The original Save Garage menu tables are retired.

### VIce Studio 0.16.66 · Shared garage parts

Shared car and bike wheel lists, plate designs, finishes and upgrades use game component categories and the LeonidaPedia shop listing. Model compatibility and exceptions still use the previously credited Save Garage research.

### VIce Studio 0.16.65 · Autosave recovery

VIce creates a separate GTA VI return archive using a prior backup and a fresh full download. GarlicTransfer handles the PS5 transfer.

### VIce Studio 0.16.64 · Map exploration

VIce uses the game discovery roster, English region labels and level polygons. The extra Vice City shape occurs in edited examples. Its original discovery type remains unverified. Leave covered uses polygon intersection, so results around boundaries can differ. Earlier section handling is credited below.

### VIce Studio 0.16.63 · Hair and facial appearance

Kit recognition uses wardrobe metadata, player variations, mesh names and palette families. A matching inferred hairstyle in an existing look does not prove a shop sells it. Facial options use native kit IDs and descriptive labels. Earlier editor logic remains under review.

### VIce Studio 0.16.62 · Story outfits

Player variation records, matching outfit registrations and native inventory rows supply the story outfit catalog. VIce uses scene prefixes and game text to suggest a name. 127 previous presets now suggest a different name. All prior label keys are available in the name picker. Existing support for item eligibility and special outfits still carries the research credits below.

### VIce Studio 0.16.61 · Discovery and salon

Discovery page membership comes from game study lists. The editor checks them against English game text, inventory keys and observations from two local saves. Four unverified legacy entries are still available by request and add no checklist credit. Purchased scalp styles use wardrobe inventory and drawable checks. The extra dyes match the inventory roster but lack confirmed shop availability for that character. The separate hairstyle and face labels still rely on earlier work.

Save data labels are generated by matching candidate names to observed field hashes. The vocabulary was informed by the older Save Garage labels. The domain limits, counter logic and earlier research credits remain under review.

### VIce Studio 0.16.60 · Practice saves and catalog sources

The [practice saves](fixtures/README.md) now come from local generators. VIce reads the 923 fixed plate identifiers from game component relationships, including indirect plate references. Card pickup and item associations come from the local story archive. The English card text and location names come from the game dictionaries. [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) supplies the card set and shop group references. Local region records confirm the locations. Two store keys were checked against game names indexed in the [community hash database](https://github.com/NotHGM/gta6-hash-database). The counter logic and eligibility for editing remain subject to the earlier research credits.

The scalp dye catalog uses native wardrobe records and hash checks. Color names and fit evidence use game text, [GTA6 Fashion](https://gta6fashion.com/) and GameMapa. Unconfirmed shades use readable forms of the archive names. The broader style and shop tables still use earlier data.

The activity menu, story cheat inputs and vehicle discovery pages use the local story records and English game text. Vehicle discovery counters were compared with two local saves. The 931 alternate vehicle configurations use ordered component records from the game. They still rely on the existing garage for parking and inventory rules. The salon picker uses character-specific appearance records and keeps the existing kit labels where available.

</details>

<details>
<summary>VIce Studio 0.16.41–0.16.59</summary>

### VIce Studio 0.16.59 · Local catalog rebuild

The character picker, four Lucia shortcuts, Dook and Kodak layers, NPC wardrobe, model matches and wearing states now use a local Xbox 1.0.2.1 archive index and VIce’s save observations. SixNG reads the model variations. The character names associated with archive keys are hash checked. The separate [GTA VI Explorer](https://six.mics.dev/clothes/outfits) streetwear descriptions and palette samples remain credited below. A matching model family is a search aid. It cannot establish ownership or appearance in game.

The vehicle shop lookup uses the cached [LeonidaPedia vehicle catalog](https://leonidapedia.wiki/catalog/vehicle-mods/) with archive checks on item IDs and component pairings. Color and finish bindings were verified against the game component lists for each channel. The separate model fitment data still uses earlier research. The Kenton and stunt tables were regenerated from [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) with county assignments from [PowerPyx](https://www.powerpyx.com/). The wallet example comes from a new synthetic generator. Earlier version notes below describe the historical sources. Other material still uses the upstream sources and terms credited here.


### VIce Studio 0.16.55 · Offline appearance checks

VIce’s built-in lookups contain sorted 128-bit fingerprints made from numerical texture IDs independently checked against Xbox 1.0.2.1. The second list records additional identifiers referenced by the story archive. Neither list contains texture images, paths, player records or game archive content. The stolen accessory editor pairs the character’s script inventory with the matching appearance cache in the open save.

### VIce Studio 0.16.53 · Local texture checks

The read-only Rust indexer uses format research from [ttpf-viewer’s Xbox notes](https://github.com/paryzius/ttpf-viewer/blob/main/docs/xbox.md) and [shared texture format](https://github.com/paryzius/ttpf-viewer/blob/main/docs/shared.md). Field names were checked against the [NotHGM hash database](https://github.com/NotHGM/gta6-hash-database/blob/66a512b7943ac226c3d1a6764b65f2f2eeac1410/data/save/json_keys.tsv). The game files stay on the player’s machine.

### VIce Studio 0.16.46 · NPC readback

The shared item table matches the game IDs from [NotHGM’s NPC piece index](https://github.com/NotHGM/save-garage/blob/v1.60.0/engine/npcpiecedata.py) against VIce’s player inventory data and the game item index. Only IDs and wearer names are included. © 2026 NotHGM, [GPLv3](LICENSE) with [NOTICE](NOTICE). [Support the research](https://savegarage.dev/support).

VIce compared its original game IDs against the [v1.60.0 item index](https://github.com/NotHGM/save-garage/blob/v1.60.0/engine/gamewardrobeitems.py), [character appearance research](https://github.com/NotHGM/save-garage/blob/v1.60.0/engine/charlooks.py) and [reported PS5 behavior](https://github.com/NotHGM/save-garage/issues/312). Thanks to NotHGM and the community testers. The empty-row experiment and save readback are local Rust implementations. No new render assets were imported.

### VIce Studio 0.16.45 · Closet matches

VIce matched garment model names, fit and slot against its existing player items. The local lookup table uses game facts from NotHGM’s [NPC piece index](https://github.com/NotHGM/save-garage/blob/75fc819a1835f741d8160f9084acf416edb48a61/engine/npcpiecedata.py), [garment families](https://github.com/NotHGM/save-garage/blob/v1.55.0/engine/garmentfamilies.py) and [wardrobe index](https://github.com/NotHGM/save-garage/blob/v1.55.0/engine/gamewardrobeitems.py). © 2026 NotHGM, [GPLv3](LICENSE) with [NOTICE](NOTICE). [Support the research](https://savegarage.dev/support). The inventory synchronization and Sovereign experiment are VIce’s own Rust implementations. The model matches do not establish in-game appearance or persistence.

### VIce Studio 0.16.44 · Jason’s current necklace

The experimental pendant uses one game render record for kit 958612ae from [NotHGM’s character cache research](https://github.com/NotHGM/save-garage/blob/4232e85db6fc4a2ecd35e8611f61f68902dd7c8b/engine/charlookscache.py) (verified Git blob cbc4a5835528f7999c25622b31092410cdf4dc9f). The [community save comparisons](https://github.com/NotHGM/save-garage/blob/4232e85db6fc4a2ecd35e8611f61f68902dd7c8b/tests/test_kodakchain_160.py) informed the worn layer and cache checks. VIce implements the edit independently in Rust. © 2026 NotHGM, [GPLv3](LICENSE) with [NOTICE](NOTICE). [Support the research](https://savegarage.dev/support).

### VIce Studio 0.16.41 · Xbox file handoff

Local Rust implementation based on the public schema and placement behavior documented in [Save Garage workspaces](https://github.com/NotHGM/save-garage/blob/4232e85db6fc4a2ecd35e8611f61f68902dd7c8b/engine/xbox_cloud/workspaces.py) and [Xbox editor handoff](https://github.com/NotHGM/save-garage/blob/4232e85db6fc4a2ecd35e8611f61f68902dd7c8b/engine/xbox_cloud/controller.py). The folder watcher and local read-back checks use the same release’s dated folder and sent.json conventions. Credit to NotHGM and LotteWS. VIce does not bundle a sign-in bridge or upload to Xbox.

</details>

<details>
<summary>VIce Studio 0.16.30–0.16.39</summary>

### VIce Studio 0.16.39 · Local PC saves and NPC inventory

The PC ZIP layout follows the [VIctory container research](https://github.com/Noamb15/gta6-ps5-to-victory/blob/main/src/victory.rs) and NotHGM's [platform notes](https://github.com/NotHGM/save-garage/blob/75fc819a1835f741d8160f9084acf416edb48a61/engine/platforms.py). The ASAV parameter source is read as data, separately from the app. The NPC inventory experiment uses the piece references below and the existing clothing inventory writer. A mapped inventory slot and a successful read-back do not establish in-game fit or menu visibility.

### VIce Studio 0.16.38 · NPC jewelry and queue status

Jewelry IDs, model names, fit and wearer associations are adapted from NotHGM’s [Save Garage NPC piece research](https://github.com/NotHGM/save-garage/blob/75fc819a1835f741d8160f9084acf416edb48a61/engine/npcpiecedata.py) (v1.60.0, GPLv3 and NOTICE). VIce matched 742 IDs to wearing states in its existing catalogs. A dash in the state column marks an optional, unverified default. The pendant’s wearer is documented. Identifying the design as “1800” is a hypothesis.

The optional queue panel reads [GarlicSaves public statistics](https://garlicsaves.com/api/v1/stats). GarlicTransfer by earthonion provides the activity format. The client and account are separate.

The [Save Garage 1.60.0 release](https://github.com/NotHGM/save-garage/releases/tag/v1.60.0) inspired the progress checklist. VIce uses its existing Rust readers and its own CSV and JSON layout.

### VIce Studio 0.16.30 · Story cast clothing

The local clothing supplement `assets/npc-cast-clothing.json` uses factual game data from [GTA VI Explorer](https://six.mics.dev/clothes/outfits). VIce supplies its own item descriptions and editor code. File SHA-256 is `8eee7fc71b4daebf43e68a8d138905f39807a3b10c04e586d1ac7eb47b4fc90e`.

| Source | Whole sets | Pieces only | Source SHA-256 |
| --- | ---: | ---: | --- |
| [Andrea](https://six.mics.dev/clothes/outfits/data/cs_andrea.json?v=d23d27b8) | 26 | 7 | `ced2b92093326226a327f973c60b72535dc59dc7a2ddd1c25fdfa25c3819a492` |
| [Andrés](https://six.mics.dev/clothes/outfits/data/cs_andres_deleon.json?v=d23d27b8) | 30 | 8 | `4f08c68e0644503e3ac7e2905881b23f458055bf30bd6ab13f36360eba810647` |
| [Cal](https://six.mics.dev/clothes/outfits/data/cs_cal.json?v=d23d27b8) | 31 | 9 | `df1f9675bd46efd7a731501434e4c9ac6aeb9077bf9f542e8ee5a090937e41ed` |
| [Camila Fuentes](https://six.mics.dev/clothes/outfits/data/cs_camila_fuentes.json?v=d23d27b8) | 17 | 2 | `4b91393e75a30981db9ef9dfb5a1edca1f54fa641ea1b1ced0decc7dc8caac9e` |
| [Dre'Quan](https://six.mics.dev/clothes/outfits/data/cs_drequan.json?v=d23d27b8) | 31 | 4 | `7ab1eb0114ef383dba9a125a70238593c14e81f4bf23ae9c39609afdf704706e` |
| [Kat](https://six.mics.dev/clothes/outfits/data/cs_kat.json?v=d23d27b8) | 5 | 10 | `4b79647c8d0b017a05dc69a3a3f75e245851c43032fbbfdbd29fc6ee860f4425` |
| [Nastydimez Baelux](https://six.mics.dev/clothes/outfits/data/cs_nastydimez_baelux.json?v=d23d27b8) | 13 | 9 | `445947d430d1080a29d1547b8996a1694bc7b0921d5a7f3c9e835fd7990e86f3` |
| [Roxy](https://six.mics.dev/clothes/outfits/data/cs_nastydimez_roxyrashad.json?v=d23d27b8) | 17 | 4 | `1d577bd55053703681189212042ce25113c278aaa6a2854ce28fc740d71b178f` |
| [Raul](https://six.mics.dev/clothes/outfits/data/cs_raul.json?v=d23d27b8) | 39 | 1 | `2a22d946df117fcac7b5577a7b3ccc48fe0d5425974c3fe85de78e33124b752f` |
| [Vicki](https://six.mics.dev/clothes/outfits/data/cs_vicki.json?v=d23d27b8) | 1 | 13 | `a744be909de839ee98a70ba4f147f40aead27a145d0d234ad283910687da58ac` |

For each reference outfit VIce preserves ordered records whose item kind is clothing (1). It uses the recorded eight-digit IDs and explicit states. Missing states default to Base. Named states use the same lowercase Jenkins hash as other wearing states. Reference numbers use a local offset of 1,000. Duplicate lists within a character are collapsed, and the existing Dook and Boobie descriptions take priority on shared IDs. Character body assignments agree with the model names. Hair, skin and character identity are excluded.

Whole sets require both an upper layer and bottoms, or a dress or swimsuit. Some sets lack footwear or depend on character-specific geometry. Category and replacement slot suggestions are inferred from model families and comparable catalogue items. Saved inventory and exact player wardrobe records take precedence. Swatches approximate material colors. PC tests check serialized data only. Console fit and persistence need testing.

</details>

</details>

<details>
<summary>VIce Studio 0.15 credits</summary>

### VIce Studio 0.15.4 · Wheel and cabin palettes

The local references for the palette are Mic Scripts’ GTA VI Explorer vehicle mods (slot names and counts) and LeonidaPedia vehicle mods (item, component and color names), credited below. VIce matched those records with existing factory and save observations. All editing logic, the Channel 06 title and the illustrative finish swatches are native Rust. Existing photo credits still apply. No new external assets were downloaded for this version.

### VIce Studio 0.15.3 · Save photos and trim sampling

The Home photos are the existing credited photography or the user's local screenshots. The sampler uses the previously credited factory builds, vehicle thumbnails, local trim observations and native Rust parser. VIce matched two more rim identifiers against the local Class Act Comet and Chrome Street Blazer records. No new downloaded art, save files or third-party editor code.

### VIce Studio 0.15.2 · Vacancy and roof paint

The Vacancy title uses native drawing commands and the existing poster font. The previews use the same credited Home photography. No new artwork or editor code was downloaded.

The 318 component and inventory pairs in `assets/garage-roof.tsv` come from [LeonidaPedia](https://leonidapedia.wiki/catalog/vehicle-mods/) category A01BCD22. The model list uses the 318-entry roof slot 1966440B in [GTA VI Explorer](https://six.mics.dev/vehicle-mods) by Mic Scripts. VIce checked both identifiers against local color stems. Color labels are descriptive and swatches approximate. See research notes (`RELEASE-0.15.2.md`).

### VIce Studio 0.15.1 · Save card photos and surface finishes

The photo editor uses the existing credited images and local user files. The surface index uses the [GTA VI Explorer](https://six.mics.dev/vehicle-mods) vehicle slot identifiers, labels and model associations credited below, together with the existing factory vehicle records. VIce matched the technical names to the slot and packed component IDs independently. The material names are descriptive. No new game assets or editor code were downloaded.

### VIce Studio 0.15.0 · Vehicle lighting

[LeonidaPedia](https://leonidapedia.wiki/catalog/vehicle-mods/) supplied 76 pairs of headlight component and inventory IDs and 32 game labels in category C9FAD96F. [GTA VI Explorer](https://six.mics.dev/vehicle-mods) by Mic Scripts supplied the five lighting slot hashes and per-model slot counts. Both use the same cached datasets identified below. VIce independently matched suffixes against both identifiers, checked factory builds and rendered approximate swatches. Family letters are VIce labels. See evidence and limitations (`RELEASE-0.15.0.md`).

</details>

<details>
<summary>VIce Studio 0.14 credits</summary>

### VIce Studio 0.14.9 · Vehicle designs

[GTA VI Explorer](https://six.mics.dev/vehicle-mods) by Mic Scripts supplied vehicle and design identifiers, sticker counts, mesh references and build names for 2,379 model entries. Local reference SHA-256 `6b4bfe36858102f814a84ffd822e302931a20e9aba5d18b9367f7894dcdb5661`. VIce checks these against its model list and supplements them with the existing factory recipes. [LeonidaPedia vehicle modifications](https://leonidapedia.wiki/catalog/vehicle-mods/) provided 374 additional labels matched on both item and model word in the previously credited archive. The picker is native Rust and includes no downloaded livery images or meshes.

### VIce Studio 0.14.8 · Home framing and exterior finishes

Home uses the existing credited photography and optional local artwork. Crop settings live in the editor preferences. The material editor uses the attributed vehicle catalogue and factory records below. VIce derives additional names from matching IDs and draws approximate color, metal and carbon samples in Rust. See the release notes (`RELEASE-0.14.8.md`) for the distinction between observed IDs and inferred links.

### VIce Studio 0.14.7 · Interior stitching

VIce derives thread names locally using paired component and inventory identifiers from its existing vehicle catalogue, with the research and data attributions below. Each suffix must reproduce both game IDs. The native thread preview uses approximate palette colors. The thread sample art is drawn by the editor.

### VIce Studio 0.14.2 · Home and paint

The Home title styles use local typography over the previously credited photographs. The 24 additional paint suffixes (`PAINT-RESEARCH.md`) were derived locally from the previously credited shop item and model identifiers. We checked the resulting component IDs against the existing factory record collection.

</details>

<details>
<summary>VIce Studio 0.13 credits</summary>

### VIce Studio 0.13.5 · Paint research and design studies

The additional body channels and finish families were matched locally against the previously credited stock and specialty vehicle recipes and shop records. Mapping notes (`RELEASE-0.13.5.md`) distinguish observed values from inferred ones. The local design studies reuse VIce branding, the bundled GTA VI screenshots © Rockstar Games / Take-Two Interactive and names and model information from the character index credited below.

### VIce Studio 0.13.3 · Character and transfer research

The native Rust salon correction follows the [Save Garage research on hairstyle precedence](https://github.com/NotHGM/save-garage/commit/aa43232fd6c5bc0ddaed2dbb3d7022b913d83459). The experimental Kodak dreads slot is based on the separate community-save observations documented in [charlooks.py](https://github.com/NotHGM/save-garage/blob/e6cd34b07126572b20a7e3047eb8767d4bae48b3/engine/charlooks.py). See [NOTICE](NOTICE) and [GPLv3](LICENSE). [GarlicTransfer](https://github.com/earthonion/GarlicTransfer) remains a separate application. The local status display recognizes a small set of activity messages, with desktop 0.4.26 as the reference.

### VIce Studio 0.13.1 · NPC library and clothing

Character kit IDs, appearance groups, render records and outfit pairings derive from NotHGM’s [Save Garage research at e6cd34b](https://github.com/NotHGM/save-garage/tree/e6cd34b07126572b20a7e3047eb8767d4bae48b3/engine). See [NOTICE](NOTICE) and [license](LICENSE). VIce uses a local Rust editor and bundled data. The story-npcs.json SHA-256 is fdbdec0f0eda6ddafb9ab314af9eddb740afaeff8c0fbaf386d82aebba69cd85.

[GTA VI Explorer](https://six.mics.dev/clothes/outfits) provides the [Dook](https://six.mics.dev/clothes/outfits/data/cs_dook.json?v=d23d27b8) and [Boobie Ike](https://six.mics.dev/clothes/outfits/data/cs_boobie_ike.json?v=d23d27b8) outfit references. Their model names and slot 15 item IDs identify specific bottoms. Clothing states inferred from parallel items and the fit on a player body need console verification.

The clothing data SHA-256 is 6d96db84dcab381e640ae7ed6efa7a4a744e68531a862941e769a412bf530313. It contains 1,298 outfit records and two pickers for individual bottoms. Two identified eyelash items are excluded from the clothing catalogue.

The 0.16.12 supplement `assets/npc-streetwear.json` uses the same GTA VI Explorer references for garment IDs, wearing states, model descriptions and palette samples. Source SHA-256 values are `e6140666b4121fcb160385dbeb456fd109aa333abfa0e92aec728b4368c560a0` for Dook and `f31085157e5da2af9ff50966757e878dd3e2ffb4475b89c1f4fee9f916b0cb8c` for Boobie. Supplement SHA-256 is `3c0e8e56332675fb755562f553f5cb36d28d60423c24a887fe989d0100ba1cab`.

The supplement keeps only clothing-flagged records. It preserves item order, maps the named left state to 6FA34840 and assumes Base (44E21C90) for entries without a state. Boobie references 1 and 8 share identical garment lists. Reference 9 is an individual picker because it lacks bottoms. VIce assigns descriptive names and infers replacement slots from analogous Jason garment types in the local clothing catalogue. A saved inventory row and an exact catalogue entry take precedence. Piercing and bracelet slots remain unresolved. Reference colors and inferred mappings need in-game confirmation.

### VIce Studio 0.13.0 · Jason and window tint

The experimental Jason preset uses the game’s cs_tal_kb kit identifiers and seven corresponding render rows from NotHGM’s [character research](https://github.com/NotHGM/save-garage/tree/e6cd34b07126572b20a7e3047eb8767d4bae48b3/engine). Verified Git blobs for charlooksnpc.py and charlookscache.py are 3f4b9b7eb38e225aebffdfde530f4eecc5e59977 and 3fb9312b4961ed9bce61c00c3e8422aed3c958d3. The local render data SHA-256 is bbaaf986a635d8f9529b727224dc28ee6d034482c5f3f0fb62e1e6cbb93cb981. See [NOTICE](NOTICE) and [GPLv3](LICENSE). VIce assembles the look locally in Rust and checks the actual render rows because a community Hitman appearance shares the head ID.

Packed tint research (`TINT-RESEARCH.md`) uses the previously credited vehicle recipes and shop catalogues, along with comparisons of local and public story saves. No save is bundled with the preset.

</details>

<details>
<summary>VIce Studio 0.12 credits</summary>

### VIce Studio 0.12.0 · Garage and transfer

The shop index uses title item labels, category IDs and model IDs from [LeonidaPedia game data](https://leonidapedia.wiki/downloads/game-data), [vehicle modifications](https://leonidapedia.wiki/catalog/vehicle-mods/), build 1.0.2.1. Vehicle archive SHA-256 `af50256f6093f9910e790d0ee43d85f12ccc14bae977a590abfb6b9c99f36d86`. [MeowDB’s paint reference](https://meowdb.com/gta6/paint-and-plates) and the user's tab notes informed the navigation. VIce estimates the swatches and some family assignments. VIce matches names against both shop item and model IDs and checks observed packed words separately. The Flip triplet is inferred from saved configurations. No shop UI code or game data archive is required at runtime.

[GarlicTransfer 0.4.26 by earthonion](https://github.com/earthonion/GarlicTransfer/releases/tag/v0.4.26) remains a separate application. The Windows installer matched the release digest `c067d2b448e66007e964ca988ae6b6d47a5236eff012a88cf4b7788f2f37cd17`. Its executable and app.asar matched the files in the installed copy. VIce checks those two files before launching. This does not verify other dependencies, remote workers or service security.

</details>

<details>
<summary>VIce Studio 0.11 credits</summary>

### VIce Studio 0.11.0 · Character looks

VIce’s native Rust look builder uses credited game identifiers, appearance classifications, worn states, render ordering and render data from NotHGM’s [Save Garage research at e6cd34b](https://github.com/NotHGM/save-garage/tree/e6cd34b07126572b20a7e3047eb8767d4bae48b3/engine). Reference files include `charlooks.py`, `charlooksdata.py` and `charlooksworn.py`. See [NOTICE](NOTICE) and [GPLv3](LICENSE). The local adaptation selects the four Lucia looks, groups replaceable kits, indexes shared render entries and assembles them against the open draft. VIce requires no external editor to build a look. The reference editor’s Python, UI and artwork are not bundled with this feature.

The derived table `assets/lucia-looks.json` has SHA-256 `3059504fed514e6fc521e470c973b05b5e6b90648f9a5112de1e735e94ff8af6`. The two source data files have SHA-256 `72e7c37330c8dcb67239c5628caee56dfaae3b734edb3c150ca1e9e1ad6adf1c` and `9b0e16fa4244e2ab991ac9c351144ad74bed9165d88ca46784a525e9e1b51b26`, respectively. [Independent image sources](assets/IMAGE-CREDITS.md)

VIce’s native 1010 × Grotti Collab action uses the published Snapmatic field mapping and the community re-offer research credited to eversi1ver and Kumima. sk666 confirmed the reward on stock PS5. VIce verified the announcement and edit independently on a readable story export. [Field mapping and in-game confirmation](https://github.com/NotHGM/save-garage/commit/f8e6de6cf3172a5d0dc364e8d72809a4b3832603) · [Console playtest](https://github.com/NotHGM/save-garage/issues/68)

VIce’s native Garage Parts editor uses the model-to-slot IDs, part names, rim families and inventory mappings documented in Save Garage’s 1.55.0 research. The local implementation applies and verifies changes in Rust. [Pinned option tables](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/garagemods.py) · [Upstream notice](NOTICE)

The Garage labels additional saved words with exact Joaat matches from game-file and item-catalogue names in NotHGM’s GTA VI hash database. A technical identifier is presented separately from a verified shop display label. [Pinned hash index](https://github.com/NotHGM/gta6-hash-database/tree/f58d10098c6dab3f8de94d867db4d8accb24abb0) · [MIT notice](assets/garage-hash-index-LICENSE.txt)

The Garage inspector’s saved-equipment identifiers and Gray Pay ’n’ Spray label were checked against the same pinned hash index. Cross-model tests use the published Save Garage mount evidence and VIce’s native Rust record and inventory handling. [Mount research](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/garagepartswap.py)

The packed paint table uses exact `cmn_paint` names from NotHGM’s pinned GTA VI hash index and candidates derived from DurtyFree’s historical vehicle color labels. Every included word matches a readable vehicle record or a vehicle configuration in the local catalogue. The historical JSON was verified as Git blob `c7a45ad86d140fbf767b62da3834176e0b99d5c7`. [GTA VI hash index](https://github.com/NotHGM/gta6-hash-database/tree/f58d10098c6dab3f8de94d867db4d8accb24abb0) · [DurtyFree color labels](https://github.com/DurtyFree/gta-v-data-dumps/blob/master/vehicleColors.json)

The 923 fixed-plate IDs are game item-catalogue facts documented by Save Garage using SixNG. VIce uses the IDs in its own Rust writer to preserve the other packed parts and inventory. The checked source blob is `8dbc2d02f6062ab0b13893633af42d340991d6e0`. [Fixed-plate research](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/garageplates.py)

The scalp salon choices and Jason’s purchased beard item, worn kit, and shade IDs follow the verified Save Garage 1.55.0 mappings. The two checked Git blobs are `455d867d3da78b3e4f7cb0c1e38da54a02dd8c1e` and `d72b916a6e2b986401b2f3f1a09524a06edce07d`. [Barber research](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/barber.py) · [Barber catalogue](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/barberdata.py)

VIce’s checking, savings and stash fields draw on money-box and ledger research by CoreyLyu76 and NotHGM. The research file was verified as Git blob `ba122d65ac067518e5487231b2801bc03fe0081c`. VIce implements the editor in Rust and compares inventory, statistics and ledger records against readable story saves. [Money field research](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/money.py)

VIce’s physique editor draws on NotHGM’s field research and someasshole’s in-game physique readings. The field research was verified as Git blob `43dc340c537e465d6def9546b54347b2d75d7a96`. VIce implements the editor in Rust and checks the script, integer stats and actor appearance records on readable story saves. [Physique field research](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/levels.py)

VIce’s profile and relationship editor uses NotHGM’s field research, someasshole’s PS5 criminal-profile readings and the Neon Tide team’s breaking-point field mapping. The research file was verified as Git blob `376091d0f519c737c97c9f73cb7210eb79d93527`. [Player field research](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/player.py)

VIce’s body armour editor uses the saved vest and locker layout documented by NotHGM, and the vest repurchase reports in issue #95. The archived inventory research was verified as Git blob `bd83ef3ab33e9efe660095cc838b90bd4a6b171b`. [Vest inventory research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/items.py) · [PS5 repurchase reports](https://github.com/NotHGM/save-garage/issues/95)

VIce’s story throwable fields use NotHGM’s 1.55.0 research and were cross-checked against two readable story saves. The checked Git blobs are `36efc968b05ca1946625626c98960c1b5a0571bf` and `a9953980855961cca02edc54f99df7ee109c5ef7`. [Throwable item research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/gundata.py) · [Carried weapon research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/guns.py)

VIce’s Xbox backup reader uses ASAV header and sidecar format findings from Noamb15 and the indexed download format from LotteWS’s Save Garage contribution. VIce’s backup archive format, verification and local restore are implemented in Rust. [ASAV research](https://github.com/Noamb15/gta6-ps5-to-victory) · [Indexed backup format](https://github.com/NotHGM/save-garage/tree/6a98d07f7a02053477ff9c13035c7176193c783b/engine/xbox_cloud)

VIce’s local story conversion uses format findings published by alfizari, earthonion and Noamb15. It uses Windows CNG for AES and implements the verified ASAV payload and slot handling in Rust. The codec reads a locally supplied parameter file. [ASAV format and credits](https://github.com/Noamb15/gta6-ps5-to-victory#how-it-works) · [LZ4 block specification](https://github.com/lz4/lz4/blob/dev/doc/lz4_Block_format.md)

VIce Studio’s tattoo catalogue and Rust writer draw on NotHGM’s Save Garage research. The pinned catalogue and layout blobs are `74de28c214552394b9257cf6a766f1e6936aa87d` and `995b12516540e3aefdcf3b151a9297484b5109b5`. VIce also checks character ownership and appearance links in readable story slots. The cosmetic label table supplies additional display names. [Tattoo catalogue](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/tattoodata.py) · [Inventory and appearance research](https://github.com/NotHGM/save-garage/blob/e953730271afcbbb05ec87fade6c02b3fc722521/engine/tattoos.py)

VIce also reconstructed internal cosmetic names from shop and body-part naming patterns in NotHGM’s GTA VI hash database (revision `f58d100`). It matched reconstructed IDs to shop or body zone in the GTA 6 Help appearance listing. The pinned tattoo catalogue supplies character membership for matching item IDs. [Hash database](https://github.com/NotHGM/gta6-hash-database) · [Appearance catalogue](https://gta6help.com/clothing/)

</details>

Save Garage is made by [NotHGM](https://github.com/NotHGM). The upstream attribution below records the history of its research and adapted material. [Current VIce artwork and icon credits](assets/IMAGE-CREDITS.md)

**Contents:** [Built on](#built-on) · [Contributors](#contributors) · [Research and saves](#research-and-saves) ·
[Reporters and testers](#reporters-and-testers) · [Art, fonts and icons](#art-fonts-and-icons) · [Licence](#licence)

## Built on

### Projects

| Project | By | Licence | What Save Garage uses |
|---|---|---|---|
| **[gta6-save-editor](https://github.com/CoreyLyu76/gta6-save-editor)** | [CoreyLyu76](https://github.com/CoreyLyu76) | GPL-3.0 | Save Garage started from it: the local service, the money editor and the GarlicSaves client. |
| **[GarlicTransfer](https://github.com/earthonion/GarlicTransfer)** | [earthonion](https://github.com/earthonion) | GPL-3.0 | Save Garage uses its PS5 Data Transfer code and signs in to GarlicSaves the way it does. |
| **[GTA-VI-61-CheatCodes-Unlocker](https://github.com/Eizovoid/GTA-VI-61-CheatCodes-Unlocker)** | [EizoVoid](https://github.com/Eizovoid) | GPL-3.0 | Save Garage unlocks the 61 story cheats with its list of where the save keeps each one. |
| **[gta6-ps5-to-victory](https://github.com/Noamb15/gta6-ps5-to-victory)** | [Noamb15](https://github.com/Noamb15) | MIT | Save Garage reads and writes the game's save container with code ported from it, for saves from an Xbox, VIctory and Whiplash. |
| **[SaveRift native vehicle catalog](https://github.com/Joshhooger/HTOS-web/tree/main/static/gta6-cars/native)** | SaveRift contributors | Apache-2.0 | Stock vehicle part lists and configuration hashes (`engine/garagestock.py`) so added garage cars spawn complete with wheels, tyres, doors and bodywork. |
| **[Neon Tide](https://github.com/NeonTideVI/neon-tide)** | [NeonTideVI](https://github.com/NeonTideVI) | GPL-3.0-or-later | Base wear-row findings, shared community vehicle part lists for `garage_seen` models absent from the native catalog and `garagedata.DONORS`, and the police look: the patrol Tempesta's and '19 Buffalo's part lists, the rows of a game-made Tempesta and the record number in bytes 24-25 (`engine/garagepolice.py`). |
| **[gta6-hash-database](https://github.com/NotHGM/gta6-hash-database)** | [NotHGM](https://github.com/NotHGM) | MIT | The clothing data (`engine/garmentdata.py`) names garments by hashing over the game's model file names it lists, and links each garment to its model. |

In detail:

- **gta6-save-editor:** Save Garage started from its version 0.2.0: the local service, the money editor
  (`engine/money.py`) and the GarlicSaves client (`engine/garlic.py`).
- **GarlicTransfer:** the PS5 Data Transfer code in `vendor/poc` comes from its version 0.3.7. See
  [vendor/README.md](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/vendor/README.md) for the changes. The GarlicSaves sign-in (`Garlic.sign_in` in
  `engine/garlic.py`) is adapted from the device authorisation flow of its version 0.4.0 (`electron/device_auth.cjs`):
  the same two requests and the same pace, rewritten in Python, with stricter checks of every field GarlicSaves
  answers, the code's own expiry, a slower pace when GarlicSaves asks for one, and its own installation name
  ("Save Garage").
- **GTA-VI-61-CheatCodes-Unlocker** (formerly GTA-VI-Early-Cheats): unlocking the 61 story cheats
  (`engine/cheatdata.py`, `challenges.apply_cheats`) uses its mapping of each cheat to its unlock entry, challenge
  tracker and button sequence (cheats.csv at commit 69df6155), and its finding that the story unlock marker lets the
  cheats be used before the story ends. EizoVoid tested the unlock on a PS5.
- **gta6-ps5-to-victory:** the experimental Xbox Series save support (`engine/xboxsave.py`) ports its code for the
  game's ASAV save container (`src/asav.rs` and `src/victory.rs` at commit a930de4): the header and its checksum, the
  integrity trailer, the LZ4 block decoder, the conversion between the PS5 and Xbox versions of a save and the Xbox
  "Save Game Header". The MIT licence's notice is at the top of `engine/xboxsave.py`. The rest of the module (the
  checks and error codes, the LZ4 packer, SHA-256 from a given state, the key-file reading and the API) is Save
  Garage's own. The experimental saves from VIctory and Whiplash (`engine/platforms.py`) write a slot's files ("0",
  the "Save Game Header" as "1", and the "manifest") the way its `src/victory.rs` does.
- **SaveRift native vehicle catalog:** `engine/garagestock.py` uses the Apache-2.0 indexed native vehicle part lists and
  configuration hashes published by SaveRift contributors (`native-catalog.mjs` and `landstalker-xl.mjs` in
  `Joshhooger/HTOS-web/static/gta6-cars/native`; no player saves or saved donor records) to build complete garage-form
  vehicle records when adding vehicles in `engine/garage.py`.
- **Neon Tide:** `engine/garage.py` and `engine/garagestock.py` build on its GPL-3.0-or-later vehicle registration,
  base wear-row, `VehicleBitSets` (`48`) and omitted-part (`0xbcd8a25f`) findings, plus shared community vehicle part
  lists (`neon-save-editor/src/builds.rs`) for `garage_seen` models absent from both the SaveRift native catalog and
  `garagedata.DONORS`. Only part-hash, configuration and preset hashes are kept, never account or console data.
  Since 1.44.2 Save Garage no longer writes the registration row or `VehicleBitSets` 48 for added cars: the owner's
  game-written saves show neither on a car the game sold, registered or gave (see RED TAG in `engine/garage.py`).
  `engine/garagepolice.py` adapts its police look (Neon Tide 0.5.17 and 0.5.18, commit a0e5b85): the part lists of a
  patrol Tempesta and a patrol '19 Buffalo (`builds.rs` `POLICE`), the rows under a game-made Tempesta (`MOD_ROWS`),
  its list of models with a police spec (`vehicles.rs` `SERVICE`), the `vehiclespec_<model>_police_spec_item` naming
  that identifies `0x4e72e665` as the police Gauntlet Hellfire, and the way it numbers a built record (bytes 24-25).
  Its code was read, never run.
- **gta6-hash-database:** `tools/gen_garmentdata.py` reads the drawable (3D model file) names in its
  `data/community/hashes_*.tsv` to find garment names by hashing. The names it found are bundled in
  `engine/garmentdata.py` (from commit ea9a3ac),
  with the MIT licence's notice at its top.
  Since 1.49.0, 27 garment, hair and costume-piece names it holds that Save Garage had no name for are in
  `engine/outfitdata.py` (`NAMES`), for the readable names (`engine/garmentnames.py`).

### Services and libraries

| Name | What it is | What it does for Save Garage |
|---|---|---|
| **[GarlicSaves](https://garlicsaves.com)** | Online service | Decrypts and re-encrypts saves and derives Data Transfer keys. Save Garage signs in to it with your own GarlicSaves account and sends the worker key GarlicSaves gives that sign-in. |
| **[GTA VI Explorer](https://six.mics.dev)** | Fan website about the game's files, by Mic Scripts | Its data for the game's own outfits gave the model, colour and hash of unnamed costume pieces (`docs/outfit-notes.md`). Two names were found via the site and checked with joaat: the internal name of Jason's board shorts `c04b24aa` (`engine/outfitdata.py`) and the model of Lucia's Chapter 2 waves hair, `hairlob_fr1_016_wavy_l07` (`engine/storyhair.py`); it also showed the model family of the Senator mask `19755ec5`. Since 1.51.0, the Teleport map can show its world3d city models (the game's most distant level of detail, `slod4`) from the Save Garage assets, repacked there with their pictures inside each file; none of them is bundled. Save Garage no longer links to its pages or loads its 3D models: every other 3D view uses Save Garage's own models. |
| **[GTA Fits](https://gtafits.com)** | Fan website about the game's clothes | Its pictures, named by garment hash, showed which garments exist as items and what colour they are (`docs/outfit-notes.md`). Nothing from it is bundled. |
| **[meshoptimizer](https://github.com/zeux/meshoptimizer)** 1.1.1 | Mesh compression library by Arseny Kapoulkine, MIT License (`ui/vendor/meshoptimizer/LICENSE.md`) | Its decoder, `meshopt_decoder.mjs`, unmodified in `ui/vendor/meshoptimizer` (npm `meshoptimizer@1.1.1`, integrity `sha512-oRFNWJRDA/WTrVj7NWvqa5HqE1t9MYDj2VaWirQCzCCrAd2GHrqR/sQezCxiWATPNlKTcRaPRHPJwIRoPBAp5g==`), unpacks the Save Garage 3D assets the Garage's 3D editor shows. |
| **[psutil](https://github.com/giampaolo/psutil)** | Python library by Giampaolo Rodola, BSD 3-Clause License (its licence is in the package) | Finds the IPv6 address of the network adapter a PS5 uses when it asks for IPv6 data. |
| **[meshoptimizer](https://github.com/zeux/meshoptimizer)** 1.3.0 | Mesh compression library by Arseny Kapoulkine, MIT License (`ui/vendor/meshoptimizer/LICENSE.md`) | Its plain-JavaScript reference decoder (`meshopt_decoder_reference.js`, by Jasper St. Pierre, unmodified, npm `meshoptimizer@1.3.0`) reads the Save Garage 3D models' EXT_meshopt_compression in the Wardrobe's 3D outfit view, without WASM or a worker. |
| **[three.js](https://threejs.org)** 0.170.0 | JavaScript 3D library by the three.js authors, MIT License (`ui/vendor/three/LICENSE`) | Draws the Teleport tab's 3D map, View in 3D and the Wardrobe's 3D outfits: its core, `OrbitControls`, `GLTFLoader`, `BufferGeometryUtils`, `RoomEnvironment` (the image-based light, made on the page) and `LineSegments2`, `LineSegmentsGeometry` and `LineMaterial` (strand hair), unmodified in `ui/vendor/three` (npm `three@0.170.0`, integrity `sha512-FQK+LEpYc0fBD+J8g6oSEyyNzjp+Q7Ks1C568WWaoMRLW+TkNNWmenWeGgJjV105Gd+p/2ql1ZcjYvNiPZBhuQ==`, checked against the registry). |

## Contributors

The people who helped make Save Garage, as the app's Credits view and the README list them, with their pull requests
and issues.

| Contributor | What they did | Pull requests and issues |
|---|---|---|
| **[bacedgod](https://github.com/bacedgod)** | The export for Garlic Manager on a jailbroken PS5, and the first Xbox save loaded on a PS5. | [#109](https://github.com/NotHGM/save-garage/pull/109) |
| **[DKSus17](https://github.com/DKSus17)** | The Standout vehicles: 54 standout looks with their recipes (`engine/standoutdata.py`, `scripts/gen_standoutdata.py`), the picker, the PS5 tests and his own photos of them (`ui/art/standouts`). | [#92](https://github.com/NotHGM/save-garage/pull/92) |
| **[HelloMoon-1](https://github.com/HelloMoon-1)** | PS5 Pro send-back support, the PS5 menu names in every language, troubleshooting for players in China, safer send-backs, reusing a download, saves on this computer, the transfer diagnostic, the save-padding fix, and the plate and spot-picker ideas. | [#10](https://github.com/NotHGM/save-garage/pull/10), [#14](https://github.com/NotHGM/save-garage/pull/14), [#18](https://github.com/NotHGM/save-garage/pull/18), [#23](https://github.com/NotHGM/save-garage/pull/23), [#35](https://github.com/NotHGM/save-garage/pull/35), [#31](https://github.com/NotHGM/save-garage/issues/31), [#32](https://github.com/NotHGM/save-garage/pull/32), [#33](https://github.com/NotHGM/save-garage/pull/33), [#34](https://github.com/NotHGM/save-garage/pull/34), [#40](https://github.com/NotHGM/save-garage/pull/40), [#42](https://github.com/NotHGM/save-garage/pull/42), [#41](https://github.com/NotHGM/save-garage/pull/41) |
| **[ImNotTom](https://github.com/ImNotTom)** | The PS5 Pro findings behind the send-back fix. | [#10](https://github.com/NotHGM/save-garage/pull/10) |
| **[LotteWS](https://github.com/LotteWS)** | The experimental Xbox cloud transfer on Windows: downloading GTA VI's cloud saves from an Xbox and sending edited ones back, tested on an Xbox Series X. | [#120](https://github.com/NotHGM/save-garage/pull/120) |
| **[marczukmichal](https://github.com/marczukmichal)** | The Outfit editor, Equip item by hash and the garment notes, seven StateName words (the tucked T-shirts among them) and the black surgical mask's hash. | [#104](https://github.com/NotHGM/save-garage/issues/104), [#105](https://github.com/NotHGM/save-garage/pull/105), [#106](https://github.com/NotHGM/save-garage/pull/106), [#107](https://github.com/NotHGM/save-garage/pull/107) |
| **[NexusRisen](https://github.com/NexusRisen)** | Fixes for cash stats, edit ordering and GarlicSaves outages, the plate idea, and the Wardrobe's tabs, body-slot previews, 3D model links, outfit photos and 18 more weapon pictures. | [#38](https://github.com/NotHGM/save-garage/pull/38), [#118](https://github.com/NotHGM/save-garage/pull/118) |
| **[ongaudi](https://github.com/ongaudi)** | Clearer warnings on the Completion page when picks would make saving fail: which parts, and why. | [#119](https://github.com/NotHGM/save-garage/pull/119) |
| **[ShujiJaeger](https://github.com/ShujiJaeger)** | The strength, cardio and focus levels and the capacity bars. | [HelloMoon-1/save-garage#4](https://github.com/HelloMoon-1/save-garage/issues/4), [#22](https://github.com/NotHGM/save-garage/pull/22) |
| **[Tushar49](https://github.com/Tushar49)** | Taking off items the game keeps outside the outfit, from the Outfit editor, and room for 60 garments in one outfit. | [#114](https://github.com/NotHGM/save-garage/pull/114), [#115](https://github.com/NotHGM/save-garage/pull/115) |
| **[Zhiuannnn](https://github.com/Zhiuannnn)** | Handing a GarlicSaves save job that stays queued or times out to the backup service, instead of ending with an internal error. | [#122](https://github.com/NotHGM/save-garage/pull/122) |
| **slaysohard** (on Discord) | The fully unlocked save used to research garages, clothing, properties, the bank tier and the full map. | |

## Research and saves

| Who | Source | What it gave Save Garage |
|---|---|---|
| **slaysohard** (on Discord) | A GTA VI save with nearly everything in the game unlocked: full garages with upgraded vehicles, every clothing item, all properties and the bank's top tier | Decrypting and studying it shows where the game keeps these, which is what editing them in Save Garage builds on: the Premium tier's fourth money box ($2,000,000), and the last 167 of the map's 889 regions, which its game-written map list holds. |
| **drip.zk** | The original story-mode donor save for Dre’Quan’s Widebody Dubsta, shared with DKSus17 | That car's parts and rows in the Garage's Standout vehicles (pull request #92): only their hashes are kept, never the save. |
| **[XenoKing car library](https://www.xenoverse2saveeditor.fun/data/gta6-cars/car_library-v1.11.0.json)** v1.11.0 | Another save editor's public library of vehicle part lists, read as data | 28 of the 54 Standout vehicles' part lists (pull request #92 by DKSus17), each named in `engine/standoutdata.py` with its library entry. Only the part hashes are kept, none of the library's text or code. |
| **A community save** (shared for research; no handle recorded) | A modded GTA VI save whose PlayerSavedOutfits holds saved outfits an editor stored under the game's generic "Outfit" name | Three of its saved outfits (two for Jason, one for Lucia) are offered in the Wardrobe's Saved outfits as experimental, unnamed "Outfit N" presets, each built from real item-catalogue garments and piercings. Only the garment hashes and their colours are kept, never account data. |
| **AlexZero** | The Leonida mod menu | 18 of Lucia's and seven of Jason's saved outfits in the Wardrobe's Saved outfits, and 1,466 more garments in the item catalogue, were captured with it on the owner's PS5 and confirmed there. The outfits and garments are the game's own data: only their hashes, the game's own outfit names and its internal garment names are kept, none of the menu's text. |
| **ricothebold** (on Discord) | In-game checks of his own game-written save | The in-game names of the Garage's garages (Del Rio Boulevard Garage, Southside Storage, Shore Court Garage, Persistence Road Garage, Atlantic Court Garage, Wyatt Motors and Vela Rota Drive Garage) and corrections to four more (Mitchel Auto Center, Bonita Court Garage, 7th Ave Garage and Port Gellhorn Station Garage, the Vintage Vice City Pack's), and that Del Rio Boulevard Garage and Southside Storage appear in a save the game wrote. He also confirmed in the game the name of Jason's Halifax mission watch, Crowex Octane 'Bobby Ambrose' (`3ca00518`), shown in the Wardrobe and the Outfit editor. |
| **someasshole** | The TwistIt research handoff (read as data: nothing in it was run, and none of its files is bundled) | The game's own police standouts, its Law & Order set, behind the Garage's experimental police variants (the Enforcer Coquette, the Valiant Tempesta and the Alpha Bison): each car's preset, model and part list, which Save Garage's own script checks and regenerates (`tools/gen_policevariants.py`, `engine/garagepolicevariants.py`), and the finding that a mod shop refuses a car with tracker words, which Save Garage leaves out of them. someasshole tested the Enforcer Coquette on a PS5. Also what a car's tracker is in a save (a word in its record's parts, and on some cars a row under it), and that taking both out made a mod shop accept the car, tested on a PS5 by someasshole, and that a car the game builds for the first time from a short record can get a tracker of its own: Save Garage's tracker fix (1.50.0: cars added without a tracker, and Remove tracker in the Garage) builds on these findings, checked against Save Garage's own data, with code of its own. |
| **[alfizari](https://github.com/alfizari)** | [GTA-6-Save-decrypt](https://github.com/alfizari/GTA-6-Save-decrypt) | Worked out the save container's encryption, integrity trailer and header checksum. |
| **[earthonion](https://github.com/earthonion)** | | Checksum fixes for that work. |
| **[LilBigJP](https://github.com/LilBigJP)** | [ztrx-ps5-save-import](https://github.com/LilBigJP/ztrx-ps5-save-import) (GPL-3.0) | First documented the Xbox "Save Game Header". |
| **[Marvisak](https://github.com/Marvisak)** and **[trustno1-coder](https://github.com/trustno1-coder)** | [VIctory](https://github.com/Marvisak/VIctory) and [VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) (both GPL-3.0) | How these builds keep a title's saves (the folders, the versions and the manifests) and share them (F1 > EXPORT SAVE and IMPORT SAVE), read from their source as documentation, to write saves those builds take. |
| **someasshole** | The TwistIt research notes, shared for Save Garage 1.50.0 and read as data only | The criminal profile readings from a PS5 (+4 shows as Professional, -24.2 to -27 as Hardened) behind the World tab's profile pick, the profile's level field, the PS5 readings of the physique's Body Shape and Muscle value and of attribute slots 28 and 29 behind the notes on Lucia's muscle look (`docs/physique-notes.md`), and 634 joaat-checked names: 87 of them name stats and items in the save (FrontCriminalBarberShopDrugs confirms a gang operation's owner name), the rest are kept for the hash database. Also the finding behind 1.50.0's image allocation check: rebuilt saves whose encrypted image was one SYSTEM_BLOCKS region bigger than their param.sfo declares wouldn't download back from PS Plus cloud storage (CE-100028-1), and setting SAVEDATA_BLOCKS to the image's blocks minus SYSTEM_BLOCKS fixed it in their test. No code or files from the notes are in Save Garage. |
| **[ardax12](https://github.com/ardax12)** | [xbox-cloud-save-downloader](https://github.com/ardax12/xbox-cloud-save-downloader) (MIT) | The layout of an Xbox cloud save download (the `reconstructed/` and `wgs/` folders), read as documentation. |
| **[SixNG](https://github.com/holdmysocks/SixNG)** (GPL-3.0) and **[vicerpf](https://github.com/0x000NULL/vicerpf)** (MIT) | Tools that read the game's archives, run offline and read only on the owner's copy of the game (none of their code and none of the game's files is bundled) | vicerpf decoded the game's item database and English text tables, SixNG its vehicle data, the player characters' outfits and wardrobe definitions and the body-shape presets. From these Save Garage's own scripts take the game's own names for the garments, cosmetics, weapons, weapon parts and vehicles it had no game name for (1.50.0, `tools/gen_gamenames.py`, `engine/gamenames.py`), by the item database's link from each item to its text; the police and emergency vehicle configurations behind the Garage's police and emergency looks and slicktops (`tools/gen_policevariants.py`); Lucia's bunny pyjamas and Jason's police caps and duty shirt (`tools/gen_gamewardrobe.py`); and the body-shape presets in `docs/physique-notes.md`. Only values those scripts check and write out are in Save Garage. |

Notes:

- The save container research of alfizari, earthonion and LilBigJP is credited as gta6-ps5-to-victory credits it.
  None of that code is in Save Garage, and no code from VIctory or VIctory-NVIDIA either.
- Save Garage only links to xbox-cloud-save-downloader, in the steps from an Xbox to a PS5: it doesn't include, run or
  automate it, and never handles Microsoft sign-ins. A player who uses it signs in on Microsoft's own page and downloads
  their own cloud save, read-only.
- **The key values for Xbox-format saves are not part of Save Garage.** They are published in `gta6_save_tool.py` of
  alfizari's GTA-6-Save-decrypt, which has no licence, so Save Garage never ships that file or anything from it: it
  reads four values out of a copy the user gives (or downloads at the user's request, checked by its SHA-256), never
  runs it, and checks the values against a fingerprint that can't be turned back into them.

## Reporters and testers

The reports, investigations and tests that went into a release.

| Who | What they did | Where |
|---|---|---|
| **[NandoWalker](https://github.com/NandoWalker)** | Reported sending back failing on PS5 system software 14.23, the report behind the send-back fix for those consoles (1.31.0). | [#7](https://github.com/NotHGM/save-garage/issues/7) |
| **[Squelette69](https://github.com/Squelette69)** | Reported the BuckMe limit problem behind the BuckMe limit repair, and followed it up. | [#19](https://github.com/NotHGM/save-garage/issues/19), [#26](https://github.com/NotHGM/save-garage/issues/26) |
| **[davoL337](https://github.com/davoL337)** | Found that a VPN running on the computer can stop the send-back, now part of the troubleshooting. | [#30](https://github.com/NotHGM/save-garage/issues/30) |
| **[spec8320](https://github.com/spec8320)** | Asked for picking shooting-range courses one by one, when reporting that gold is written as 4 (1.37.0). | [#37](https://github.com/NotHGM/save-garage/issues/37) |
| **Isaac吃人** | The investigation of a Japanese PS5 behind the transfer diagnostic (1.37.0). | [#40](https://github.com/NotHGM/save-garage/pull/40) |
| **[Houtic](https://github.com/Houtic)** | The report and logs behind sending back to a Japan-only PS5 (1.37.0). | [#43](https://github.com/NotHGM/save-garage/issues/43) |
| **[Cy9oz](https://github.com/Cy9oz)** | Asked for Consumables on the Ammo tab (1.37.0). | [#44](https://github.com/NotHGM/save-garage/issues/44) |
| **[EizoVoid](https://github.com/Eizovoid)** | Tested the story cheat unlock on a PS5. | [GTA-VI-61-CheatCodes-Unlocker](https://github.com/Eizovoid/GTA-VI-61-CheatCodes-Unlocker) |
| **[eversi1ver](https://github.com/eversi1ver)** | Reported that marking SocialMediaPostSaveData entry 89 read re-offers the Chapter 3 "1010 x Grotti Collab", behind the experimental Missed events option; the "entry 89, 0 to 1" method comes from a GTA forum post (1.38.0). | [#29](https://github.com/NotHGM/save-garage/issues/29) |
| **Necrul** (on Discord) | Found why weapon variants added by Save Garage couldn't be equipped (their unlock state stayed 0) and confirmed on a PS5 that state 15 makes them equippable, the fix in 1.44.1. | Discord, 3 Dec 2026 |
| **mr.moony_** (on Discord) | Reported that his Police '19 Buffalo had a tracker and no mod shop would take it, behind the tracker fix (1.50.0). | Discord, 4 Dec 2026 |
| **.pedro22.** (on Discord) | Gave the hash of Jason's Senator mask (`19755ec5`), added to the Wardrobe's item catalogue as an edited item and named in the Wardrobe (1.49.0). | Discord, 4 Dec 2026 |
| **NeoK182** | Tested the Xbox cloud transfer on Windows x64 with 1.50.0: money edits and the re-offered 1010 x Grotti Collab worked on his Xbox. | |
| **jays8043** | Tested the Xbox send-back: the re-offered 1010 x Grotti Collab event worked on the Xbox. | |

## Art, fonts and icons

These are not covered by the GPL, which covers Save Garage's own code and drawings.

| What | Where it comes from | Licence or terms |
|---|---|---|
| **GTA VI artwork** (`ui/art`) | [Rockstar Games' GTA VI website](https://www.rockstargames.com/VI), resized | (c) Rockstar Games / Take-Two Interactive, used in a fan-made tool |
| **Weapon and vehicle pictures** (`ui/art/weapons`, `ui/art/vehicles`) | [GTA Wiki](https://gta.wiki), resized | They show GTA VI and are used as fair use under the wiki's own tag for game images (the wiki's CC BY-NC-SA 3.0 licence covers its text, not these files) |
| **[Archivo](https://github.com/Omnibus-Type/Archivo)** font | Omnibus-Type | SIL Open Font License 1.1 (`ui/fonts/Archivo-OFL.txt`) |
| **[Onest](https://fonts.google.com/specimen/Onest)** font | The Onest project authors | SIL Open Font License 1.1 (`ui/fonts/Onest-OFL.txt`) |
| **[Lucide](https://lucide.dev)** icons | Lucide Icons and contributors | ISC licence (`ui/icons-LICENSE.txt`) |
| **GitHub mark** | [Simple Icons](https://simpleicons.org) | CC0 |
| **Teleport map data** (`ui/map`) | Derived from GTA VI's own files (the world height maps, the water, the road graph, the map regions and the navigation mesh) by `tools/gen_teleportmap.py`: height grids, terrain heights, a coastline, the roads, county borders, building boxes, the game's place names and a picture of the map drawn from those heights (no game picture is used) | Game data (c) Rockstar Games / Take-Two Interactive, used in a fan-made tool. Only the numbers and pictures made from it ship; no game file is included |

- **GTA VI artwork and game images are (c) Rockstar Games / Take-Two Interactive**, used in a fan-made tool. Save
  Garage is not made, approved or endorsed by Rockstar Games or Take-Two Interactive.
- [`ui/art/CREDITS.md`](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/ui/art/CREDITS.md) credits every image, with a link to its source and its uploader, and the
  app shows the same credits in its Credits view.
- The Save Garage wordmark, the app icon and the gun and ammo icons were drawn for Save Garage. `tools/make_art.py`
  draws the scene of the README banner; it contains no game assets.

## Licence

Save Garage is licensed under the GNU General Public License v3.0 (see [LICENSE](LICENSE)), with the additional terms
in [NOTICE](NOTICE). The projects above keep their own licences, as listed with each one.

### Changes in Save Garage

Modified from the projects above, November 2026:

- New ammo and stats editing (`engine/savedit.py`, `engine/statnames.py`) and the matching API.
- New web interface and artwork (`ui/`, `assets/`, `tools/`).
- Optional access from other devices on the home network, with a client allow-list.
- **1.30.0:** signing in to GarlicSaves with your own account, adapted from GarlicTransfer 0.4.0's device
  authorisation, in place of the shared worker key GarlicSaves has revoked.
- Renamed and rebranded; new default port 7283; comments translated to English.
- **1.31.0 to 1.31.2:** sending back to consoles that ask for the newer console information and IPv6 data (1.31.0,
  GitHub issue #7), ported by HelloMoon-1 (pull request #10) from ImNotTom's findings on a PS5 Pro, and the help that
  names the network adapter when it has no IPv6 address (1.31.1, pull request #14), and the Windows adapter lookup
  without psutil with the launchers adding missing packages (1.31.2, pull request #18), both also by HelloMoon-1.
- **1.32.0:** setting the strength, cardio and focus levels in both places the game keeps them, from ShujiJaeger's
  finding that the game reads them from ScriptCharacterPhysique (HelloMoon-1/save-garage issue #4).
- **1.33.0:** the four capacity bars (pull request #22): writing both attribute copies and the stats' points and rank
  together, and checking on a PS5 that 100 stays after the game saves, from ShujiJaeger.
- **1.33.0:** the send-back hint when the PS5 reconnects without opening the IPv6 data connection, the Windows firewall
  guide (docs/transfer-network.md) and trying another link-local address on a retry (pull request #23), by
  HelloMoon-1.
- **1.35.0:** unlocking the 61 story cheats (engine and API), with EizoVoid's cheat mapping from
  GTA-VI-61-CheatCodes-Unlocker.
- Xbox Series X|S saves, experimental and not tested on an Xbox yet (engine and API): reading, editing and writing the
  game's save container, and converting a save between the PS5 and Xbox versions, ported in part from Noamb15's
  gta6-ps5-to-victory.
- **1.37.0:** saves from other platforms, experimental and not tested there yet: Open a save file takes a save from an
  Xbox Series (a cloud save download), VIctory or Whiplash as well as a PS5 one, the editor works on it as on any file
  on this computer, and it goes back for its own platform or another (VIctory's import zip, a Whiplash backup or slot
  folder, the Xbox files for PC builds, or into a PS5 download's save). The slot files follow Noamb15's
  gta6-ps5-to-victory.
- **1.37.0, by HelloMoon-1:** sending back waits for the last files and ends with a clear message when the PS5 stops
  early (pull request #32), an earlier download can be used again when the saves on the PS5 look unchanged (pull
  request #33), and a save on this computer opens without the PS5, to edit, export or put back into a save of a PS5
  download (pull request #34).
- **1.37.0:** picking shooting-range courses one by one, as spec8320 asked when reporting that gold is written as 4
  (issue #37).
- **1.37.0:** fixes from NexusRisen (pull request #38), rewritten for Save Garage: a cash edit changes only that
  character's cash stat and moves their cash-plus-bank stat with it (the money stats found by name), ammo and cash
  edits go in before a bank edit that takes rows out, a GarlicSaves outage ends a job with its own message, saving
  several saves at once needs the sign-in, the job log keeps an error's whole traceback, a save's list of changes
  survives a restart, putting one save's original back keeps the other saves' edits, the optional tasks percentage is
  worked out as the game does, and the Save data browser takes no negative offset and keeps a character's capacity bars
  and running meters read-only.
- **1.37.0:** the transfer diagnostic, by HelloMoon-1 (pull request #40) from Isaac吃人's investigation of a Japanese
  PS5: when the PS5 asks for information Save Garage can't supply and then stops before any file arrives, a note under
  "The PS5 stopped before any file arrived" says so, and Show details names the request.
- **1.37.0:** ideas rebuilt on Save Garage's own Garage: plates (changing the plate of a car parked in your garages,
  tested on a PS5; a plate for a car you add isn't working yet), built on NexusRisen's pull request #38 and
  HelloMoon-1's pull request #41, and "Add a car here" on any free spot and the "parked here" link in the model list,
  from HelloMoon-1's pull request #41 (not tested on a PS5 yet).
- **1.37.0, by HelloMoon-1** (pull request #42) and a follow-up: a save ends with the zero bytes the game writes (a
  zero byte, then 1 to 16 more up to the 16-byte boundary), so a slot no longer becomes unreadable after Garage
  additions, and files saved on this computer, PS5 file exports and recoveries are padded the same way.
- **1.37.0:** sending back to a Japan-only PS5 (PS5 Digital Edition 日本語専用), which asks for an account value
  (registry key 0x8c0) before it takes a save: Save Garage reads the value from the PS5 when downloading and gives it
  back on send-back. From Houtic's report and logs (issue #43); not tested on a Japan-only PS5 yet.
- **1.37.0:** Consumables on the Ammo tab, asked for by Cy9oz (issue #44): each character's Adrenaline, Zombix,
  Cigarettes and Macizo Cigars go up to the most they can carry (3, 5, 40 and 3), one at a time or with "Max all
  consumables"; tested on a PS5 for Lucia's Adrenaline and Zombix, not yet for Jason's or for the Cigarettes and Macizo
  Cigars.
- A new interface design with GTA VI artwork, character cards, skill rings and weapon and vehicle pictures (see
  [Art, fonts and icons](#art-fonts-and-icons)).
- **1.38.0:** an experimental "Missed events" control in the Completion tab that re-offers the Chapter 3 "1010 x Grotti
  Collab" (issue #29), by marking its announcement post read in SocialMediaPostSaveData (entry 89): "Mark the post read"
  writes the value the forum method uses, "Deliver it to both characters" writes the game's own delivered-and-read
  value. Reported by eversi1ver, from a GTA forum post. Story mode only; not tested on a PS5 on a save past Chapter 4
  yet, where the activity normally can no longer be started.
### Native story editors in VIce Studio 0.7.0

Completion, radio, phone contacts, Save data and story facial appearance use the field research and catalogue data from NotHGM’s Save Garage 1.55.0 at commit 6a98d07f7a02053477ff9c13035c7176193c783b. The reference is licensed under GPLv3 with the additional terms in NOTICE. VIce implements the readers, writers, interface and selected-slot verification in Rust. The development comparisons use the reference writers. [Pinned reference](https://github.com/NotHGM/save-garage/tree/6a98d07f7a02053477ff9c13035c7176193c783b)

The cheat table and button sequences follow cheatdata.py, including its credit to EizoVoid’s GTA-VI-61-CheatCodes-Unlocker. Phone assignments follow phonecontacts.py. Activity menus follow activities2.py, field labels and limits follow savekeys.py, savebrowse.py and player.py, and facial kits follow barber.py, storyhair.py, barberdata.py and hairdata.py. [Cheat catalogue provenance](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/cheatdata.py)

Basketball state, county mapping, completion weights and discovery rules follow the findings in Save Garage 1.55.0. Its hoop research credits RetroBroker, MapMaster and Tracker.gg for map labels and PowerPyx for independent county totals. The VIce UI and save writer are in Rust. [Hoops](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/hoops.py) · [Checklist](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/checklist.py) · [Discovery](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/discovery.py)

The collectible IDs, reading and style counters, hideout loot links, and two wardrobe links follow Save Garage 1.55.0’s research. Issues #116 and #138 supplied evidence for the hideout watch dependency. The selection UI and verification are native to VIce. [Collectible mappings](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/collectibles2.py) · [Watch wardrobe mappings](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/hideoutwatches.py) · [Independent style totals](https://www.powerpyx.com/gta-6-all-luxury-watches-locations/)

Before 0.16.60 the 480 card IDs, pocket item IDs, player keys and card labels in `assets/collectible-cards.tsv` come from Save Garage 1.55.0’s card data. Issue #121 and the accompanying format notes distinguish discoveries from pocket items. VIce’s selectors, inventory writes and slot verification are native Rust. [Card data](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/carddata.py) · [Card pickup research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/collectibles2.py) · [Set names and totals](https://gtaplaybook.com/gta6/answers/collectible-cards/)

The model-to-compendium keys, page qualifiers and category caps in `assets/vehicle-compendium.json` follow Save Garage 1.55.0. The reference credits GTA.ZONE’s categories via SaveRift, vehicle model data published by DurtyFree, and comparisons with game-written saves. VIce reuses its own vehicle display names and credited preview images. [Vehicle discovery mappings](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/vehicles_compendium.py) · [Discovery table research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/compendium.py)

Animal and weapon discovery keys, labels and counting roles in `assets/discovery-compendium.json` use Save Garage 1.55.0’s compendium data. Four missing melee labels were checked against PowerPyx and the GTA Wiki. Supported weapon images use the existing credits in `assets/IMAGE-CREDITS.md`. [Pinned compendium research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/compendium.py) · [Melee names](https://thegta.wiki/wiki/weapons-in-gta-vi/table/) · [In-game weapon list](https://www.powerpyx.com/gta-6-all-weapons/)

The stunt IDs and counter relationships in `assets/stunts.json` follow Save Garage 1.55.0’s research, including Flailes’s county-counter findings. The 397 names were joined to save keys through jeanropke’s GTAVIMap data and save-index mappings, with a unique coordinate match to the pinned map export. County assignments match PowerPyx’s in-game lists. Peacock Estates, Thundergolf and Balsero Overpass North use the corresponding guide aliases Peacock Estate, Thundergulf and Balsero Overpass South. VIce’s Rust writer checks the individual and category totals against the save. [Pinned stunt IDs](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/completiondata.py) · [Pinned location cross-reference](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/ui/map/places.json) · [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) · [Jump counties](https://www.powerpyx.com/gta-6-all-stunt-jump-locations/) · [Bridge counties](https://www.powerpyx.com/gta-6-all-under-the-bridges-locations/)

Gym document IDs, ownership counts and meditation flag relationships follow NotHGM’s Save Garage 1.55.0 research. Jeanropke’s GTAVIMap save index provides the 17 location-linked meditation IDs. The separate introductory partner entry follows the pinned save comparison. [Pinned gym research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/gyms.py) · [Pinned meditation research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/activities.py) · [GTAVIMap](https://jeanropke.github.io/GTAVIMap/) · [Gym locations](https://www.powerpyx.com/gta-6-all-gym-locations-fitness-centers/) · [Meditation locations](https://www.powerpyx.com/gta-6-all-meditation-spot-locations/)

Fencing buyer eligibility, earnings relationships, vehicle counts and challenge scores follow NotHGM’s Save Garage 1.55.0 research. The writer, selection UI and read-back checks are native Rust. [Pinned fencing research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/fencing.py) · [Independent checklist targets](https://www.powerpyx.com/gta-6-100-completion-checklist-guide/)

The 41 relic and 33 underwater discovery IDs and names in `assets/kenton.json` were matched using jeanropke’s GTAVIMap save index and label data. Save Garage 1.55.0 supplied the unique collectible record format and its comparison for the first five returned sets. PowerPyx confirms the seven formal set names and checklist target. [GTAVIMap data credits](https://jeanropke.github.io/GTAVIMap/) · [Pinned Kenton research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/collectibles2.py) · [Kenton sets](https://www.powerpyx.com/gta-6-all-kenton-sets-locations-search-the-dive-sites/)

Originally, location IDs and the robbery counter relationships in `assets/robberies.json` follow Save Garage 1.55.0’s save comparisons. The eight vault IDs come from jeanropke’s GTAVIMap save index and each location’s vault-objective entry. PowerPyx and GTA Bites confirm the eight bank names and distinguish the vault branches from local branches with the same names. The selection and writer are native Rust. [Pinned robbery research](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/robberies.py) · [GTAVIMap data credits](https://jeanropke.github.io/GTAVIMap/) · [Bank jobs and vaults](https://www.powerpyx.com/gta-6-all-bank-jobs-locations-bank-vaults) · [Branch map cards](https://www.gtabites.com/guides/gta-6-how-to-open-bank-vaults)


### Expanded story catalogues in VIce Studio 0.8.0

The added vehicle recipes derive from Save Garage 1.55.0 modules garagestock, garagevariants, garagelooks, standoutdata and garagepolicevariants. Dre’Quan’s Widebody Dubsta uses the reference standalone build from DKSus17’s work and drip.zk’s donor save. Licence and attribution details follow NOTICE and the pinned source. [Standout vehicle data](https://github.com/NotHGM/save-garage/blob/6a98d07f7a02053477ff9c13035c7176193c783b/engine/standoutdata.py)

The mission outfits use outfitdata.py’s game-authored kit and wearing-state mappings. Rare weapon recipes follow guns.py, gundata.py, gunvariants.py and gamekits.py. The legendary kit and award mappings follow guns.py and weaponawards.py, which credit vyriith’s console testing. VIce saves the selected slot using its native Rust writers. [Pinned reference](https://github.com/NotHGM/save-garage/tree/6a98d07f7a02053477ff9c13035c7176193c783b)
