# Build the Starfield plugin

Work in this directory. This is the development source for the Starfield runtime. The repository's original root CMake build still targets F4SE.

## Rust selector

Use a Rust 2024 toolchain on x86-64. The selector is a bounded, no-std library. It owns no game objects. The SFSE and CommonLibSF integration is C++ because the engine and VM interfaces use their C++ ABI. Papyrus gathers an actor snapshot and requests a switch on events. There is no per-frame script.

```sh
cargo fmt --manifest-path engine/Cargo.toml -- --check
cargo test --manifest-path engine/Cargo.toml --locked --offline --release
cargo clippy --manifest-path engine/Cargo.toml --locked --offline --release --all-targets -- -D warnings
```

## Reproduce the Windows x64 DLL on Linux

The tested development host used Python 3.14, Git, a C++23 host compiler, rustc 1.100.1 and LLVM 23.1.7 with the Windows COFF backend. It needs clang-cl, llc, lld-link, llvm-lib, llvm-nm and llvm-readobj on PATH. Use a matching major version of LLVM for rustc and llc. You can check the LLVM version with `rustc -Vv`.

Supply the following tools and sources yourself. The script works offline and rejects dirty dependency trees or different revisions.

* [CommonLibSF](https://github.com/libxse/commonlibsf/tree/9d090c4c521f4f2c1aa00bb05923c380d47ae596) with [commonlib-shared](https://github.com/libxse/commonlib-shared/tree/9fbb74d628134ab4ea3a3cf5c0ed3f7eeabbd01d) checked out in `lib/commonlib-shared`. See its [license](https://github.com/libxse/commonlibsf/blob/9d090c4c521f4f2c1aa00bb05923c380d47ae596/COPYING) and [exceptions](https://github.com/libxse/commonlibsf/blob/9d090c4c521f4f2c1aa00bb05923c380d47ae596/EXCEPTIONS).
* [spdlog](https://github.com/gabime/spdlog/tree/486b55554f11c9cccc913e11a87085b2a91f706f) at the pinned revision.
* The original `sfse/PluginAPI.h` from [SFSE](https://sfse.silverlock.org/) 0.2.21. Preserve its line endings. Its SHA-256 is `10b834f1490b12fcab965d9c7a49f87bac3a102ed0f25a71611d499bd506c442`.
* A licensed x64 Microsoft CRT and Windows SDK in the xwin splat layout. Include `crt/include`, `crt/lib/x86_64`, `sdk/include/{ucrt,shared,um,winrt}` and `sdk/lib/{ucrt,um}/x86_64` under one root.

Pass a fresh output directory. All compiler outputs and the temporary SDK header are written there.

```sh
python3 -IB build.py --sdk "$SDK" --commonlib "$COMMONLIBSF" \
  --spdlog "$SPDLOG" --sfse-header "$SFSE_HEADER" --out build/win64
```

The build runs a mock session test, emits Win64-compatible code from the integer-only Rust module, checks its external symbols, compiles the C++ host and verifies both SFSE exports. The DLL goes to `build/win64/SFOAR.dll`. This process does not install a mod or start a game.

## Scripts and test profile

Compile [SFOAR_API.psc](papyrus/SFOAR_API.psc) and [SFOAR_Actor.psc](papyrus/SFOAR_Actor.psc) with the Starfield Creation Kit Papyrus compiler. The tested compiler is 4.7.0.5. Use the matching `Starfield_Papyrus_Flags.flg` and import paths for both this `papyrus` directory and the official Starfield script sources. Place the resulting PEX files in `Data/Scripts`.

Install the DLL under `Data/SFSE/Plugins`, alongside the matching `versionlib-1-16-244-0.bin` from the v22 Address Library. Use the x64 Visual C++ runtime and SFSE 0.2.21 with Steam 1.16.244.0. Install an authored [pack](AUTHORING.md) in a separate mod profile. Use the SFSE loader. Check `Documents/My Games/Starfield/SFSE/Logs/SFOAR.log` for startup, rule count and native registration. A positive registration log alone cannot establish visible playback.

Keep the dependency notices and meet applicable source obligations if distributing an integrated binary. This branch supplies source only.
