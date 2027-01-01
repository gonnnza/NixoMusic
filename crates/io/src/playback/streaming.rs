use std::{
    cell::{Cell, RefCell},
    io::{self, Read},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use crate::youtube_audio::{Pipeline, downloader, ffmpeg};
use nixomusic_core::DomainError;
use rodio::{ChannelCount, SampleRate, Source};

const CHANNELS: ChannelCount = ChannelCount::new(2).unwrap();
const RATE: SampleRate = SampleRate::new(48_000).unwrap();
const FRAME_BYTES: usize = CHANNELS.get() as usize * 2;
const CHUNK_BYTES: usize = RATE.get() as usize / 50 * FRAME_BYTES;

#[derive(Default)]
struct Progress {
    buffering: AtomicBool,
    drained: AtomicBool,
    read_failed: AtomicBool,
    frames: AtomicU64,
}

pub(super) struct Stream {
    pipeline: RefCell<Pipeline>,
    progress: Arc<Progress>,
    last_audio: Cell<(u64, Instant)>,
}

impl Stream {
    pub(super) fn open(url: &str) -> Result<(Self, PcmSource), DomainError> {
        let mut decoder = ffmpeg();
        decoder.args(["-ac", "2", "-ar", "48000", "-f", "s16le", "pipe:1"]);
        Self::spawn(downloader(url)?, decoder)
    }

    fn spawn(downloader: Command, decoder: Command) -> Result<(Self, PcmSource), DomainError> {
        let mut pipeline = Pipeline::spawn(downloader, decoder, Stdio::piped())?;
        let decoded = pipeline.take_stdout();

        let progress = Arc::new(Progress::default());
        progress.buffering.store(true, Relaxed);
        let reader_progress = Arc::clone(&progress);
        let (sender, receiver) = sync_channel(12);
        thread::Builder::new()
            .name("nixomusic-stream".into())
            .spawn(move || {
                read_pcm(decoded, &sender, &reader_progress);
            })
            .map_err(|error| {
                DomainError::StorageError(format!("no se pudo leer el stream: {error}"))
            })?;
        let source = PcmSource::new(receiver, Arc::clone(&progress));
        Ok((
            Self {
                pipeline: RefCell::new(pipeline),
                progress,
                last_audio: Cell::new((0, Instant::now())),
            },
            source,
        ))
    }

    pub(super) fn buffering(&self) -> bool {
        self.progress.buffering.load(Relaxed)
    }

    pub(super) fn position_secs(&self) -> u64 {
        self.progress.frames.load(Relaxed) / u64::from(RATE.get())
    }

    pub(super) fn finished(&self) -> bool {
        // El pipe puede cerrar antes de que el proceso publique su código de salida.
        self.progress.drained.load(Relaxed) && self.pipeline.borrow_mut().outcome().is_some()
    }

    pub(super) fn failure_message(&self, paused: bool) -> Option<&'static str> {
        let frames = self.progress.frames.load(Relaxed);
        if self.progress.drained.load(Relaxed) {
            let outcome = self.pipeline.borrow_mut().outcome();
            if let Some(Err(message)) = outcome {
                return Some(message);
            }
            if self.progress.read_failed.load(Relaxed) || (outcome == Some(Ok(())) && frames == 0) {
                return Some("La transmisión terminó sin audio utilizable.");
            }
            if outcome == Some(Ok(())) {
                return None;
            }
        }
        let (previous_frames, last) = self.last_audio.get();
        if paused || frames != previous_frames {
            self.last_audio.set((frames, Instant::now()));
        } else if last.elapsed() >= Duration::from_secs(30) {
            return Some("La transmisión no entregó audio durante 30 segundos.");
        }
        None
    }
}

struct Chunk {
    bytes: [u8; CHUNK_BYTES],
    len: usize,
}

fn read_pcm(mut reader: impl Read, sender: &SyncSender<Chunk>, progress: &Progress) {
    loop {
        let mut chunk = Chunk {
            bytes: [0; CHUNK_BYTES],
            len: 0,
        };
        while chunk.len < CHUNK_BYTES {
            match reader.read(&mut chunk.bytes[chunk.len..]) {
                Ok(0) => break,
                Ok(n) => chunk.len += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    progress.read_failed.store(true, Relaxed);
                    return;
                }
            }
        }
        let end = chunk.len < CHUNK_BYTES;
        chunk.len -= chunk.len % FRAME_BYTES;
        if chunk.len != 0 && sender.send(chunk).is_err() {
            return;
        }
        if end {
            return;
        }
    }
}

pub(super) struct PcmSource {
    receiver: Receiver<Chunk>,
    progress: Arc<Progress>,
    chunk: Chunk,
    cursor: usize,
    frames: u64,
    silence: usize,
}

impl PcmSource {
    fn new(receiver: Receiver<Chunk>, progress: Arc<Progress>) -> Self {
        Self {
            receiver,
            progress,
            chunk: Chunk {
                bytes: [0; CHUNK_BYTES],
                len: 0,
            },
            cursor: 0,
            frames: 0,
            silence: 0,
        }
    }
}

impl Iterator for PcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.silence != 0 {
            self.silence -= 1;
            return Some(0.0);
        }
        if self.cursor == self.chunk.len {
            self.frames += (self.chunk.len / FRAME_BYTES) as u64;
            self.progress.frames.store(self.frames, Relaxed);
            self.cursor = 0;
            self.chunk.len = 0;
            match self.receiver.try_recv() {
                Ok(chunk) => {
                    self.chunk = chunk;
                    self.progress.buffering.store(false, Relaxed);
                }
                Err(TryRecvError::Empty) => {
                    // Ni la red ni los procesos externos deben bloquear el hilo de audio.
                    self.progress.buffering.store(true, Relaxed);
                    self.silence = CHUNK_BYTES / 2 - 1;
                    return Some(0.0);
                }
                Err(TryRecvError::Disconnected) => {
                    self.progress.drained.store(true, Relaxed);
                    return None;
                }
            }
        }
        let sample = i16::from_le_bytes([
            self.chunk.bytes[self.cursor],
            self.chunk.bytes[self.cursor + 1],
        ]);
        self.cursor += 2;
        Some(f32::from(sample) / 32_768.0)
    }
}

impl Source for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        CHANNELS
    }

    fn sample_rate(&self) -> SampleRate {
        RATE
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_single_youtube_watch_urls() {
        assert!(downloader("https://music.youtube.com/watch?v=wU26xVT_vBU").is_ok());
        assert!(downloader("https://music.youtube.com/watch?v=wU26xVT_vBU&list=other").is_err());
        assert!(downloader("https://example.com/watch?v=wU26xVT_vBU").is_err());
    }

    #[test]
    fn an_underrun_keeps_channel_alignment_without_advancing_position() {
        let progress = Arc::new(Progress::default());
        let (sender, receiver) = sync_channel(2);
        let mut source = PcmSource::new(receiver, Arc::clone(&progress));
        assert_eq!(source.next(), Some(0.0));
        assert!(progress.buffering.load(Relaxed));
        read_pcm(&[0_u8, 64, 0, 192, 0][..], &sender, &progress);
        drop(sender);
        for _ in 1..CHUNK_BYTES / 2 {
            assert_eq!(source.next(), Some(0.0));
        }
        assert_eq!(progress.frames.load(Relaxed), 0);
        assert_eq!(source.next(), Some(0.5));
        assert_eq!(source.next(), Some(-0.5));
        assert!(!progress.buffering.load(Relaxed));
        assert_eq!(source.next(), None);
        assert_eq!(progress.frames.load(Relaxed), 1);
    }

    #[cfg(unix)]
    #[test]
    fn pipes_audio_and_distinguishes_clean_eof_from_download_error() {
        use std::time::Instant;

        for (script, expected) in [
            ("printf '\\000\\100\\000\\300'", None),
            (
                "exit 7",
                Some("yt-dlp no pudo recibir el audio de YouTube Music."),
            ),
        ] {
            let mut downloader = Command::new("sh");
            downloader.args(["-c", script]);
            let (stream, mut source) = Stream::spawn(downloader, Command::new("cat")).unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut heard = false;
            while !stream.finished() {
                assert!(Instant::now() < deadline, "la transmisión no finalizó");
                for _ in 0..CHUNK_BYTES / 2 {
                    if source.next() == Some(0.5) {
                        heard = true;
                    }
                }
                thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(stream.failure_message(false), expected);
            assert_eq!(heard, expected.is_none());
        }
    }

    #[cfg(unix)]
    #[test]
    fn stalled_stream_times_out_but_paused_stream_does_not() {
        let mut downloader = Command::new("sleep");
        downloader.arg("5");
        let (stream, _source) = Stream::spawn(downloader, Command::new("cat")).unwrap();
        let expired = Instant::now() - Duration::from_secs(31);
        stream.last_audio.set((0, expired));
        assert!(stream.failure_message(false).is_some());
        stream.last_audio.set((0, expired));
        assert_eq!(stream.failure_message(true), None);
        assert_eq!(stream.failure_message(false), None);
    }
}
