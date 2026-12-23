use std::{cell::RefCell, path::Path, rc::Rc};

use slint::{
    CloseRequestResponse, ComponentHandle, Image, Model, PlatformError, SharedString, VecModel,
};

use crate::{AppWindow, Player, SettingsWindow};

type Slot = Rc<RefCell<Option<SettingsWindow>>>;

pub fn connect(app: &AppWindow) {
    let slot = Slot::default();
    let folders = Rc::new(VecModel::<SharedString>::default());

    app.window().on_close_requested({
        let slot = slot.clone();
        move || {
            close(&slot);
            CloseRequestResponse::HideWindow
        }
    });

    let weak = app.as_weak();
    app.global::<Player>().on_open_settings(move || {
        let Some(app) = weak.upgrade() else { return };
        if slot.borrow().is_some() {
            return;
        }
        match open(&app, &folders, &slot) {
            Ok(window) => *slot.borrow_mut() = Some(window),
            Err(error) => eprintln!("rustica: no se pudo abrir ajustes: {error}"),
        }
    });
}

fn close(slot: &Slot) {
    if let Some(window) = slot.borrow().as_ref() {
        let _ = window.hide();
    }
    let slot = slot.clone();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        slot.borrow_mut().take();
    });
}

fn open(
    app: &AppWindow,
    folders: &Rc<VecModel<SharedString>>,
    slot: &Slot,
) -> Result<SettingsWindow, PlatformError> {
    let window = SettingsWindow::new()?;
    window.set_folders(folders.clone().into());
    if let Some(path) = app.get_wallpaper().path() {
        window.set_wallpaper_path(path.to_string_lossy().as_ref().into());
    }

    let weak = window.as_weak();
    window.on_add_folder({
        let folders = folders.clone();
        move |path| {
            let path = path.trim();
            let message = if !Path::new(path).is_dir() {
                "Esa carpeta no existe"
            } else if folders.iter().any(|known| known == path) {
                "Esa carpeta ya está en la lista"
            } else {
                folders.push(path.into());
                ""
            };
            if let Some(window) = weak.upgrade() {
                window.set_message(message.into());
            }
        }
    });

    window.on_remove_folder({
        let folders = folders.clone();
        move |index| {
            folders.remove(index as usize);
        }
    });

    let app = app.as_weak();
    let weak = window.as_weak();
    window.on_set_wallpaper(move |path| {
        let (Some(app), Some(window)) = (app.upgrade(), weak.upgrade()) else {
            return;
        };
        let path = path.trim();
        let image = if path.is_empty() {
            Ok(Image::default())
        } else {
            Image::load_from_path(Path::new(path))
        };
        match image {
            Ok(image) => {
                app.set_wallpaper(image);
                window.set_message("".into());
            }
            Err(_) => window.set_message("No se pudo abrir esa imagen".into()),
        }
    });

    window.window().on_close_requested({
        let slot = slot.clone();
        move || {
            close(&slot);
            CloseRequestResponse::HideWindow
        }
    });

    window.show()?;
    Ok(window)
}
