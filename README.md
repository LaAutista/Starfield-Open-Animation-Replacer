![Starfield Open Animation Replacer](docs/art/wordmark.svg)

[Build the plugin](docs/BUILD.md) · [Create a pack](docs/AUTHORING.md) · [Check a pack](docs/CHECKING.md) · [Example rules](examples/rules/SFOAR/Workshop) · [Porting guide](docs/PORTING.md)

**Starfield Open Animation Replacer (SFOAR)** is an SFSE plugin that lets mod authors change an individual actor’s animation set using JSON rules. Two actors can share a base, race and skeleton while performing different idles.

## One actor, two states

A workshop robot gestures while it talks. A second robot of the same model keeps its usual idle. When combat starts, the first robot returns to its normal stance. The pack expresses that behavior with two rules.

| Priority | When the rule matches | Animation set |
| ---: | --- | --- |
| [200](examples/rules/SFOAR/Workshop/20-Combat/config.json) | The participating actor enters combat | Original |
| [100](examples/rules/SFOAR/Workshop/10-Idle/config.json) | The designated robot is in its third-person graph | Talking idle |
| — | Neither rule matches | Original |

The highest matching priority wins. SFOAR applies the selected keyword to the participating reference and asks Starfield to switch sets. The game handles motion, blending and events. Other actors keep their own state.

## Getting started

**Players** need the plugin, its scripts and a compatible animation pack. This repository currently ships source and sample rules. The examples refer to a separate test master. Installing the JSON alone will not change any animations.

**Pack authors** can follow the [authoring guide](docs/AUTHORING.md) to register a baseline and an alternate set, opt in an actor and write conditions. The [porting guide](docs/PORTING.md) explains which ideas carry over from earlier OAR packs.

**Developers** can run the selector tests offline with [Rust](https://www.rust-lang.org/) and follow the [build guide](docs/BUILD.md) to produce the x64 DLL and scripts.

```sh
cargo test --manifest-path engine/Cargo.toml --locked --offline --release
```

## Runtime target

| Component | Target |
| --- | --- |
| Starfield | Steam 1.16.244.0 for Windows x64 |
| [Starfield Script Extender](https://sfse.silverlock.org/) | 0.2.21 |
| Address Library for SFSE Plugins | v22 with `versionlib-1-16-244-0.bin` |
| Visual C++ runtime | x64 |

The [Rust selector](engine/src/lib.rs) evaluates conditions. The [native SFSE integration](native) resolves forms and binds the API. The [actor script](papyrus/SFOAR_Actor.psc) reacts to game events and requests set changes without a polling loop.

## Credits

This port builds on [DCC Studios’ Open Animation Replacer](https://github.com/DCCStudios/F4-OpenAnimationReplacer) with permission from the original author. See [lineage and distribution](docs/PORTING.md#lineage-and-distribution) for attribution and scope.
