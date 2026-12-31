# Minecraft-Rust

Independent Rust implementation project targeting Minecraft Java Edition 1.21.11. The current executable is a Windows-oriented desktop launcher shell with local account storage and a Fabric-only version catalog. It is **not yet a playable Minecraft client**.

## Current desktop application
- Native Rust desktop window built with eframe/egui.
- Dark purple visual system, sidebar navigation, dashboard cards and subtle animated elements.
- Arabic UI labels, Windows-friendly app data location, local sign-in and account creation.
- Local account passwords are hashed with Argon2id; SQLite uses WAL, FULL synchronous mode, foreign keys, secure_delete and startup integrity checks.
- Fetches supported Minecraft game versions from the official Fabric Meta API and displays stable versions only.
- Fabric is the only supported mod loader in the product scope; Forge, NeoForge, Quilt and vanilla profile options are intentionally excluded.

## Build on Windows
Install the stable Rust toolchain and the Visual Studio C++ Build Tools (MSVC workload), then run:

```powershell
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release
```

The generated executable is under `target/release/minecraft-rust.exe`.

## Honest implementation status
The UI pages for home, accounts, versions, servers and settings are present. The versions page queries `https://meta.fabricmc.net/v2/versions/game` and filters to stable Fabric-supported game versions. Fabric loader installation, game asset/index resolution, rendering engine, world simulation and Minecraft Java 1.21.11 multiplayer protocol are not implemented yet. Server address input is currently a UI placeholder.

Local launcher credentials are separate from Minecraft authentication. Offline mode can connect only to servers configured to allow offline-mode; online-mode servers require legitimate Microsoft authentication. No authentication bypass is provided.

The SQLite database is not encrypted as a whole. Argon2id protects stored passwords from direct plaintext disclosure, but it does not protect the database from malware or a compromised OS account. Windows file access relies on the current user's AppData permissions; explicit Windows ACL hardening remains future work.

## Project principles
- Rust for all new implementation code.
- Keep the default Git branch as `main`.
- Do not redistribute proprietary Minecraft code or assets. Implement observed behavior and public protocol/file formats independently, and use legally obtained game assets where required.
