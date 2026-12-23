use std::{
    borrow::Cow,
    collections::HashMap,
    fmt::Write,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::Duration,
};

use tokio::sync::watch;
use zbus::{
    Connection, ObjectPath, Variant, connection, fdo, interface, names::InterfaceName,
    object_server::SignalEmitter,
};

use crate::{audio::Voice, tray};

const NAME: &str = "org.mpris.MediaPlayer2.rustica";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const TRACKS: &str = "/org/rustica/track";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const PAUSE_BETWEEN_SIGNALS: Duration = Duration::from_millis(25);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    SeekBy(i64),
    SeekTo(u32),
    Volume(f32),
    Repeat(bool),
    Shuffle(bool),
    Show,
    Quit,
}

pub type Handler = Arc<dyn Fn(Action) + Send + Sync>;

#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub id: i32,
    pub path: PathBuf,
    pub cover: Option<PathBuf>,
    pub title: String,
    pub artist: String,
    pub duration: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Playback {
    #[default]
    Stopped,
    Paused,
    Playing,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub playback: Playback,
    pub song: Option<Playing>,
    pub volume: f32,
    pub repeat: bool,
    pub shuffle: bool,
    pub ready: bool,
    pub jumps: u32,
}

pub enum Clock {
    Still(u32),
    Live(Arc<Voice>),
}

pub type SharedClock = Arc<Mutex<Clock>>;

pub enum Outcome {
    Ready,
    AlreadyRunning,
    Unavailable,
}

pub struct Bus {
    status: watch::Sender<Status>,
    clock: SharedClock,
    outcome: mpsc::Receiver<Outcome>,
}

impl Bus {
    pub fn start(handler: Handler) -> Self {
        let (status, updates) = watch::channel(Status::default());
        let clock = Arc::new(Mutex::new(Clock::Still(0)));
        let (report, outcome) = mpsc::channel();
        let service = Service {
            status: updates,
            clock: clock.clone(),
            handler,
        };
        thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            match runtime {
                Ok(runtime) => runtime.block_on(serve(service, report)),
                Err(error) => eprintln!("rustica: no se pudo iniciar D-Bus: {error}"),
            }
        });
        Self {
            status,
            clock,
            outcome,
        }
    }

    pub fn outcome(&self) -> Outcome {
        self.outcome.recv().unwrap_or(Outcome::Unavailable)
    }

    pub fn publish(&self, status: Status) {
        self.status.send_if_modified(|current| {
            let changed = *current != status;
            if changed {
                *current = status;
            }
            changed
        });
    }

    pub fn set_clock(&self, clock: Clock) {
        *self.clock.lock().unwrap_or_else(PoisonError::into_inner) = clock;
    }
}

#[derive(Clone)]
struct Service {
    status: watch::Receiver<Status>,
    clock: SharedClock,
    handler: Handler,
}

impl Service {
    fn send(&self, action: Action) {
        (self.handler)(action);
    }

    fn microseconds(&self) -> i64 {
        let clock = self.clock.lock().unwrap_or_else(PoisonError::into_inner);
        let milliseconds = match &*clock {
            Clock::Still(position) => *position,
            Clock::Live(voice) => voice.position(),
        };
        i64::from(milliseconds) * 1000
    }
}

async fn serve(service: Service, report: mpsc::Sender<Outcome>) {
    let connection = match connect(&service).await {
        Ok(connection) => connection,
        Err(zbus::Error::NameTaken) => {
            let shown = show_running().await;
            if let Err(error) = shown {
                eprintln!("rustica: ya está abierta pero no responde: {error}");
            }
            let _ = report.send(Outcome::AlreadyRunning);
            return;
        }
        Err(error) => {
            eprintln!("rustica: sin D-Bus, MPRIS no estará disponible: {error}");
            let _ = report.send(Outcome::Unavailable);
            return;
        }
    };
    let _ = report.send(Outcome::Ready);
    tokio::spawn(tray::keep_registered(connection.clone()));
    if let Err(error) = announce(&connection, service).await {
        eprintln!("rustica: MPRIS se detuvo: {error}");
    }
}

async fn connect(service: &Service) -> zbus::Result<Connection> {
    connection::Builder::session()
        .serve_at(PATH, Root(service.handler.clone()))
        .serve_at(PATH, Player(service.clone()))
        .serve_at(tray::ITEM_PATH, tray::Item(service.handler.clone()))
        .serve_at(tray::MENU_PATH, tray::Menu(service.handler.clone()))
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .name(NAME)
        .build()
        .await
}

async fn show_running() -> zbus::Result<()> {
    let connection = Connection::session().await?;
    connection
        .call_method(Some(NAME), PATH, Some(ROOT), "Raise", &())
        .await?;
    Ok(())
}

async fn announce(connection: &Connection, mut service: Service) -> zbus::Result<()> {
    let emitter = SignalEmitter::new(connection, PATH)?;
    let mut last = Status::default();
    while service.status.changed().await.is_ok() {
        let now = service.status.borrow_and_update().clone();
        let changes = changes(&last, &now);
        if !changes.is_empty() {
            fdo::Properties::properties_changed(
                &emitter,
                InterfaceName::from_static_str(PLAYER)?,
                changes,
                Cow::Borrowed(&[]),
            )
            .await?;
        }
        if now.jumps != last.jumps {
            Player::seeked(&emitter, service.microseconds()).await?;
        }
        last = now;
        tokio::time::sleep(PAUSE_BETWEEN_SIGNALS).await;
    }
    Ok(())
}

fn changes(last: &Status, now: &Status) -> HashMap<&'static str, Variant<'static>> {
    let mut changes = HashMap::new();
    if last.playback != now.playback {
        changes.insert("PlaybackStatus", playback(now).into());
    }
    if last.song != now.song {
        changes.insert("Metadata", metadata(now).into());
    }
    if last.volume != now.volume {
        changes.insert("Volume", f64::from(now.volume).into());
    }
    if last.repeat != now.repeat {
        changes.insert("LoopStatus", repeat(now).into());
    }
    if last.shuffle != now.shuffle {
        changes.insert("Shuffle", now.shuffle.into());
    }
    if last.ready != now.ready {
        for name in ["CanPlay", "CanGoNext", "CanGoPrevious"] {
            changes.insert(name, now.ready.into());
        }
    }
    if last.song.is_some() != now.song.is_some() {
        for name in ["CanPause", "CanSeek"] {
            changes.insert(name, now.song.is_some().into());
        }
    }
    changes
}

fn playback(status: &Status) -> &'static str {
    match status.playback {
        Playback::Stopped => "Stopped",
        Playback::Paused => "Paused",
        Playback::Playing => "Playing",
    }
}

fn repeat(status: &Status) -> &'static str {
    if status.repeat { "Track" } else { "None" }
}

fn track_path(id: i32) -> ObjectPath<'static> {
    ObjectPath::try_from(format!("{TRACKS}/{id}"))
        .unwrap_or_else(|_| ObjectPath::from_static_str_unchecked(NO_TRACK))
}

fn metadata(status: &Status) -> HashMap<&'static str, Variant<'static>> {
    let mut data = HashMap::new();
    let Some(song) = &status.song else {
        data.insert(
            "mpris:trackid",
            ObjectPath::from_static_str_unchecked(NO_TRACK).into(),
        );
        return data;
    };
    data.insert("mpris:trackid", track_path(song.id).into());
    data.insert("mpris:length", (i64::from(song.duration) * 1000).into());
    data.insert("xesam:title", song.title.clone().into());
    data.insert("xesam:artist", vec![song.artist.clone()].into());
    data.insert("xesam:url", address(&song.path).into());
    if let Some(cover) = &song.cover {
        data.insert("mpris:artUrl", address(cover).into());
    }
    data
}

fn address(path: &Path) -> String {
    let mut address = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            address.push(char::from(*byte));
        } else {
            let _ = write!(address, "%{byte:02X}");
        }
    }
    address
}

struct Root(Handler);

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        (self.0)(Action::Show);
    }

    fn quit(&self) {
        (self.0)(Action::Quit);
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn identity(&self) -> &'static str {
        "Rustica"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player(Service);

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.0.send(Action::Next);
    }

    fn previous(&self) {
        self.0.send(Action::Previous);
    }

    fn pause(&self) {
        self.0.send(Action::Pause);
    }

    fn play_pause(&self) {
        self.0.send(Action::Toggle);
    }

    fn stop(&self) {
        self.0.send(Action::Stop);
    }

    fn play(&self) {
        self.0.send(Action::Play);
    }

    fn seek(&self, offset: i64) {
        self.0.send(Action::SeekBy(offset / 1000));
    }

    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        let target = {
            let status = self.0.status.borrow();
            let Some(song) = &status.song else { return };
            if track_path(song.id) != track_id {
                return;
            }
            u32::try_from(position / 1000)
                .ok()
                .filter(|target| position >= 0 && *target <= song.duration)
        };
        if let Some(target) = target {
            self.0.send(Action::SeekTo(target));
        }
    }

    fn open_uri(&self, _uri: &str) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported(
            "Rustica solo reproduce su biblioteca".into(),
        ))
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &'static str {
        playback(&self.0.status.borrow())
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<&'static str, Variant<'static>> {
        metadata(&self.0.status.borrow())
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.0.microseconds()
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn volume(&self) -> f64 {
        self.0.status.borrow().volume.into()
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        self.0.send(Action::Volume(volume as f32));
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn loop_status(&self) -> &'static str {
        repeat(&self.0.status.borrow())
    }

    #[zbus(property)]
    fn set_loop_status(&self, status: &str) {
        self.0.send(Action::Repeat(status == "Track"));
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn shuffle(&self) -> bool {
        self.0.status.borrow().shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&self, shuffle: bool) {
        self.0.send(Action::Shuffle(shuffle));
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        self.0.status.borrow().ready
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        self.0.status.borrow().ready
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.0.status.borrow().ready
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.0.status.borrow().song.is_some()
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.0.status.borrow().song.is_some()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status() -> Status {
        Status {
            playback: Playback::Playing,
            song: Some(Playing {
                id: 7,
                path: "/música/a b#1.mp3".into(),
                cover: None,
                title: "Alba".into(),
                artist: "Zeta".into(),
                duration: 1500,
            }),
            volume: 0.5,
            ready: true,
            ..Status::default()
        }
    }

    #[test]
    fn addresses_are_escaped() {
        assert_eq!(
            address(Path::new("/música/a b#1.mp3")),
            "file:///m%C3%BAsica/a%20b%231.mp3"
        );
    }

    #[test]
    fn only_what_changed_is_announced() {
        let before = status();
        assert!(changes(&before, &before).is_empty());
        let after = Status {
            playback: Playback::Paused,
            volume: 0.6,
            ..before.clone()
        };
        let mut names: Vec<_> = changes(&before, &after).into_keys().collect();
        names.sort_unstable();
        assert_eq!(names, ["PlaybackStatus", "Volume"]);
    }
}
