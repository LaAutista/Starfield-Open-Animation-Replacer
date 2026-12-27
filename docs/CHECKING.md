# Check a Starfield animation pack

[Project home](../README.md) · [Pack contract](AUTHORING.md) · [Porting guide](PORTING.md)

Use these two read-only tools before launching a test profile. They answer different questions.

| Tool | Input | What it checks |
| --- | --- | --- |
| [sfoar-check](../tools/sfoar-check) | An unpacked Data folder and its full masters | Rule syntax, form types, persistent actor references, keyword membership and the result for an actor snapshot |
| [sfoar-paths](../tools/sfoar-paths) | A self-contained general BA2 with two registered animation folders | Selected paths, registered identities, frame counts, sidecar events and fallback paths |

## Build

Run from the repository root with Rust 2024 on x86-64. Both tools have locked dependencies. Add `--offline` to Cargo commands if you already have those packages cached.

```sh
cargo build --locked --release --manifest-path tools/sfoar-check/Cargo.toml
cargo build --locked --release --manifest-path tools/sfoar-paths/Cargo.toml
```

With the default target directories, each executable is under its own `target/release` folder. These tools run on the development machine. Keep them out of the game's Data folder.

## Test a decision

Point `DATA` at the folder containing `SFSE/Plugins/SFOAR`. Supply extra master directories with `--include` if needed. Each referenced full master should appear once.

```sh
CHECK=tools/sfoar-check/target/release/sfoar-check
"$CHECK" "$DATA"
```

The first run assigns temporary slots to the referenced masters. Use those slots when giving a sample. For example, if the sample workshop master were assigned slot 01, the first command below would request the alternate keyword and the second would return to baseline.

```sh
"$CHECK" "$DATA" --sample 01000903,01000900,01000904,01000A02,3,0,80,6,FFFFFFFF
"$CHECK" "$DATA" --sample 01000903,01000900,01000904,01000A02,3,0,81,6,FFFFFFFF
```

All nine fields are hexadecimal. Supply actor, base, race, group, view, weapon, [flags](AUTHORING.md#api-and-lifetime), level and magazine in that order. Use `FFFFFFFF` for an unknown numeric sample. The examples require the matching records. The JSON samples alone do not contain a master.

## Follow a path through the archive

Here the original folder is `Base` and the alternate is `Alternate`. Replace the graph, actor and folder names with the ones in your pack. List every changed AF once, relative to the actor's Animations directory.

```sh
PATHS=tools/sfoar-paths/target/release/sfoar-paths
"$PATHS" "$DATA/Example - Main.ba2" \
  --graph 'AnimTextData/Tables/Graphs/Example.agx' \
  --base 'Actors/Worker/Animations/Base' \
  --overlay 'Actors/Worker/Animations/Alternate' \
  --allow 'Base/Idle.af' --allow 'Base/Relaxed_Idle.af' \
  --request 'Base/Relaxed_Idle.af'
```

Use `--table` to see every inherited and replaced path. An alias means the same motion bytes also occur under another registered name. When testing, make sure the observed movement follows your condition consistently.

The archive check supports general BA2 v2, ordinary AF v5 with a header at byte 40, a common skeleton span and unchanged AFX sidecars. The graph and sibling folders must match the declared registration order. The tool reads the file, offset, dynamic idle and stance tables. It checks table presence and format and compares the file lists. It does not regenerate the stance, retarget motion or validate the active race row.

## Before calling a pack ready

Confirm the winning files in the actual profile, inspect the skeleton and motion in a viewer, then run the [two-actor gameplay checks](PORTING.md#test-a-pack). A correct route on disk cannot prove a smooth transition in the game.

The tools depend on [miniz_oxide](https://crates.io/crates/miniz_oxide) and [adler2](https://crates.io/crates/adler2). The archive checker also uses [roxmltree](https://crates.io/crates/roxmltree) and [memchr](https://crates.io/crates/memchr). Keep the applicable dependency notices with any binary distributions.
