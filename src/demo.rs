use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::{AppWindow, PlayOrder, Player, Song, SortBy};

const SONGS: [(&str, &str); 14] = [
    ("Canción de prueba uno", "Artista A"),
    ("Canción de prueba dos", "Artista A"),
    (
        "Un título bastante más largo de lo normal para comprobar el recorte del texto",
        "Artista B con un nombre también largo",
    ),
    ("Canción de prueba cuatro", "Artista C"),
    ("Canción de prueba cinco", "Artista C"),
    ("Canción de prueba seis", "Artista D"),
    ("フレデリック オドループ", "Artista E"),
    ("Canción de prueba ocho", "Artista F"),
    ("Canción de prueba nueve", "Artista F"),
    ("Canción de prueba diez", "Artista G"),
    ("Canción de prueba once", "Artista H"),
    ("Canción de prueba doce", "Artista I"),
    ("Canción de prueba trece", "Artista J"),
    ("Canción de prueba catorce", "Artista K"),
];

fn select(player: &Player, index: i32) {
    let songs = player.get_songs();
    let count = songs.row_count() as i32;
    let index = index.rem_euclid(count);
    let upcoming = (index + 1) % count;
    player.set_current(songs.row_data(index as usize).unwrap_or_default());
    player.set_upcoming(songs.row_data(upcoming as usize).unwrap_or_default());
    player.set_current_index(index);
    player.set_progress(0.0);
}

fn with(app: &AppWindow, action: impl Fn(&Player) + 'static) -> impl Fn() + 'static {
    let weak = app.as_weak();
    move || {
        if let Some(app) = weak.upgrade() {
            action(&app.global::<Player>());
        }
    }
}

fn with_value<T>(app: &AppWindow, action: impl Fn(&Player, T) + 'static) -> impl Fn(T) + 'static {
    let weak = app.as_weak();
    move |value| {
        if let Some(app) = weak.upgrade() {
            action(&app.global::<Player>(), value);
        }
    }
}

pub fn connect(app: &AppWindow) {
    let player = app.global::<Player>();
    let songs: VecModel<Song> = SONGS
        .iter()
        .map(|(title, artist)| Song {
            title: (*title).into(),
            artist: (*artist).into(),
            ..Default::default()
        })
        .collect();
    player.set_songs(ModelRc::new(songs));
    select(&player, 0);
    player.set_progress(0.35);

    player.on_play(with_value(app, |player, index| {
        select(player, index);
        player.set_playing(true);
    }));
    player.on_toggle_play(with(app, |player| {
        player.set_playing(!player.get_playing())
    }));
    player.on_next(with(app, |player| {
        select(player, player.get_current_index() + 1)
    }));
    player.on_previous(with(app, |player| {
        select(player, player.get_current_index() - 1)
    }));
    player.on_seek(with_value(app, |player, progress| {
        player.set_progress(progress)
    }));
    player.on_seek_by(with_value(app, |player, seconds: i32| {
        player.set_progress((player.get_progress() + seconds as f32 / 200.0).clamp(0.0, 1.0));
    }));
    player.on_set_volume(with_value(app, |player, volume| player.set_volume(volume)));
    player.on_cycle_order(with(app, |player| {
        player.set_order(match player.get_order() {
            PlayOrder::Sequential => PlayOrder::Shuffle,
            PlayOrder::Shuffle => PlayOrder::Sequential,
        });
    }));
    player.on_cycle_repeats(with(app, |player| {
        player.set_repeats((player.get_repeats() + 1) % 4)
    }));
    player.on_cycle_sort(with(app, |player| {
        player.set_sort_by(match player.get_sort_by() {
            SortBy::Title => SortBy::Artist,
            SortBy::Artist => SortBy::Modified,
            SortBy::Modified => SortBy::Title,
        });
    }));
}
