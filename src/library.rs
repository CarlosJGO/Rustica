use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    thread,
    time::{Duration, UNIX_EPOCH},
};

use lofty::{
    file::{AudioFile, TaggedFileExt},
    picture::{MimeType, Picture, PictureType},
    tag::Accessor,
};
use rusqlite::{Connection, OptionalExtension, params};
use slint::SharedString;

use crate::config::Sort;

const EXTENSIONS: [&str; 7] = ["mp3", "flac", "ogg", "oga", "wav", "m4a", "aac"];
const BATCH: usize = 200;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, Default)]
pub struct Song {
    pub id: i32,
    pub path: PathBuf,
    pub title: SharedString,
    pub artist: SharedString,
    pub duration: u32,
    pub modified: i64,
    pub cover: Option<String>,
    title_key: String,
    artist_key: String,
}

impl Song {
    pub fn matches(&self, words: &[&str]) -> bool {
        words
            .iter()
            .all(|word| self.title_key.contains(word) || self.artist_key.contains(word))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Session {
    pub song: i32,
    pub position: u32,
}

pub struct Library {
    connection: Connection,
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        let connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS songs (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 path BLOB NOT NULL UNIQUE,
                 title TEXT NOT NULL,
                 artist TEXT NOT NULL,
                 duration INTEGER NOT NULL,
                 modified INTEGER NOT NULL,
                 cover TEXT
             );
             CREATE TABLE IF NOT EXISTS session (
                 slot INTEGER PRIMARY KEY CHECK (slot = 0),
                 song INTEGER NOT NULL,
                 position INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS queue (
                 place INTEGER PRIMARY KEY,
                 song INTEGER NOT NULL
             );",
        )?;
        Ok(Self { connection })
    }

    pub fn songs(&self) -> Result<Vec<Song>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, path, title, artist, duration, modified, cover FROM songs")?;
        let songs = statement
            .query_map([], |row| {
                let title: String = row.get(2)?;
                let artist: String = row.get(3)?;
                Ok(Song {
                    id: row.get(0)?,
                    path: PathBuf::from(std::ffi::OsString::from_vec(row.get(1)?)),
                    title_key: fold(&title),
                    artist_key: fold(&artist),
                    title: title.into(),
                    artist: artist.into(),
                    duration: row.get(4)?,
                    modified: row.get(5)?,
                    cover: row.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(songs)
    }

    pub fn session(&self) -> Result<Option<Session>> {
        Ok(self
            .connection
            .query_row("SELECT song, position FROM session", [], |row| {
                Ok(Session {
                    song: row.get(0)?,
                    position: row.get(1)?,
                })
            })
            .optional()?)
    }

    pub fn save_session(&self, session: Session) -> Result<()> {
        self.connection.execute(
            "INSERT OR REPLACE INTO session (slot, song, position) VALUES (0, ?1, ?2)",
            params![session.song, session.position],
        )?;
        Ok(())
    }

    pub fn queue(&self) -> Result<Vec<i32>> {
        let mut statement = self
            .connection
            .prepare("SELECT song FROM queue ORDER BY place")?;
        let queue = statement
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(queue)
    }

    pub fn save_queue(&mut self, queue: impl Iterator<Item = i32>) -> Result<()> {
        let transaction = self.connection.transaction()?;
        transaction.execute("DELETE FROM queue", [])?;
        for song in queue {
            transaction.execute("INSERT INTO queue (song) VALUES (?1)", [song])?;
        }
        transaction.commit()?;
        Ok(())
    }

    fn scan(
        &mut self,
        folders: &[PathBuf],
        covers: &Path,
        mut changed: impl FnMut(),
    ) -> Result<()> {
        let mut known: HashMap<Vec<u8>, i64> = self
            .connection
            .prepare("SELECT path, modified FROM songs")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;

        let mut found = Vec::new();
        let mut unreadable = Vec::new();
        for folder in folders {
            walk(folder, &mut found, &mut unreadable);
        }

        let mut seen = HashSet::new();
        let mut pending = Vec::new();
        for (path, modified) in found {
            if !seen.insert(path.clone()) {
                continue;
            }
            if known.remove(path.as_os_str().as_bytes()) != Some(modified) {
                pending.push((path, modified));
            }
        }

        let gone: Vec<Vec<u8>> = known
            .into_keys()
            .filter(|path| {
                let path = Path::new(OsStr::from_bytes(path));
                !seen.contains(path) && !unreadable.iter().any(|root| path.starts_with(root))
            })
            .collect();
        if !gone.is_empty() {
            let transaction = self.connection.transaction()?;
            for path in gone {
                transaction.execute("DELETE FROM songs WHERE path = ?1", [path])?;
            }
            transaction.commit()?;
            changed();
        }

        for batch in pending.chunks(BATCH) {
            let transaction = self.connection.transaction()?;
            for (path, modified) in batch {
                let tags = Tags::read(path, covers);
                transaction.execute(
                    "INSERT INTO songs (path, title, artist, duration, modified, cover)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT (path) DO UPDATE SET
                         title = excluded.title,
                         artist = excluded.artist,
                         duration = excluded.duration,
                         modified = excluded.modified,
                         cover = excluded.cover",
                    params![
                        path.as_os_str().as_bytes(),
                        tags.title,
                        tags.artist,
                        tags.duration,
                        modified,
                        tags.cover
                    ],
                )?;
            }
            transaction.commit()?;
            changed();
        }
        Ok(())
    }
}

pub fn scanner(
    database: PathBuf,
    covers: PathBuf,
    changed: impl Fn() + Send + 'static,
) -> Sender<Vec<PathBuf>> {
    let (sender, requests) = mpsc::channel::<Vec<PathBuf>>();
    thread::spawn(move || {
        while let Ok(mut folders) = requests.recv() {
            while let Ok(newer) = requests.try_recv() {
                folders = newer;
            }
            let result = Library::open(&database)
                .and_then(|mut library| library.scan(&folders, &covers, &changed));
            if let Err(error) = result {
                eprintln!("rustica: no se pudo leer la biblioteca: {error}");
            }
        }
    });
    sender
}

pub fn sort(songs: &mut [Song], by: Sort) {
    match by {
        Sort::Title => songs.sort_by(|a, b| {
            (&a.title_key, &a.artist_key, a.id).cmp(&(&b.title_key, &b.artist_key, b.id))
        }),
        Sort::Artist => songs.sort_by(|a, b| {
            (&a.artist_key, &a.title_key, a.id).cmp(&(&b.artist_key, &b.title_key, b.id))
        }),
        Sort::Modified => songs.sort_by(|a, b| {
            (b.modified, &a.title_key, a.id).cmp(&(a.modified, &b.title_key, b.id))
        }),
    }
}

pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|letter| match letter {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

pub fn cover_bytes(path: &Path) -> Option<Vec<u8>> {
    let file = lofty::read_from_path(path).ok()?;
    Some(front_picture(&file)?.data().to_vec())
}

fn front_picture(file: &lofty::file::TaggedFile) -> Option<&Picture> {
    let pictures = || file.tags().iter().flat_map(|tag| tag.pictures());
    pictures()
        .find(|picture| picture.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures().next())
}

struct Tags {
    title: String,
    artist: String,
    duration: u32,
    cover: Option<String>,
}

impl Tags {
    fn read(path: &Path, covers: &Path) -> Self {
        let mut tags = Self {
            title: String::new(),
            artist: String::new(),
            duration: 0,
            cover: None,
        };
        if let Ok(file) = lofty::read_from_path(path) {
            tags.duration = file.properties().duration().as_millis() as u32;
            for tag in file.tags() {
                if tags.title.is_empty() {
                    tags.title = tag.title().unwrap_or_default().trim().to_owned();
                }
                if tags.artist.is_empty() {
                    tags.artist = tag.artist().unwrap_or_default().trim().to_owned();
                }
            }
            tags.cover = front_picture(&file).and_then(|picture| store_cover(picture, covers).ok());
        }
        if tags.title.is_empty() {
            tags.title = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        }
        if tags.artist.is_empty() {
            tags.artist = "Artista desconocido".into();
        }
        tags
    }
}

fn store_cover(picture: &Picture, covers: &Path) -> io::Result<String> {
    let mut hasher = DefaultHasher::new();
    picture.data().hash(&mut hasher);
    let extension = match picture.mime_type() {
        Some(MimeType::Png) => "png",
        _ => "jpg",
    };
    let name = format!("{:016x}.{extension}", hasher.finish());
    let target = covers.join(&name);
    if !target.exists() {
        let draft = covers.join(format!("{name}.tmp"));
        fs::write(&draft, picture.data())?;
        fs::rename(draft, target)?;
    }
    Ok(name)
}

fn walk(folder: &Path, found: &mut Vec<(PathBuf, i64)>, unreadable: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        unreadable.push(folder.to_owned());
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            walk(&path, found, unreadable);
        } else if is_audio(&path)
            && let Ok(data) = fs::metadata(&path)
            && data.is_file()
        {
            let modified = data
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |time| time.as_secs() as i64);
            found.push((path, modified));
        }
    }
}

fn is_audio(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| {
            EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(extension))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("rustica-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("music/inside")).unwrap();
        fs::create_dir_all(root.join("covers")).unwrap();
        root
    }

    fn song(id: i32, title: &str, artist: &str, modified: i64) -> Song {
        Song {
            id,
            title_key: fold(title),
            artist_key: fold(artist),
            modified,
            ..Song::default()
        }
    }

    #[test]
    fn scan_adds_updates_and_removes() {
        let root = sandbox("scan");
        let music = root.join("music");
        fs::write(music.join("uno.mp3"), b"").unwrap();
        fs::write(music.join("inside/dos.FLAC"), b"").unwrap();
        fs::write(music.join("nota.txt"), b"").unwrap();
        let mut library = Library::open(&root.join("library.db")).unwrap();
        let folders = [music.clone()];
        let mut calls = 0;
        library
            .scan(&folders, &root.join("covers"), || calls += 1)
            .unwrap();
        let mut titles: Vec<_> = library
            .songs()
            .unwrap()
            .into_iter()
            .map(|s| s.title)
            .collect();
        titles.sort();
        assert_eq!(titles, ["dos", "uno"]);
        assert_eq!(calls, 1);

        library
            .scan(&folders, &root.join("covers"), || calls += 1)
            .unwrap();
        assert_eq!(calls, 1);

        fs::remove_file(music.join("uno.mp3")).unwrap();
        library
            .scan(&folders, &root.join("covers"), || calls += 1)
            .unwrap();
        assert_eq!(library.songs().unwrap().len(), 1);

        library
            .scan(&[], &root.join("covers"), || calls += 1)
            .unwrap();
        assert!(library.songs().unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_unplugged_folder_keeps_its_songs() {
        let root = sandbox("unplugged");
        let music = root.join("music");
        fs::write(music.join("uno.mp3"), b"").unwrap();
        let mut library = Library::open(&root.join("library.db")).unwrap();
        library
            .scan(std::slice::from_ref(&music), &root.join("covers"), || ())
            .unwrap();
        fs::rename(&music, root.join("elsewhere")).unwrap();
        library.scan(&[music], &root.join("covers"), || ()).unwrap();
        assert_eq!(library.songs().unwrap().len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn session_and_queue_survive_reopening() {
        let root = sandbox("session");
        let path = root.join("library.db");
        let session = Session {
            song: 4,
            position: 91_500,
        };
        let mut library = Library::open(&path).unwrap();
        assert_eq!(library.session().unwrap(), None);
        library.save_session(session).unwrap();
        library.save_queue([8, 3, 8].into_iter()).unwrap();
        drop(library);
        let library = Library::open(&path).unwrap();
        assert_eq!(library.session().unwrap(), Some(session));
        assert_eq!(library.queue().unwrap(), [8, 3, 8]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn search_ignores_accents_and_case() {
        let song = song(1, "Canción del Mar", "Ñu", 0);
        assert!(song.matches(&["cancion", "nu"]));
        assert!(!song.matches(&["cancion", "rio"]));
    }

    #[test]
    fn sorting_follows_the_chosen_field() {
        let mut songs = vec![
            song(1, "b", "x", 5),
            song(2, "Á", "z", 9),
            song(3, "c", "a", 1),
        ];
        let ids = |songs: &[Song]| songs.iter().map(|song| song.id).collect::<Vec<_>>();
        sort(&mut songs, Sort::Title);
        assert_eq!(ids(&songs), [2, 1, 3]);
        sort(&mut songs, Sort::Artist);
        assert_eq!(ids(&songs), [3, 1, 2]);
        sort(&mut songs, Sort::Modified);
        assert_eq!(ids(&songs), [2, 1, 3]);
    }
}
