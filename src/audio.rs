use crate::drift::{ratio, Resampler};
use crate::dsp::{Chain, N, PRESETS};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use wasapi::*;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

const RATE: usize = 48_000;
const TARGET_FILL: usize = 960;

// Keep MUTE global so the shortcut works while the window is minimized.
pub static MUTE: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct Stats {
    pub values: [AtomicU32; N],
    pub error: std::sync::Mutex<String>,
    pub stop: AtomicBool,
    pub preset: AtomicU32,
}

fn find(dir: Direction, wanted: Option<&str>) -> Res<Device> {
    let en = DeviceEnumerator::new()?;
    let Some(wanted) = wanted else {
        return Ok(en.get_default_device(dir)?);
    };
    for d in &en.get_device_collection(dir)? {
        let d = d?;
        if d.get_friendlyname()?
            .to_lowercase()
            .contains(&wanted.to_lowercase())
        {
            return Ok(d);
        }
    }
    Err(format!("Device not found: {wanted}").into())
}

// Request the Pro Audio thread profile from Windows.
fn boost_thread() {
    use windows::core::w;
    use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
    let mut index = 0u32;
    // SAFETY: w!("Pro Audio") is static and `index` stays on the stack during the call.
    if let Err(e) = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index) } {
        eprintln!("MMCSS unavailable: {e}");
    }
}

fn open(dev: &Device, dir: Direction, channels: usize) -> Res<AudioClient> {
    let mut client = dev.get_iaudioclient()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, RATE, channels, None);
    let (period, _) = client.get_device_period()?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: period,
    };
    client.initialize_client(&format, dir, mode, None)?;
    Ok(client)
}

// Read device names on a worker thread so the UI thread stays single-threaded apartment.
pub fn devices() -> (Vec<String>, Vec<String>) {
    let read = |dir| -> Res<Vec<String>> {
        let mut names = Vec::new();
        for d in &DeviceEnumerator::new()?.get_device_collection(dir)? {
            names.push(d?.get_friendlyname()?);
        }
        Ok(names)
    };
    std::thread::spawn(move || {
        let _ = initialize_mta();
        (
            read(Direction::Capture).unwrap_or_default(),
            read(Direction::Render).unwrap_or_default(),
        )
    })
    .join()
    .unwrap_or_default()
}

pub static FADER: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
pub static METER: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
pub static ROUTE: [AtomicBool; 4] = [
    AtomicBool::new(false),
    AtomicBool::new(true),
    AtomicBool::new(false),
    AtomicBool::new(true),
];

fn gain(i: usize) -> f32 {
    10f32.powf(f32::from_bits(FADER[i].load(Relaxed)) / 20.0)
}

fn capture(strip: usize, name: &str, mut tx: Vec<Producer<f32>>, s: &Stats) -> Res<()> {
    initialize_mta().ok()?;
    boost_thread();
    let dev = find(Direction::Capture, Some(name))?;
    let client = open(&dev, Direction::Capture, 1)?;
    let event = client.set_get_eventhandle()?;
    let reader = client.get_audiocaptureclient()?;
    let mut bytes: VecDeque<u8> = VecDeque::with_capacity(RATE * 4);
    let mut chain = Chain::new();
    client.start_stream()?;
    while !s.stop.load(Relaxed) {
        event.wait_for_event(2000)?;
        while reader.get_next_packet_size()?.unwrap_or(0) > 0 {
            reader.read_from_device_to_deque(&mut bytes)?;
            let preset = s.preset.load(Relaxed) as usize;
            let mute = MUTE.load(Relaxed);
            chain.set_values(std::array::from_fn(|i| {
                f32::from_bits(s.values[i].load(Relaxed))
            }));
            let mut peak = 0.0f32;
            while bytes.len() >= 4 {
                let raw: [u8; 4] = std::array::from_fn(|_| bytes.pop_front().unwrap_or(0));
                let x = f32::from_le_bytes(raw);
                let mut x = if x.is_finite() {
                    x.clamp(-1.0, 1.0)
                } else {
                    0.0
                };
                if strip == 0 {
                    x = chain.process(x, preset, mute);
                }
                peak = peak.max(x.abs());
                for t in &mut tx {
                    let _ = t.push(x);
                }
            }
            METER[strip].fetch_max((peak * gain(strip)).to_bits(), Relaxed);
        }
    }
    client.stop_stream()?;
    Ok(())
}

struct Source {
    strip: usize,
    rx: Consumer<f32>,
    resampler: Resampler,
    primed: bool,
    avg: f64,
    ratio: f64,
    gain: f32,
}

fn render(bus: usize, name: &str, mut sources: Vec<Source>, s: &Stats) -> Res<()> {
    initialize_mta().ok()?;
    boost_thread();
    let dev = find(Direction::Render, Some(name))?;
    let client = open(&dev, Direction::Render, 2)?;
    let event = client.set_get_eventhandle()?;
    let writer = client.get_audiorenderclient()?;
    let mut bytes: VecDeque<u8> = VecDeque::with_capacity(RATE * 8);
    client.start_stream()?;
    while !s.stop.load(Relaxed) {
        event.wait_for_event(2000)?;
        let frames = client.get_available_space_in_frames()? as usize;
        for src in &mut sources {
            let fill = src.rx.slots();
            if !src.primed && fill >= TARGET_FILL {
                src.primed = true;
                src.avg = fill as f64;
            }
            src.avg += (fill as f64 - src.avg) * 0.01;
            src.ratio = ratio(src.avg, TARGET_FILL as f64);
        }
        let mut peak = 0.0f32;
        for _ in 0..frames {
            let mut mix = 0.0;
            for src in &mut sources {
                let routed = ROUTE[src.strip * 2 + bus].load(Relaxed);
                let target = if routed { gain(src.strip) } else { 0.0 };
                src.gain += (target - src.gain) * 0.005;
                if src.primed {
                    let rx = &mut src.rx;
                    match src.resampler.next(src.ratio, || rx.pop().ok()) {
                        Some(x) => mix += x * src.gain,
                        None => src.primed = false,
                    }
                }
            }
            let x = (mix * gain(2 + bus)).clamp(-0.98, 0.98);
            peak = peak.max(x.abs());
            bytes.extend(x.to_le_bytes());
            bytes.extend(x.to_le_bytes());
        }
        METER[2 + bus].fetch_max(peak.to_bits(), Relaxed);
        if frames > 0 {
            writer.write_to_device_from_deque(frames, &mut bytes, None)?;
        }
    }
    client.stop_stream()?;
    Ok(())
}

pub struct Engine {
    pub stats: Arc<Stats>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Engine {
    pub fn start(names: [String; 4], preset: usize, values: [f32; N]) -> Self {
        let stats = Arc::new(Stats::default());
        stats
            .preset
            .store(preset.min(PRESETS.len() - 1) as u32, Relaxed);
        for (slot, v) in stats.values.iter().zip(values) {
            slot.store(v.to_bits(), Relaxed);
        }
        let on = |i: usize| names[i] != "Off";
        let mut tx: [Vec<Producer<f32>>; 2] = Default::default();
        let mut sources: [Vec<Source>; 2] = Default::default();
        for strip in (0..2).filter(|&i| on(i)) {
            for bus in (0..2).filter(|&b| on(2 + b)) {
                let (p, rx) = RingBuffer::new(RATE / 5);
                tx[strip].push(p);
                let avg = TARGET_FILL as f64;
                sources[bus].push(Source {
                    strip,
                    rx,
                    resampler: Resampler::default(),
                    primed: false,
                    avg,
                    ratio: 1.0,
                    gain: 0.0,
                });
            }
        }
        let report = |s: &Stats, label: &str, fatal: bool, r: Res<()>| {
            if let Err(e) = r {
                if let Ok(mut msg) = s.error.lock() {
                    *msg = format!("{label}: {e}");
                }
                if fatal {
                    s.stop.store(true, Relaxed);
                }
            }
        };
        let mut threads = Vec::new();
        for (strip, tx) in tx.into_iter().enumerate().filter(|(i, _)| on(*i)) {
            let (s, name) = (stats.clone(), names[strip].clone());
            threads.push(std::thread::spawn(move || {
                report(
                    &s,
                    ["MIC", "AUX"][strip],
                    strip == 0,
                    capture(strip, &name, tx, &s),
                )
            }));
        }
        for (bus, src) in sources.into_iter().enumerate().filter(|(b, _)| on(2 + *b)) {
            let (s, name) = (stats.clone(), names[2 + bus].clone());
            threads.push(std::thread::spawn(move || {
                report(&s, ["A1", "B1"][bus], bus == 1, render(bus, &name, src, &s))
            }));
        }
        Engine { stats, threads }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stats.stop.store(true, Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}
