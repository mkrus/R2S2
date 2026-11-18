slint::include_modules!();

mod app;
mod rich_text;

fn main() -> anyhow::Result<()> {
    env_logger::init();
    app::run()
}
