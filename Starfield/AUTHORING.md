# Authoring for Starfield OAR 0.4.0

SFOAR makes a **per-reference choice between registered Starfield animation sets**. A pack supplies the graph, native motions, selection keywords, participating references and rules. The native layer evaluates the conditions. Starfield owns the animation state, blending, timing and playback.

## Build a participating actor

1. Author a **full master**. Keep the original RACE subgraph, skeleton and baseline registration. Give the alternate a unique normal KYWD and add that key to an exclusive FLST of 1–64 entries. Reserve these keys for this pack. Do not put them on the NPC base or another alias. Each activation can hold one key from the list.
2. Duplicate the appropriate subgraph row. Set its actor requirement (SAKD) to the keyword. STKD targets a different object. Keep role, view and graph equal to the original. In the alternate row place the new animation folder before the original in the ordered SAPT entries. Avoid equally specific competing rows. A one-key match outranked a zero-key fallback in the static reconstruction for this version. Live graph readiness still matters.
3. Supply native AF/AFX pairs with the correct identities and a matching GSD and file, offset, dynamic idle and stance tables. Test the effective prefix, rig, graph registration, attachment and event paths. Motion conversion is a separate process. Dropping a foreign HKX or renaming an AF cannot produce these registrations.
4. Bind SFOAR_Actor on a persistent ACHR in VMAD. Set **Routes** to that FLST. **Perspective** defaults to 3. Set it to 1 only for a separately authored first-person graph. This field declares the pack's view. The adapter does not read the camera. Leave **EnableCompare** false outside the example. EnableCompare is for the test fixture only.
5. Add loose rules inside `Data/SFSE/Plugins/SFOAR/Pack/Submod/config.json`. The middle folder names are yours. There is one rule per submod. Restart after changing a master, script or packed asset. An existing actor can call `Reevaluate()` on an appropriate event. There is no polling loop.

The demonstration uses ACHR 000903 with NPC 000900 and race 000904. Its control 000A01 has the same NPC and race and no script. FLST 000A02 contains KYWD 000A00. Role 1 has a dedicated gated row. The corresponding registrations are 15855180136566130203 for the parent and 9778703768175150619 for the child. Both Idle and Relaxed_Idle have real alternate AF/AFX pairs. Ready_Idle and role 6 keep their original mappings.

## Rule format

The example below uses synthetic local identifiers for the reference pack. Substitute your own persistent reference, list and keyword. See the [example config pair](demo/rules/SFOAR/Workshop/) for the idle and higher-priority combat veto. Install only the rules whose master and registrations you supply.

```json
{
  "name": "Calm workshop actor",
  "priority": 100,
  "starfield": {
    "schema": 1,
    "group": {"pluginName": "SFOARWorkshop.esm", "formID": "0xA02"},
    "view": 3,
    "keyword": {"pluginName": "SFOARWorkshop.esm", "formID": "0xA00"}
  },
  "conditions": [
    {"condition": "IsForm", "Form": {"pluginName": "SFOARWorkshop.esm", "formID": "0x903"}},
    {"condition": "IsInCombat", "negated": true}
  ]
}
```

Use a local, nonzero hexadecimal ID with a `0x` prefix. The file name is case insensitive for ASCII. Supply the complete `starfield` block and a name of 1–255 bytes. A null keyword means baseline. Priority defaults to zero and accepts signed 32-bit integers. The optional fields are `description`, `disabled`, `conditions` and the compatibility switches below. Missing or empty top-level conditions mean always. The highest matching priority wins. Equal priorities use pack/submod order folded to ASCII lowercase. Avoid relying on ties.

| Condition | Required argument or source |
| --- | --- |
| IsForm | Form of type ACHR. Use a persistent reference. |
| IsActorBase | Form of type NPC_ |
| IsRace | Form of type RACE |
| IsEquipped | Form of type WEAP. The supplied adapter checks the default equipped slot. |
| IsFirstPerson, IsThirdPerson | Declared view 1 or 3 |
| IsPlayer | Runtime player reference ID 14 hex |
| IsInCombat, IsSneaking, IsWeaponDrawn, IsPlayerTeammate | Actor state at the last triggering event |
| IsFemale | Sex from the resolved actor base when known |
| IsADS | Requires an explicit known aiming state from a custom adapter |
| Level, CurrentMagazineAmmo | Numeric comparison. Magazine count requires a custom adapter. |
| AND, OR | Nonempty nested `conditions` array |

Every predicate can add `"negated": true`. The outer list uses AND. For example, `{"condition":"Level","comparison":3,"numericValue":{"type":"Static","value":10}}` requires at least level 10. Codes 0–5 are equal, unequal, greater, at least, less and at most. Numeric values are nonnegative integers through 4294967294. Fractions made only of zeroes are accepted. Unknown state stays unknown under negation. Decisive AND/OR results still apply. An unknown result at the winning priority keeps baseline.

Use plain ASCII keys, values and form names. A UTF-8 BOM is accepted. JSON escapes work in display names and descriptions. The optional flags `interruptible`, `replaceOnLoop`, `replaceOnEcho`, `replaceAnnotations` and `exposeAnnotations` must be false or absent. There is no annotation replacement or automatic interception of individual clips. Unsupported conditions, duplicate fields and invalid form types reject the load, even in disabled rules.

The runtime scans up to 4,096 entries, 512 configs and 65,536 bytes per file, with at most 12 nested levels and 128 compiled operations per rule. Use ordinary files and folders. The DLL reads the directory beside itself. It rejects links and malformed files, then swaps in a complete valid table. A successful empty directory clears all rules. A failed reload keeps the previous table. Reload changes future decisions. After a successful reload call Reevaluate on your participating references or wait for their next event.

## API and lifetime

`SFOAR_API.SelectRoute(actor, base, race, group, view, weapon, flags, level, magazine)` returns the runtime keyword FormID as a Papyrus Int, or 0 for baseline. IDs are bit patterns. Never discard a negative ID from a high load slot. `RuleCount()` returns the number of parsed configs including disabled entries. `Reload()` requests a complete replacement. Both return -1 when inactive. A rejected reload also returns -1.

| Flag | Hex |
| --- | --- |
| In combat | 01 |
| Sneaking | 02 |
| Weapon drawn | 04 |
| Player teammate | 08 |
| Aiming value known | 10 |
| Aiming | 20 |
| Female | 40 |
| Sex known | 80 |

Use 0 for an empty weapon slot and -1 for an unknown numeric sample. The standard adapter has no live magazine or aim source. It requests changes on attach, load, combat, equip, unequip, sit, get-up, race switch, a single delayed graph check and explicit calls. Sneak and weapon draw are sampled at those boundaries. A custom integration needs its own event for other state transitions. Only the actor script changes its exclusive reference key. It checks membership and ownership, refuses foreign keys, verifies add/reset with HasKeyword and asks the actor to switch sets. An accepted request does not demonstrate visible playback.
