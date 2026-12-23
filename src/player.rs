use std::{
    cell::RefCell,
    collections::HashMap,
    io,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, mpsc::Sender},
    thread,
    time::Duration,
};

use slint::{ComponentHandle, Image, SharedString, Timer, TimerMode, VecModel, Weak};

use crate::{
    AppWindow, PlayOrder, Player, Row, Song as Card, SortBy,
    audio::{Engine, State, Voice},
    config::{Config, Paths, Sort},
    cover::{self, Pixels, Request},
    library::{self, Library, Session, Song},
    order::Order,
};

const CROSSFADE: u32 = 4000;
const CHANGE: u32 = 900;
const PAUSE: u32 = 350;
const SEEK: u32 = 120;
const TICK: Duration = Duration::from_millis(200);
const SAVE_EVERY: u32 = 50;
const RELEASE_AFTER: Duration = Duration::from_secs(10);
const WALLPAPER_LIMIT: u32 = 1920;

type Shared = Rc<RefCell<Controller>>;

pub struct Controller {
    app: Weak<AppWindow>,
    paths: Paths,
    config: Config,
    library: Library,
    engine: Engine,
    covers: Sender<Request>,
    scanner: Sender<Vec<PathBuf>>,
    songs: Vec<Song>,
    places: HashMap<i32, usize>,
    rows: Rc<VecModel<Row>>,
    order: Order,
    query: String,
    current: Option<Song>,
    voice: Option<Arc<Voice>>,
    leaving: Option<Arc<Voice>>,
    leaving_duration: u32,
    playing: bool,
    position: u32,
    plays: u8,
    failures: usize,
    deck: bool,
    ticks: u32,
    clock: Timer,
    release: Timer,
    save_config: Timer,
}

pub fn connect(app: &AppWindow) -> Result<Shared, Box<dyn std::error::Error>> {
    let paths = Paths::prepare()?;
    let config = Config::load(&paths.config);
    let library = Library::open(&paths.database)?;

    let weak = app.as_weak();
    let covers = cover::loader(paths.covers.clone(), move |id, large, small| {
        let _ = weak.upgrade_in_event_loop(move |app| show_cover(&app, id, large, small));
    });
    let weak = app.as_weak();
    let scanner = library::scanner(paths.database.clone(), paths.covers.clone(), move || {
        let _ = weak.upgrade_in_event_loop(|app| {
            app.global::<Player>().invoke_library_changed();
        });
    });

    let rows = Rc::new(VecModel::default());
    app.global::<Player>().set_songs(rows.clone().into());

    let mut controller = Controller {
        app: app.as_weak(),
        engine: Engine::new(config.volume),
        paths,
        config,
        library,
        covers,
        scanner,
        songs: Vec::new(),
        places: HashMap::new(),
        rows,
        order: Order::default(),
        query: String::new(),
        current: None,
        voice: None,
        leaving: None,
        leaving_duration: 0,
        playing: false,
        position: 0,
        plays: 0,
        failures: 0,
        deck: false,
        ticks: 0,
        clock: Timer::default(),
        release: Timer::default(),
        save_config: Timer::default(),
    };
    controller.restore();
    let shared = Rc::new(RefCell::new(controller));
    bind(app, &shared);
    Ok(shared)
}

fn bind(app: &AppWindow, shared: &Shared) {
    let player = app.global::<Player>();
    macro_rules! on {
        ($event:ident, |$controller:ident $(, $value:ident : $kind:ty)?| $body:expr) => {{
            let shared = shared.clone();
            player.$event(move |$($value: $kind)?| {
                let $controller = &mut *shared.borrow_mut();
                $body;
            });
        }};
    }
    on!(on_play, |it, id: i32| it.play(id));
    on!(on_enqueue, |it, id: i32| it.enqueue(id));
    on!(on_toggle_play, |it| it.toggle());
    on!(on_next, |it| it.next());
    on!(on_previous, |it| it.previous());
    on!(on_seek, |it, progress: f32| it.seek_to(progress));
    on!(on_seek_by, |it, seconds: i32| it.seek_by(seconds));
    on!(on_set_volume, |it, volume: f32| it.set_volume(volume));
    on!(on_cycle_order, |it| it.cycle_order());
    on!(on_cycle_repeats, |it| it.cycle_repeats());
    on!(on_cycle_sort, |it| it.cycle_sort());
    on!(on_search, |it, query: SharedString| it.search(&query));
    on!(on_library_changed, |it| it.reload());

    let weak = Rc::downgrade(shared);
    let controller = shared.borrow();
    controller.clock.start(TimerMode::Repeated, TICK, {
        let weak = weak.clone();
        move || {
            if let Some(shared) = weak.upgrade() {
                shared.borrow_mut().tick();
            }
        }
    });
    controller.clock.stop();
    controller
        .release
        .start(TimerMode::SingleShot, RELEASE_AFTER, {
            let weak = weak.clone();
            move || {
                if let Some(shared) = weak.upgrade() {
                    shared.borrow_mut().release();
                }
            }
        });
    controller.release.stop();
    controller
        .save_config
        .start(TimerMode::SingleShot, Duration::from_secs(1), move || {
            if let Some(shared) = weak.upgrade() {
                shared.borrow().write_config();
            }
        });
    controller.save_config.stop();
}

fn show_cover(app: &AppWindow, id: i32, large: Pixels, small: Pixels) {
    let player = app.global::<Player>();
    let fill = |mut card: Card| {
        card.cover = Image::from_rgb8(large.clone());
        card.thumb = Image::from_rgb8(small.clone());
        card
    };
    if player.get_song_a().id == id {
        player.set_song_a(fill(player.get_song_a()));
    }
    if player.get_song_b().id == id {
        player.set_song_b(fill(player.get_song_b()));
    }
    if player.get_upcoming().id == id {
        player.set_upcoming(fill(player.get_upcoming()));
    }
}

impl Controller {
    fn restore(&mut self) {
        self.show_options();
        self.load_wallpaper();
        self.load_songs();
        self.order.set_shuffle(self.config.shuffle);
        let queue = self.library.queue().unwrap_or_default();
        for id in queue {
            if self.places.contains_key(&id) {
                self.order.enqueue(id);
            }
        }
        if let Ok(Some(session)) = self.library.session()
            && let Some(song) = self.find(session.song).cloned()
        {
            self.order.select(song.id);
            self.position = session.position.min(song.duration);
            self.show_song(&song);
            self.current = Some(song);
            self.show_progress();
        }
        self.show_upcoming();
        self.rescan();
    }

    fn with<T>(&self, action: impl FnOnce(&Player) -> T) -> Option<T> {
        self.app
            .upgrade()
            .map(|app| action(&app.global::<Player>()))
    }

    fn find(&self, id: i32) -> Option<&Song> {
        self.places.get(&id).map(|place| &self.songs[*place])
    }

    fn load_songs(&mut self) {
        match self.library.songs() {
            Ok(songs) => self.songs = songs,
            Err(error) => eprintln!("rustica: no se pudo cargar la biblioteca: {error}"),
        }
        self.arrange();
    }

    fn arrange(&mut self) {
        library::sort(&mut self.songs, self.config.sort);
        self.places = self
            .songs
            .iter()
            .enumerate()
            .map(|(place, song)| (song.id, place))
            .collect();
        self.order
            .set_list(self.songs.iter().map(|song| song.id).collect());
        self.show_list();
    }

    fn reload(&mut self) {
        self.load_songs();
        if let Some(song) = self.current.as_ref().and_then(|song| self.find(song.id)) {
            self.current = Some(song.clone());
        }
        self.show_upcoming();
    }

    fn show_list(&self) {
        let query = library::fold(&self.query);
        let words: Vec<&str> = query.split_whitespace().collect();
        let row = |song: &Song| Row {
            id: song.id,
            title: song.title.clone(),
            artist: song.artist.clone(),
        };
        let mut rows = Vec::with_capacity(self.songs.len());
        let mut rest = Vec::new();
        for song in &self.songs {
            if song.matches(&words) {
                rows.push(row(song));
            } else {
                rest.push(row(song));
            }
        }
        let matches = rows.len() as i32;
        rows.append(&mut rest);
        self.rows.set_vec(rows);
        self.with(|player| {
            player.set_matches(matches);
            player.set_searching(!words.is_empty());
        });
    }

    fn show_options(&self) {
        let config = &self.config;
        self.with(|player| {
            player.set_volume(config.volume);
            player.set_repeats(config.repeats.into());
            player.set_order(if config.shuffle {
                PlayOrder::Shuffle
            } else {
                PlayOrder::Sequential
            });
            player.set_sort_by(match config.sort {
                Sort::Title => SortBy::Title,
                Sort::Artist => SortBy::Artist,
                Sort::Modified => SortBy::Modified,
            });
        });
    }

    fn card(&self, song: &Song, player: &Player) -> Card {
        let ready = [
            player.get_upcoming(),
            player.get_song_a(),
            player.get_song_b(),
        ]
        .into_iter()
        .find(|card| card.id == song.id && card.cover.size().width > 0);
        let mut card = Card {
            id: song.id,
            title: song.title.clone(),
            artist: song.artist.clone(),
            ..Card::default()
        };
        if let Some(ready) = ready {
            card.cover = ready.cover;
            card.thumb = ready.thumb;
        } else if let Some(cover) = &song.cover {
            let _ = self.covers.send(Request {
                id: song.id,
                song: song.path.clone(),
                cover: cover.clone(),
            });
        }
        card
    }

    fn show_song(&self, song: &Song) {
        self.with(|player| {
            let card = self.card(song, player);
            if self.deck {
                player.set_song_b(card);
            } else {
                player.set_song_a(card);
            }
            player.set_deck_b(self.deck);
            player.set_current_id(song.id);
        });
    }

    fn show_upcoming(&mut self) {
        let next = self.order.peek();
        let song = next.and_then(|id| self.find(id));
        self.with(|player| {
            player.set_upcoming(song.map_or_else(Card::default, |song| self.card(song, player)));
        });
    }

    fn show_progress(&self) {
        let duration = self.current.as_ref().map_or(0, |song| song.duration);
        let progress = ratio(self.position, duration);
        let leaving = self
            .leaving
            .as_ref()
            .map(|voice| ratio(voice.position(), self.leaving_duration));
        self.with(|player| {
            if self.deck {
                player.set_progress_b(progress);
                if let Some(leaving) = leaving {
                    player.set_progress_a(leaving);
                }
            } else {
                player.set_progress_a(progress);
                if let Some(leaving) = leaving {
                    player.set_progress_b(leaving);
                }
            }
        });
    }

    fn show_playing(&self) {
        self.with(|player| player.set_playing(self.playing));
    }

    fn start(&mut self, song: Song, position: u32, fade: u32, transition: bool) {
        self.release.stop();
        if let Some(voice) = self.voice.take() {
            voice.stop(fade);
            if transition {
                self.leaving_duration = self.current.as_ref().map_or(0, |song| song.duration);
                self.leaving = Some(voice);
            }
        }
        self.voice = Some(self.engine.play(&song.path, position, fade));
        self.position = position;
        self.playing = true;
        if transition {
            self.deck = !self.deck;
            self.with(|player| player.set_fade(fade.into()));
            self.show_song(&song);
        }
        self.current = Some(song);
        self.ticks = 0;
        self.show_progress();
        self.show_playing();
        self.clock.restart();
    }

    fn change(&mut self, id: Option<i32>, fade: u32) {
        let Some(song) = id.and_then(|id| self.find(id)).cloned() else {
            return;
        };
        self.plays = 0;
        self.start(song, 0, fade, true);
        self.show_upcoming();
        self.save();
    }

    fn play(&mut self, id: i32) {
        self.order.select(id);
        self.failures = 0;
        self.change(Some(id), CHANGE);
    }

    fn next(&mut self) {
        let id = self.order.advance();
        self.failures = 0;
        self.change(id, CHANGE);
    }

    fn previous(&mut self) {
        let id = self.order.back();
        self.failures = 0;
        self.change(id, CHANGE);
    }

    fn enqueue(&mut self, id: i32) {
        self.order.enqueue(id);
        self.show_upcoming();
        self.save();
    }

    fn toggle(&mut self) {
        if self.playing {
            if let Some(voice) = &self.voice {
                voice.pause(PAUSE);
                self.position = voice.position();
            }
            self.halt();
            return;
        }
        let Some(song) = self.current.clone() else {
            return self.next();
        };
        self.failures = 0;
        match &self.voice {
            Some(voice) if voice.state() == State::Paused => {
                voice.resume(PAUSE);
                self.release.stop();
                self.playing = true;
                self.show_playing();
                self.clock.restart();
            }
            _ => {
                let position = if self.position >= song.duration {
                    0
                } else {
                    self.position
                };
                self.start(song, position, PAUSE, false);
            }
        }
    }

    fn halt(&mut self) {
        self.playing = false;
        self.clock.stop();
        self.release.restart();
        self.show_progress();
        self.show_playing();
        self.save();
    }

    fn release(&mut self) {
        if let Some(voice) = self.voice.take() {
            self.position = voice.position();
            voice.stop(0);
        }
        self.leaving = None;
        self.engine.release();
    }

    fn seek_to(&mut self, progress: f32) {
        if let Some(song) = &self.current {
            let target = (song.duration as f32 * progress.clamp(0.0, 1.0)) as u32;
            self.seek(target);
        }
    }

    fn seek_by(&mut self, seconds: i32) {
        if let Some(voice) = &self.voice {
            self.position = voice.position();
        }
        self.seek(self.position.saturating_add_signed(seconds * 1000));
    }

    fn seek(&mut self, target: u32) {
        let Some(song) = self.current.clone() else {
            return;
        };
        let target = target.min(song.duration.saturating_sub(500));
        if self.playing {
            self.start(song, target, SEEK, false);
        } else {
            if let Some(voice) = self.voice.take() {
                voice.stop(0);
            }
            self.position = target;
            self.show_progress();
            self.save();
        }
    }

    fn tick(&mut self) {
        let (Some(voice), Some(song)) = (self.voice.clone(), &self.current) else {
            return;
        };
        let state = voice.state();
        self.position = voice.position();
        if self.position > 0 && state == State::Playing {
            self.failures = 0;
        }
        if self
            .leaving
            .as_ref()
            .is_some_and(|voice| voice.state() >= State::Ended)
        {
            self.leaving = None;
        }
        let duration = song.duration;
        self.show_progress();
        match state {
            State::NoDevice => {
                self.voice = None;
                self.halt();
            }
            State::BadFile => {
                self.voice = None;
                self.failures += 1;
                if self.failures >= self.songs.len() {
                    self.halt();
                } else {
                    let id = self.order.advance();
                    self.change(id, CHANGE);
                }
            }
            State::Ended => self.finish(PAUSE),
            _ => {
                let fade = CROSSFADE.min(duration / 4);
                if duration > 0 && self.position + fade >= duration {
                    self.finish(duration.saturating_sub(self.position).max(PAUSE));
                }
            }
        }
        self.ticks += 1;
        if self.ticks.is_multiple_of(SAVE_EVERY) {
            self.save();
        }
    }

    fn finish(&mut self, fade: u32) {
        self.plays = self.plays.saturating_add(1);
        if self.config.repeats == 0 || self.plays < self.config.repeats {
            if let Some(song) = self.current.clone() {
                self.start(song, 0, fade, true);
            }
            return;
        }
        let id = self.order.advance();
        self.change(id, fade);
    }

    fn set_volume(&mut self, volume: f32) {
        self.config.volume = volume.clamp(0.0, 1.0);
        self.engine.set_volume(self.config.volume);
        self.options_changed();
    }

    fn cycle_order(&mut self) {
        self.config.shuffle = !self.config.shuffle;
        self.order.set_shuffle(self.config.shuffle);
        self.show_upcoming();
        self.options_changed();
    }

    fn cycle_repeats(&mut self) {
        self.config.repeats = (self.config.repeats + 1) % 4;
        self.options_changed();
    }

    fn cycle_sort(&mut self) {
        self.config.sort = match self.config.sort {
            Sort::Title => Sort::Artist,
            Sort::Artist => Sort::Modified,
            Sort::Modified => Sort::Title,
        };
        self.arrange();
        self.show_upcoming();
        self.options_changed();
    }

    fn search(&mut self, query: &str) {
        query.clone_into(&mut self.query);
        self.show_list();
    }

    fn options_changed(&self) {
        self.show_options();
        self.save_config.restart();
    }

    fn write_config(&self) {
        if let Err(error) = self.config.save(&self.paths.config) {
            eprintln!("rustica: no se pudo guardar la configuración: {error}");
        }
    }

    fn save(&mut self) {
        let Some(song) = self.current.as_ref().map(|song| song.id) else {
            return;
        };
        let session = Session {
            song,
            position: self.position,
        };
        let queue: Vec<i32> = self.order.queue().collect();
        let result = self
            .library
            .save_session(session)
            .and_then(|()| self.library.save_queue(queue.into_iter()));
        if let Err(error) = result {
            eprintln!("rustica: no se pudo guardar la sesión: {error}");
        }
    }

    pub fn close(&mut self) {
        if let Some(voice) = &self.voice {
            self.position = voice.position();
        }
        self.save();
        self.write_config();
    }

    fn rescan(&self) {
        let _ = self.scanner.send(self.config.folders.clone());
    }

    pub fn folders(&self) -> &[PathBuf] {
        &self.config.folders
    }

    pub fn set_folders(&mut self, folders: Vec<PathBuf>) {
        self.config.folders = folders;
        self.write_config();
        self.rescan();
    }

    pub fn wallpaper(&self) -> Option<&PathBuf> {
        self.config.wallpaper.as_ref()
    }

    pub fn set_wallpaper(&mut self, path: Option<PathBuf>) -> io::Result<()> {
        if let Some(path) = &path {
            std::fs::File::open(path)?;
        }
        self.config.wallpaper = path;
        self.write_config();
        self.load_wallpaper();
        Ok(())
    }

    fn load_wallpaper(&self) {
        let Some(path) = self.config.wallpaper.clone() else {
            if let Some(app) = self.app.upgrade() {
                app.set_wallpaper(Image::default());
            }
            return;
        };
        let weak = self.app.clone();
        thread::spawn(move || {
            let pixels = cover::wallpaper(&path, WALLPAPER_LIMIT);
            let _ = weak.upgrade_in_event_loop(move |app| match pixels {
                Some(pixels) => app.set_wallpaper(Image::from_rgb8(pixels)),
                None => eprintln!("rustica: no se pudo abrir el fondo {}", path.display()),
            });
        });
    }
}

fn ratio(position: u32, duration: u32) -> f32 {
    if duration == 0 {
        0.0
    } else {
        (position as f32 / duration as f32).min(1.0)
    }
}
