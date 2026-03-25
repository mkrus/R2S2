slint::include_modules!();

mod app;

fn main() -> anyhow::Result<()> {
    env_logger::init();
    app::run()
}
