# Minecraft-Rust Performance Bridge

Client-only Fabric mod for Minecraft Java 1.21.11. It loads the Windows x86_64
native library built from the parent Rust project and runs a startup JNI
self-test.

## Build (Windows)

Requirements:
- JDK 21
- Rust stable with the MSVC toolchain
- Gradle 9.2 or newer (Loom 1.14 requires Gradle 9.2)

From this directory:

```powershell
gradle build
```

The remapped mod JAR is written to `build/libs/`. The Gradle task invokes
`cargo build --release --lib` in the repository root and embeds
`minecraft_rust.dll` into the JAR. At runtime the DLL is extracted to the
game directory's `minecraft-rust/native` folder before it is loaded.

## Native kernel status

The Rust library currently implements a batch 16³ opaque-voxel face-visibility
kernel and tests its JNI boundary at startup. Section boundary faces are kept
visible because neighboring-section visibility must be resolved by the caller.

**Important:** this bridge is a foundation, not yet an FPS optimization in the
live renderer. It is not connected to vanilla's or Sodium's chunk mesher, so
the current mod must not claim an FPS increase. The next integration step is a
renderer-specific adapter with correctness tests and Sodium compatibility.
