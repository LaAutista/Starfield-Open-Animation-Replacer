# Open Animation Replacer for Starfield

This branch ports conditional animation replacement to **Starfield**. It builds **SFOAR**, a Windows x64 SFSE plugin. A pack author can give one actor a different idle when calm, return it to its original set in combat and leave an identical actor beside it alone.

**Development source.** The example configs illustrate the format. They refer to records in a separate private test master. They do not provide a playable content pack by themselves. This repository does not distribute the test master, models, motions or game binaries.

[Build SFOAR](Starfield/BUILD.md) · [Author a pack](Starfield/AUTHORING.md) · [Rust rules](Starfield/engine/src/lib.rs) · [SFSE integration](Starfield/native/binding.cpp) · [Actor adapter](Starfield/papyrus/SFOAR_Actor.psc)

## What changes from Fallout 4 OAR?

| Area | Starfield branch |
| --- | --- |
| Game and extender | Steam Starfield 1.16.244.0, SFSE 0.2.21, matching Address Library v22 and the x64 Visual C++ runtime. The loader checks the runtime and the database before using relocations. |
| How replacement works | A high-priority rule chooses a registered Starfield animation set on a specific reference. Starfield owns pose evaluation, timing, transitions and events. |
| Who participates | Pack authors opt references in with an actor script and an exclusive list of routing keywords. The plugin leaves other actors and the shared graph tables alone. |
| Pack layout | Two levels under `Data/SFSE/Plugins/SFOAR/` lead to a `config.json`. The rule names a full master, form list, perspective and optional keyword. A pack supplies the corresponding native subgraph, AF/AFX files and animation registrations. |
| Rules | Numeric priority, nested AND/OR, negation and a documented subset of predicates. Combat, actor, base, race and equipment conditions are supported. Aim and magazine require a provider that knows the value. |
| When it changes | Actor events, a bounded readiness retry and explicit refresh requests. A reload compiles a replacement table before swapping it in. Invalid edits keep the previous table. |
| Compatibility | Existing F4SE plugins, HKX packs, alternative-clip hooks, annotation replacement, the FO4 overlay and third-party FO4 plugin APIs do not transfer to this runtime. There is no general filename interceptor or automatic camera or weapon adapter. |

## Start here

1. Build the [native module and scripts](Starfield/BUILD.md).
2. Follow the [pack contract](Starfield/AUTHORING.md) to create a registered alternate set for your own actor. Keep the baseline available.
3. Test in a separate profile with a second, unmodified reference of the same base. Watch the motion, transitions and return to baseline. Confirm that saving, restarting and loading preserves the intended state.

The Rust selector can be tested independently with `cargo test --locked --offline --manifest-path Starfield/engine/Cargo.toml`. It has no runtime crate dependencies.

## Lineage

Based on the behavior of [DCC Studios’ Fallout 4 Open Animation Replacer v1.1.17](https://github.com/DCCStudios/F4-OpenAnimationReplacer/tree/f7e0df99247176f01858d2c9303128814b6ae2dc). The Starfield implementation is under [Starfield/](Starfield/). The root CMake project, historical source, assets and documentation outside that directory still target Fallout 4. Use the [upstream Fallout 4 project](https://github.com/DCCStudios/F4-OpenAnimationReplacer) for that game.

The port was undertaken with the original author's permission. Existing code and dependencies retain their respective terms. This branch grants no additional redistribution rights to upstream software, Starfield assets or third-party packs.
