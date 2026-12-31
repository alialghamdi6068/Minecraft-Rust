# Minecraft-Rust

A Windows-first Minecraft Java launcher with a native Rust performance-engineering project for Minecraft Java Edition 1.21.11.

The goal is to preserve the original Minecraft Java game, Fabric ecosystem, worlds and server compatibility while moving carefully selected batch-processing hot paths into native Rust. This is **not** a replacement Minecraft engine.

## Desktop launcher
- Native Rust desktop application built with eframe/egui.
- Dark purple visual system, sidebar navigation, dashboard cards and subtle animated elements.
- Arabic UI labels, Windows-friendly app data location, local sign-in and account creation.
- Local account passwords are hashed with Argon2id; SQLite uses WAL, FULL synchronous mode, foreign keys, secure_delete and startup integrity checks.
- Fetches stable Minecraft game versions from the official Fabric Meta API.
- Persistent launcher settings for Java path, memory limits and selected version.
- Saved server list with host/port validation; actual network connection remains unavailable.
- Fabric installation pipeline downloads the official client JAR, Minecraft libraries, asset index and assets, plus a stable Fabric Loader profile and libraries. Downloads are SHA-1 checked when upstream metadata provides a checksum.

## Native Rust performance layer
- The main Rust library is built as both an ordinary Rust library and a Windows-loadable JNI DLL.
- A batch 16×16×16 opaque-voxel face-visibility kernel is implemented in Rust.
- The JNI entry point accepts one immutable 4096-byte opacity snapshot and returns six face-visibility bits per voxel.
- A separate Fabric client mod under `fabric-mod/` targets Minecraft 1.21.11 and loads the bundled native DLL on Windows x86_64.
- The Fabric mod runs a startup JNI self-test and safely continues without the native library if loading fails.

**Current limitation:** the native kernel is not yet connected to Minecraft's live chunk mesher or Sodium's renderer. Therefore this revision does not claim an FPS increase. The next engineering milestone is a renderer-specific integration with vanilla and Sodium compatibility, benchmarked against the unmodified renderer for image correctness, average FPS, 1% lows, CPU time and memory use.

## Build the launcher and Rust library on Windows

Requirements: stable Rust, Visual Studio C++ Build Tools (MSVC workload).

```powershell
cargo fmt --all -- --check
cargo test --all-targets --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --all-targets
```

The desktop executable is under `target/release/minecraft-rust.exe`; the native DLL is `target/release/minecraft_rust.dll`.

## Build the Fabric bridge mod

Requirements: JDK 21, Gradle 9.2+, Rust stable and the MSVC toolchain.

```powershell
cd fabric-mod
gradle build
```

The remapped Fabric mod JAR is written to `fabric-mod/build/libs/`. Its Gradle build invokes Cargo in the repository root and embeds the Windows x86_64 native DLL.

## Compatibility and security
- Minecraft Java 1.21.11 and Fabric only in the current target.
- Fabric Loader is required. The native bridge is currently Windows x86_64 only.
- The mod does not replace Minecraft classes or redistribute proprietary game code/assets.
- The JNI kernel only accepts a copied immutable block-opacity snapshot; renderer integration must preserve Minecraft's rendering semantics, transparent block rules, neighbor-section boundaries and Sodium compatibility.
- Offline launcher profiles are local identities only. Online-mode servers require legitimate Microsoft authentication; no authentication bypass is provided.
- Saved server entries are bookmarks only; connection is not implemented.
- The SQLite database is not encrypted as a whole. Argon2id protects stored passwords from direct plaintext disclosure, but not from malware or a compromised OS account.

## Project principles
- Rust for native performance routines and launcher implementation.
- Keep the default Git branch as `main`.
- Preserve the original Minecraft Java client and public compatibility contracts.
- Do not redistribute proprietary Minecraft code or assets. Use legally obtained game assets.
