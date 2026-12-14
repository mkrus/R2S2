slint::include_modules!();

mod actions;
mod app;
mod layout;
mod rich_text;
mod ui_state;
#[cfg(test)]
mod ui_test;

fn main() -> anyhow::Result<()> {
    env_logger::init();
    app::run()
}
