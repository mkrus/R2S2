slint::include_modules!();

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let window = MainWindow::new()?;
    window.run()?;
    Ok(())
}
