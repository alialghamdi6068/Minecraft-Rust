package dev.ali.mcrust;

import net.fabricmc.loader.api.FabricLoader;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;

final class NativeBridge {
    private static volatile boolean available;

    private NativeBridge() {}

    static boolean initialize() {
        if (available) return true;
        if (!System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("windows")) return false;
        String arch = System.getProperty("os.arch", "").toLowerCase(Locale.ROOT);
        if (!arch.equals("amd64") && !arch.equals("x86_64")) return false;

        String resource = "/native/windows-x86_64/minecraft_rust.dll";
        try (InputStream input = NativeBridge.class.getResourceAsStream(resource)) {
            if (input == null) return false;
            Path nativeDir = FabricLoader.getInstance().getGameDir().resolve("minecraft-rust").resolve("native");
            Files.createDirectories(nativeDir);
            Path library = nativeDir.resolve("minecraft_rust.dll");
            Files.copy(input, library, java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            System.load(library.toAbsolutePath().toString());

            byte[] emptySection = new byte[4096];
            byte[] result = visibleFaces(emptySection);
            available = result != null && result.length == 4096;
            return available;
        } catch (IOException | LinkageError | SecurityException error) {
            MinecraftRustClient.LOGGER.warn("Could not initialize the Rust native bridge.", error);
            return false;
        }
    }

    /**
     * Processes one immutable 16x16x16 binary opacity snapshot.
     * Input and output contain 4096 bytes; output uses six low bits per voxel.
     * This kernel is not yet wired into Minecraft's chunk mesher.
     */
    static native byte[] visibleFaces(byte[] opaqueVoxels);
}
