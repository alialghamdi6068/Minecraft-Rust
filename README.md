# Minecraft-Rust

An independent Rust implementation project targeting **Minecraft: Java Edition 1.21.11**.

> Status: foundational storage layer only. This repository is **not yet a playable Minecraft client**.

## Current implementation

- Local launcher account registration and login.
- Email identifier and Minecraft-style game username.
- Passwords are stored as Argon2id password hashes; plaintext passwords are not written to SQLite.
- SQLite persistence with WAL, foreign keys, a 10-second busy timeout, full synchronous durability, secure-delete, schema versioning, and an integrity check at startup.
- Per-user application data directory via the operating system's standard application-data location.
- Unix data directory/file permissions are restricted to the current user.
- Tests for registration, login, persistence, duplicate email, and input validation.

## Offline account meaning

The email and password in this first storage layer are **local launcher credentials**. They do not authenticate with Mojang or Microsoft and do not grant a Minecraft license. The game username is a local profile name. An offline client can connect only to servers that permit offline-mode connections; online-mode servers require legitimate Microsoft authentication, which is not implemented.

## Build and test

Requires Rust 1.85 or newer.

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
```

## Data safety notes

- Never commit the SQLite database, passwords, access tokens, or private game files.
- Keep backups outside the repository and test restoration before relying on them.
- Password hashing protects stored passwords from straightforward disclosure; it does not encrypt the whole database or protect against malware or an already-compromised operating-system account.
- Do not use this local account system as a substitute for Microsoft authentication or a server-side identity provider.

## Planned implementation areas

Protocol and packet codecs, asset/resource-pack handling, rendering, input, world/chunk formats, entities, physics, audio, UI, and multiplayer compatibility are not implemented yet. Each subsystem must be validated against the 1.21.11 behavior before claiming compatibility.
