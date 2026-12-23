use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread,
    time::Duration,
};

use rodio::{
    ChannelCount, Decoder, DeviceSinkBuilder, MixerDeviceSink, Sample, SampleRate, Source,
};

const BLOCK: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
#[repr(u8)]
pub enum State {
    Playing,
    Paused,
    Stopping,
    Ended,
    BadFile,
    NoDevice,
}

const STATES: [State; 6] = [
    State::Playing,
    State::Paused,
    State::Stopping,
    State::Ended,
    State::BadFile,
    State::NoDevice,
];

pub struct Voice {
    state: AtomicU8,
    fade: AtomicU32,
    position: AtomicU32,
}

impl Voice {
    fn new(position: u32, fade: u32) -> Self {
        Self {
            state: AtomicU8::new(State::Playing as u8),
            fade: AtomicU32::new(fade),
            position: AtomicU32::new(position),
        }
    }

    pub fn state(&self) -> State {
        STATES[self.state.load(Relaxed) as usize]
    }

    pub fn position(&self) -> u32 {
        self.position.load(Relaxed)
    }

    pub fn pause(&self, fade: u32) {
        self.change(State::Paused, fade);
    }

    pub fn resume(&self, fade: u32) {
        self.change(State::Playing, fade);
    }

    pub fn stop(&self, fade: u32) {
        self.change(State::Stopping, fade);
    }

    fn change(&self, state: State, fade: u32) {
        self.fade.store(fade, Relaxed);
        let _ = self.state.fetch_update(Relaxed, Relaxed, |old| {
            (old < State::Ended as u8 && old != State::Stopping as u8).then_some(state as u8)
        });
    }

    fn finish(&self, state: State) {
        self.state.store(state as u8, Relaxed);
    }
}

enum Command {
    Play(PathBuf, Arc<Voice>),
    Release,
}

pub struct Engine {
    commands: Sender<Command>,
    volume: Arc<AtomicU32>,
}

impl Engine {
    pub fn new(volume: f32) -> Self {
        let (commands, inbox) = mpsc::channel();
        let level = Arc::new(AtomicU32::new(loudness(volume)));
        let volume = level.clone();
        thread::spawn(move || {
            let mut device: Option<MixerDeviceSink> = None;
            while let Ok(command) = inbox.recv() {
                match command {
                    Command::Release => device = None,
                    Command::Play(path, voice) => play(&mut device, &path, voice, &level),
                }
            }
        });
        Self { commands, volume }
    }

    pub fn play(&self, path: &Path, position: u32, fade: u32) -> Arc<Voice> {
        let voice = Arc::new(Voice::new(position, fade));
        let _ = self
            .commands
            .send(Command::Play(path.to_owned(), voice.clone()));
        voice
    }

    pub fn release(&self) {
        let _ = self.commands.send(Command::Release);
    }

    pub fn set_volume(&self, volume: f32) {
        self.volume.store(loudness(volume), Relaxed);
    }
}

fn loudness(volume: f32) -> u32 {
    (volume * volume).to_bits()
}

fn play(
    device: &mut Option<MixerDeviceSink>,
    path: &Path,
    voice: Arc<Voice>,
    volume: &Arc<AtomicU32>,
) {
    if voice.state() == State::Stopping {
        return voice.finish(State::Ended);
    }
    if device.is_none() {
        match DeviceSinkBuilder::open_default_sink() {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                *device = Some(sink);
            }
            Err(error) => {
                eprintln!("rustica: no hay salida de audio: {error}");
                return voice.finish(State::NoDevice);
            }
        }
    }
    let Some(sink) = device else { return };
    match open(path, voice.position()) {
        Ok(decoder) => sink.mixer().add(Track::new(decoder, voice, volume.clone())),
        Err(error) => {
            eprintln!("rustica: no se pudo abrir {}: {error}", path.display());
            voice.finish(State::BadFile);
        }
    }
}

fn open(
    path: &Path,
    position: u32,
) -> Result<Decoder<BufReader<File>>, Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut builder = Decoder::builder()
        .with_data(BufReader::with_capacity(64 * 1024, file))
        .with_byte_len(length)
        .with_seekable(true);
    if let Some(extension) = path.extension().and_then(|text| text.to_str()) {
        builder = builder.with_hint(&extension.to_ascii_lowercase());
    }
    let mut decoder = builder.build()?;
    if position > 0 {
        decoder.try_seek(Duration::from_millis(position.into()))?;
    }
    Ok(decoder)
}

struct Track<S> {
    inner: S,
    voice: Arc<Voice>,
    volume: Arc<AtomicU32>,
    channels: ChannelCount,
    rate: SampleRate,
    channel: u16,
    block: u32,
    start: u32,
    frames: u64,
    gain: f32,
    target: f32,
    step: f32,
    level: f32,
    level_step: f32,
    factor: f32,
    state: State,
}

impl<S: Source> Track<S> {
    fn new(inner: S, voice: Arc<Voice>, volume: Arc<AtomicU32>) -> Self {
        Self {
            channels: inner.channels(),
            rate: inner.sample_rate(),
            channel: 0,
            block: 0,
            start: voice.position(),
            frames: 0,
            gain: 0.0,
            target: 1.0,
            step: 1.0,
            level: f32::from_bits(volume.load(Relaxed)),
            level_step: 0.0,
            factor: 0.0,
            state: State::Playing,
            inner,
            voice,
            volume,
        }
    }

    fn refresh(&mut self) {
        self.block = BLOCK;
        self.state = self.voice.state();
        self.target = if self.state == State::Playing {
            1.0
        } else {
            0.0
        };
        let fade = self.voice.fade.load(Relaxed).max(1) as f32;
        self.step = 1000.0 / (fade * self.rate.get() as f32);
        let wanted = f32::from_bits(self.volume.load(Relaxed));
        self.level_step = (wanted - self.level) / BLOCK as f32;
        let played = self.frames * 1000 / u64::from(self.rate.get());
        self.voice
            .position
            .store(self.start + played as u32, Relaxed);
    }

    fn begin_frame(&mut self) {
        if self.block == 0 {
            self.refresh();
        }
        self.block -= 1;
        self.level += self.level_step;
        if self.gain < self.target {
            self.gain = (self.gain + self.step).min(self.target);
        } else if self.gain > self.target {
            self.gain = (self.gain - self.step).max(self.target);
        }
        self.factor = self.gain * (2.0 - self.gain) * self.level;
    }
}

impl<S: Source> Iterator for Track<S> {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if self.channel == 0 {
            self.begin_frame();
            if self.gain == 0.0 {
                match self.state {
                    State::Paused => {
                        self.channel = (self.channel + 1) % self.channels;
                        return Some(0.0);
                    }
                    State::Stopping => {
                        self.voice.finish(State::Ended);
                        return None;
                    }
                    _ => {}
                }
            }
            self.frames += 1;
        } else if self.gain == 0.0 && self.state == State::Paused {
            self.channel = (self.channel + 1) % self.channels;
            return Some(0.0);
        }
        self.channel = (self.channel + 1) % self.channels;
        let Some(sample) = self.inner.next() else {
            self.voice.finish(State::Ended);
            return None;
        };
        Some(sample * self.factor)
    }
}

impl<S: Source> Source for Track<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    const RATE: u32 = 1000;

    fn track(seconds: u32, fade: u32) -> (Track<SamplesBuffer>, Arc<Voice>) {
        let samples = vec![1.0; (seconds * RATE * 2) as usize];
        let buffer = SamplesBuffer::new(
            ChannelCount::new(2).unwrap(),
            SampleRate::new(RATE).unwrap(),
            samples,
        );
        let voice = Arc::new(Voice::new(0, fade));
        let volume = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        (Track::new(buffer, voice.clone(), volume), voice)
    }

    fn take(track: &mut Track<SamplesBuffer>, milliseconds: usize) -> Vec<f32> {
        track.by_ref().take(milliseconds * 2).collect()
    }

    #[test]
    fn fades_in_without_jumps() {
        let (mut track, _) = track(5, 500);
        let sound = take(&mut track, 1000);
        assert!(sound[0] < 0.01);
        assert!((sound[1999] - 1.0).abs() < 1e-3);
        assert!(
            sound
                .windows(2)
                .all(|pair| (pair[1] - pair[0]).abs() < 0.01)
        );
        assert_eq!(sound[0], sound[1]);
    }

    #[test]
    fn pause_fades_out_holds_position_and_resumes() {
        let (mut track, voice) = track(9, 1);
        take(&mut track, 1000);
        voice.pause(200);
        let fading = take(&mut track, 1000);
        assert_eq!(*fading.last().unwrap(), 0.0);
        assert!(
            fading
                .windows(2)
                .all(|pair| (pair[1] - pair[0]).abs() < 0.02)
        );
        let held = voice.position();
        take(&mut track, 1000);
        assert_eq!(voice.position(), held);
        voice.resume(200);
        assert!((take(&mut track, 1000).last().unwrap() - 1.0).abs() < 1e-3);
        assert!(voice.position() > held);
    }

    #[test]
    fn stop_fades_out_and_ends() {
        let (mut track, voice) = track(9, 1);
        take(&mut track, 1000);
        voice.stop(300);
        let rest = track.by_ref().count();
        assert!(rest < 1200, "{rest}");
        assert_eq!(voice.state(), State::Ended);
        voice.resume(10);
        assert_eq!(voice.state(), State::Ended);
    }

    #[test]
    fn reports_the_end_of_the_file() {
        let (track, voice) = track(1, 1);
        assert_eq!(track.count(), 2000);
        assert_eq!(voice.state(), State::Ended);
    }
}
