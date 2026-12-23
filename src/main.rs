mod audio;
mod bus;
mod config;
mod cover;
mod library;
mod order;
mod player;
mod settings;
mod tray;

use std::sync::Arc;

use bus::{Bus, Outcome};

slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bus = Bus::start(Arc::new(player::dispatch));
    let app = AppWindow::new()?;
    slint::set_xdg_app_id("rustica")?;
    let background = match bus.outcome() {
        Outcome::Ready => true,
        Outcome::Unavailable => false,
        Outcome::AlreadyRunning => return Ok(()),
    };
    let controller = player::connect(&app, bus)?;
    settings::connect(&app, &controller, background);
    app.show()?;
    slint::run_event_loop_until_quit()?;
    controller.borrow_mut().close();
    Ok(())
}
