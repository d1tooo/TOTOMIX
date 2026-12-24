use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

pub static ENABLED: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy)]
pub enum Sound {
    Hover,
    Click,
    Step,
    Tick,
}

fn wav(notes: &[(f32, f32)], volume: f32) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let mut pcm = Vec::new();
    for &(freq, seconds) in notes {
        let n = (RATE as f32 * seconds) as usize;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let envelope = (t * 500.0).min(1.0) * (1.0 - i as f32 / n as f32).powi(3);
            let x = (t * freq * std::f32::consts::TAU).sin() * envelope * volume;
            pcm.extend(((x * 32767.0) as i16).to_le_bytes());
        }
    }
    let size = pcm.len() as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend([16u32.to_le_bytes(), 0x0001_0001u32.to_le_bytes()].concat());
    out.extend([RATE.to_le_bytes(), (RATE * 2).to_le_bytes()].concat());
    out.extend(0x0010_0002u32.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(pcm);
    out
}

pub fn play(sound: Sound) {
    static BANK: OnceLock<[Vec<u8>; 4]> = OnceLock::new();
    if !ENABLED.load(Relaxed) {
        return;
    }
    let bank = BANK.get_or_init(|| {
        [
            wav(&[(1900.0, 0.025)], 0.05),
            wav(&[(820.0, 0.06)], 0.18),
            wav(&[(660.0, 0.07), (990.0, 0.11)], 0.15),
            wav(&[(1500.0, 0.012), (0.0, 0.02)], 0.14),
        ]
    });
    let data = PCWSTR(bank[sound as usize].as_ptr().cast());
    // SAFETY: `bank` holds the WAV bytes in a static buffer for the duration of playback.
    let _ = unsafe { PlaySoundW(data, None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

pub fn tick() {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let Ok(mut last) = LAST.lock() else { return };
    if last.is_some_and(|t| t.elapsed().as_millis() < 35) {
        return;
    }
    *last = Some(std::time::Instant::now());
    play(Sound::Tick);
}
