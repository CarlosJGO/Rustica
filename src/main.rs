mod audio;
mod config;
mod cover;
mod library;
mod order;
mod player;
mod settings;

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = AppWindow::new()?;
    slint::set_xdg_app_id("rustica")?;
    let controller = player::connect(&app)?;
    settings::connect(&app, &controller);
    app.run()?;
    controller.borrow_mut().close();
    Ok(())
}
