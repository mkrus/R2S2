fn main() {
    // Element search in window tests needs debug info.
    let debug = std::env::var("PROFILE").is_ok_and(|p| p == "debug");
    // Embed the icons, so a binary that moves to another machine keeps them.
    let config = slint_build::CompilerConfiguration::new()
        .with_debug_info(debug)
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config(".", config).expect("Slint compilation failed");
}
