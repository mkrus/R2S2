fn main() {
    // Element search in window tests needs debug info.
    let debug = std::env::var("PROFILE").is_ok_and(|p| p == "debug");
    let config = slint_build::CompilerConfiguration::new().with_debug_info(debug);
    slint_build::compile_with_config(".", config).expect("Slint compilation failed");
}
