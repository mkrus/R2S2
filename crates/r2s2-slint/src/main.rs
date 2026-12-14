slint::include_modules!();

mod app;
mod rich_text;
#[cfg(test)]
mod ui_test;

fn main() -> anyhow::Result<()> {
    env_logger::init();
    app::run()
}
