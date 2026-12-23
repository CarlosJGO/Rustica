mod demo;
mod settings;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let app = AppWindow::new()?;
    slint::set_xdg_app_id("rustica")?;
    demo::connect(&app);
    settings::connect(&app);
    app.run()
}
