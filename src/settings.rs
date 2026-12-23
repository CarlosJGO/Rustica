use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use slint::{
    CloseRequestResponse, ComponentHandle, ModelRc, PlatformError, SharedString, Timer, VecModel,
};

use crate::{AppWindow, Player, SettingsWindow, config, player::Shared};

type Slot = Rc<RefCell<Option<SettingsWindow>>>;

pub fn connect(app: &AppWindow, controller: &Shared, background: bool) {
    let slot = Slot::default();

    app.window().on_close_requested({
        let slot = slot.clone();
        move || {
            close(&slot);
            if !background {
                let _ = slint::quit_event_loop();
            }
            CloseRequestResponse::HideWindow
        }
    });

    let controller = controller.clone();
    app.global::<Player>().on_open_settings(move || {
        if slot.borrow().is_some() {
            return;
        }
        match open(&controller, &slot) {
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
    Timer::single_shot(Duration::ZERO, move || {
        slot.borrow_mut().take();
    });
}

fn open(controller: &Shared, slot: &Slot) -> Result<SettingsWindow, PlatformError> {
    let window = SettingsWindow::new()?;
    show_folders(&window, controller.borrow().folders());
    if let Some(path) = controller.borrow().wallpaper() {
        window.set_wallpaper_path(text(path));
    }
    let place = Rc::new(RefCell::new(config::home()));
    browse(&window, &place.borrow());

    window.on_browse_into({
        let weak = window.as_weak();
        let place = place.clone();
        move |index| {
            let Some(window) = weak.upgrade() else { return };
            let mut place = place.borrow_mut();
            if let Some(name) = folders_in(&place).get(index as usize) {
                place.push(name);
                browse(&window, &place);
            }
        }
    });

    window.on_browse_up({
        let weak = window.as_weak();
        let place = place.clone();
        move || {
            let Some(window) = weak.upgrade() else { return };
            let mut place = place.borrow_mut();
            if place.pop() {
                browse(&window, &place);
            }
        }
    });

    window.on_add_folder({
        let weak = window.as_weak();
        let controller = controller.clone();
        move || {
            let Some(window) = weak.upgrade() else { return };
            let folder = place.borrow().clone();
            let mut folders = controller.borrow().folders().to_vec();
            if folders.iter().any(|known| folder.starts_with(known)) {
                return window.set_message("Esa carpeta ya está incluida".into());
            }
            folders.retain(|known| !known.starts_with(&folder));
            folders.push(folder);
            show_folders(&window, &folders);
            window.set_message("".into());
            controller.borrow_mut().set_folders(folders);
        }
    });

    window.on_remove_folder({
        let weak = window.as_weak();
        let controller = controller.clone();
        move |index| {
            let Some(window) = weak.upgrade() else { return };
            let mut folders = controller.borrow().folders().to_vec();
            if (index as usize) < folders.len() {
                folders.remove(index as usize);
                show_folders(&window, &folders);
                controller.borrow_mut().set_folders(folders);
            }
        }
    });

    window.on_set_wallpaper({
        let weak = window.as_weak();
        let controller = controller.clone();
        move |path| {
            let Some(window) = weak.upgrade() else { return };
            let path = Some(path.trim())
                .filter(|path| !path.is_empty())
                .map(expand);
            let message = match controller.borrow_mut().set_wallpaper(path) {
                Ok(()) => "",
                Err(_) => "No se pudo abrir esa imagen",
            };
            window.set_message(message.into());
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

fn browse(window: &SettingsWindow, place: &Path) {
    window.set_place(text(place));
    window.set_entries(list(folders_in(place).iter().map(|name| text(name))));
}

fn show_folders(window: &SettingsWindow, folders: &[PathBuf]) {
    window.set_folders(list(folders.iter().map(|folder| text(folder))));
}

fn list(items: impl Iterator<Item = SharedString>) -> ModelRc<SharedString> {
    ModelRc::new(items.collect::<VecModel<_>>())
}

fn text(path: &Path) -> SharedString {
    path.to_string_lossy().as_ref().into()
}

fn expand(path: &str) -> PathBuf {
    match path.strip_prefix("~/") {
        Some(rest) => config::home().join(rest),
        None => path.into(),
    }
}

fn folders_in(place: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(place) else {
        return Vec::new();
    };
    let mut names: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| PathBuf::from(entry.file_name()))
        .filter(|name| !name.to_string_lossy().starts_with('.'))
        .collect();
    names.sort_by_cached_key(|name| name.to_string_lossy().to_lowercase());
    names
}
