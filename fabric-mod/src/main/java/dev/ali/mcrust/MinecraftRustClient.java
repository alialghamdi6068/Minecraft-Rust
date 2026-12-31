package dev.ali.mcrust;

import net.fabricmc.api.ClientModInitializer;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class MinecraftRustClient implements ClientModInitializer {
    public static final String MOD_ID = "minecraft_rust_performance";
    public static final Logger LOGGER = LoggerFactory.getLogger(MOD_ID);

    @Override
    public void onInitializeClient() {
        if (NativeBridge.initialize()) {
            LOGGER.info("Minecraft-Rust native library loaded; batch voxel kernel self-test passed.");
        } else {
            LOGGER.warn("Minecraft-Rust native library unavailable. The game will continue without native acceleration.");
        }
    }
}
