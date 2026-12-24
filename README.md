# TOTOMIX (`v4`)

**Real-Time Windows Voice Mixer • Built in Rust**

TOTOMIX is a native Windows audio mixer written in **100% Rust** with `eframe`, `wasapi`, and `rtrb`. Designed with no WebView or Electron overhead, it captures your microphone at 48 kHz, runs a 13-control real-time voice chain, keeps devices in sync against clock drift, and routes audio to your headphones or a virtual cable.

---

### Key Highlights

* **Native Rust Architecture** — Compiles into a single standalone `.exe` with LTO and symbol stripping enabled (`lto = true`, `strip = true`). Repaints stop when the window is minimized.
* **Real-Time 48 kHz DSP Chain** — Runs a zero-allocation processing chain after initialization with input gain, noise gate, 3-band EQ (low, mid, high), compressor, de-esser, warmth, air, pitch shift, echo, reverb, output gain, and a `-1 dBFS` safety limiter.
* **Adaptive Drift Compensation** — Uses a linear resampler capped at a `0.002` correction factor to absorb clock drift between input and output devices, targeting a `20 ms` ring buffer fill.
* **Presets & Custom Slots** — Includes 9 built-in voice presets (`Studio Clean`, `Beatbox Punch`, `Hall / Auditorium`, `Podcast / Broadcast`, `Gaming Chat`, `Warm Vocal`, `Radio Host`, `Deep Voice`, `Bright Voice`) plus 3 renameable save slots stored in `%APPDATA%\TOTOMIX`.
* **Frameless Dark UI & Global Mute** — Rounded dark-and-gold `egui` interface with live dB meters, a 200-sample voice history graph with a noise gate line, synthesized UI click sounds, and a global `Ctrl+Shift+M` mute shortcut.

---

### Download & Usage

* **`TOTOMIX.exe`** — Portable Windows executable. No installation required.
* **Virtual Audio Cable:** Optional. Install **VB-Cable** if you want to route your processed voice to Discord, OBS, or games using `CABLE Input`.
* **Quick Start:** Select your microphone, `CABLE Input`, and headphones, then click **START**. Use **HEAR ME** to monitor your own voice and `Ctrl+Shift+M` to mute from any app.
* **Settings Storage:** Custom slots, slot names, and tour completion state are saved automatically in `%APPDATA%\TOTOMIX`.
