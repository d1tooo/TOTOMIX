use crate::audio::{devices, Engine, FADER, METER, MUTE, ROUTE};
use crate::dsp::{CONTROLS, N, PRESETS};
use crate::sound::{play, tick, Sound, ENABLED};
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

const GOLD: Color32 = Color32::from_rgb(0xD4, 0xAF, 0x37);
const RED: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);

type Slot = Option<(usize, [f32; N])>;

fn slot_file() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA").unwrap_or_default();
    std::path::Path::new(&base)
        .join("TOTOMIX")
        .join("slots.txt")
}

fn load_names() -> [String; 3] {
    let text =
        std::fs::read_to_string(slot_file().with_file_name("slot_names.txt")).unwrap_or_default();
    let mut lines = text.lines();
    std::array::from_fn(|_| lines.next().unwrap_or("").chars().take(20).collect())
}

fn save_names(names: &[String; 3]) -> std::io::Result<()> {
    let path = slot_file().with_file_name("slot_names.txt");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, names.join("
"))
}

fn save(slots: &[Slot; 3]) -> std::io::Result<()> {
    let mut text = String::new();
    for slot in slots {
        if let Some((preset, values)) = slot {
            text += &preset.to_string();
            for v in values {
                text += &format!(" {v}");
            }
        }
        text.push('
');
    }
    let path = slot_file();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
}

fn load() -> [Slot; 3] {
    let text = std::fs::read_to_string(slot_file()).unwrap_or_default();
    let mut lines = text.lines();
    std::array::from_fn(|_| {
        let mut parts = lines.next()?.split_whitespace();
        let preset: usize = parts.next()?.parse().ok()?;
        let mut values = [0.0; N];
        for (v, (_, min, max)) in values.iter_mut().zip(CONTROLS) {
            *v = parts.next()?.parse::<f32>().ok()?.clamp(min, max);
        }
        Some((preset.min(PRESETS.len() - 1), values))
    })
}

struct App {
    tour: Option<usize>,
    rects: [egui::Rect; 5],
    monitor: String,
    slots: [Slot; 3],
    names: [String; 3],
    renaming: Option<(usize, String)>,
    inputs: Vec<String>,
    outputs: Vec<String>,
    input: String,
    output: String,
    preset: usize,
    values: [f32; N],
    mute: bool,
    engine: Option<Engine>,
    meters: [f32; 4],
    history: std::collections::VecDeque<f32>,
    aux: String,
    error: String,
}

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 780.0])
            .with_decorations(false)
            .with_icon(egui::IconData {
                rgba: include_bytes!("../assets/window64.rgba").to_vec(),
                width: 64,
                height: 64,
            })
            .with_transparent(true)
            .with_resizable(false)
            .with_maximize_button(false),
        ..Default::default()
    };
    eframe::run_native(
        "TOTOMIX",
        options,
        Box::new(|cc| {
            let mut v = egui::Visuals::dark();
            v.panel_fill = Color32::from_rgb(0x0B, 0x0B, 0x0D);
            v.selection.bg_fill = Color32::from_rgb(0x4A, 0x3F, 0x23);
            v.selection.stroke.color = GOLD;
            v.slider_trailing_fill = true;
            cc.egui_ctx.set_visuals(v);
            fonts(&cc.egui_ctx);
            cc.egui_ctx
                .all_styles_mut(|s| s.interaction.selectable_labels = false);
            let (inputs, outputs) = devices();
            let pick = |list: &[String], avoid: &str| {
                list.iter()
                    .find(|n| n.contains("Microphone") && !n.contains(avoid))
                    .or_else(|| list.first())
                    .cloned()
                    .unwrap_or_default()
            };
            let input = pick(&inputs, "CABLE");
            let output = outputs
                .iter()
                .find(|n| n.contains("CABLE Input"))
                .cloned()
                .unwrap_or_default();
            hotkey(cc.egui_ctx.clone());
            Ok(Box::new(App {
                tour: (!tour_flag().exists()).then_some(0),
                rects: [egui::Rect::NOTHING; 5],
                monitor: "Off".into(),
                slots: load(),
                names: load_names(),
                renaming: None,
                inputs,
                outputs,
                input,
                output,
                preset: 0,
                values: PRESETS[0].values,
                mute: false,
                engine: None,
                meters: [0.0; 4],
                history: Default::default(),
                aux: "Off".into(),
                error: String::new(),
            }))
        }),
    )
}

fn head(text: &str, size: f32) -> RichText {
    RichText::new(text).font(egui::FontId::new(
        size,
        egui::FontFamily::Name("head".into()),
    ))
}

fn fonts(ctx: &egui::Context) {
    use egui::{FontData, FontDefinitions, FontFamily};
    let mut f = FontDefinitions::default();
    let body = f.families[&FontFamily::Proportional].clone();
    f.families
        .insert(FontFamily::Name("head".into()), body.clone());
    f.families.insert(FontFamily::Name("logo".into()), body);
    for (file, family) in [
        ("segoeui.ttf", FontFamily::Proportional),
        ("segoeuib.ttf", FontFamily::Monospace),
        ("seguibl.ttf", FontFamily::Name("logo".into())),
        ("segoeuib.ttf", FontFamily::Name("head".into())),
    ] {
        if let Ok(bytes) = std::fs::read(format!("C:\Windows\Fonts\{file}")) {
            f.font_data.insert(
                file.into(),
                std::sync::Arc::new(FontData::from_owned(bytes)),
            );
            f.families.entry(family).or_default().insert(0, file.into());
        }
    }
    ctx.set_fonts(f);
}

fn help(ui: &egui::Ui, on: &egui::Response, title: &str, text: &str) {
    let id = on.id.with("help");
    let t = ui.ctx().animate_bool_with_time(id, on.hovered(), 0.18);
    if t <= 0.0 {
        return;
    }
    let pos = on.rect.left_bottom() + egui::vec2(0.0, 4.0 + (1.0 - t) * 8.0);
    egui::Area::new(id)
        .order(egui::Order::Tooltip)
        .fixed_pos(pos)
        .interactable(false)
        .constrain(true)
        .show(ui.ctx(), |ui| {
            ui.set_opacity(t);
            egui::Frame::new()
                .fill(Color32::from_rgb(0x1E, 0x1E, 0x22))
                .stroke((1.0, GOLD))
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(230.0);
                    ui.label(head(title, 14.0).color(GOLD));
                    ui.label(text);
                });
        });
}

const HELP: [&str; N] = [
    "Microphone volume before processing.",
    "Mutes input below this level. Raise the level to cut fan noise. Lower the level if words clip.",
    "Low frequencies. Boost to add weight. Cut to reduce boom.",
    "Mid frequencies. Cut to reduce a boxy sound.",
    "High frequencies. Boost to add clarity and presence.",
    "Lowers peaks above this threshold. A lower threshold keeps volume more even.",
    "Delayed repeats of your voice.",
    "Early reflections and tail, from a small room to a large hall.",
    "Output volume after processing.",
    "Shifts voice pitch down or up. Set to 0 for no shift.",
    "Reduces sharp s and sh sounds.",
    "Adds saturation for a thicker tone.",
    "Adds high-frequency presence.",
];
const WHITE: Color32 = Color32::from_rgb(0xF0, 0xF0, 0xF2);
const GRAY: Color32 = Color32::from_rgb(0x8C, 0x8C, 0x96);
const BLOCK: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x22);
const LINE: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x30);

fn grid(ui: &egui::Ui) {
    let area = ui.ctx().content_rect().shrink(2.0);
    let line = egui::Stroke::new(1.0, Color32::from_rgb(0x13, 0x13, 0x16));
    for i in 1..(area.width() / 28.0) as i32 {
        ui.painter()
            .vline(area.left() + i as f32 * 28.0, area.y_range(), line);
    }
    for i in 1..(area.height() / 28.0) as i32 {
        ui.painter()
            .hline(area.x_range(), area.top() + i as f32 * 28.0, line);
    }
}

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) -> egui::Rect {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(20, 20, 23, 215))
        .stroke((1.0, LINE))
        .corner_radius(12)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(head(&title.to_uppercase(), 13.0).color(WHITE));
            ui.add_space(4.0);
            add(ui);
        })
        .response
        .rect
}

fn block(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(BLOCK)
        .corner_radius(8)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn db_text(level: f32) -> String {
    let db = 20.0 * level.max(1e-6).log10();
    if db <= -60.0 {
        "-inf".into()
    } else {
        format!("{db:.0} dB")
    }
}

fn tick_steps(ui: &egui::Ui, r: &egui::Response, before: i32, now: i32) {
    let key = r.id.with("tick");
    if r.is_pointer_button_down_on() || r.clicked() || r.drag_stopped() {
        let mut from = ui.data_mut(|d| d.get_temp::<i32>(key)).unwrap_or(before);
        if r.dragged() {
            if now != from {
                tick();
            }
            from = now;
        } else if r.clicked() {
            tick();
        }
        if r.clicked() || r.drag_stopped() {
            ui.data_mut(|d| d.remove::<i32>(key));
        } else {
            ui.data_mut(|d| d.insert_temp(key, from));
        }
    } else if r.changed() && now != before {
        tick();
    }
}

fn dot(ui: &mut egui::Ui, color: Color32) -> bool {
    let (r, response) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    glow(ui, &response, 9.0);
    ui.painter().circle_filled(r.center(), 7.5, color);
    response.clicked()
}

fn glow(ui: &egui::Ui, on: &egui::Response, radius: f32) {
    static HOVERED: AtomicU64 = AtomicU64::new(0);
    let id = on.id.value();
    if on.clicked() {
        play(Sound::Click);
    } else if on.hovered() && HOVERED.swap(id, Relaxed) != id {
        play(Sound::Hover);
    }
    halo(ui, on, radius);
}

fn halo(ui: &egui::Ui, on: &egui::Response, radius: f32) {
    let t = ui
        .ctx()
        .animate_bool_with_time(on.id.with("glow"), on.hovered(), 0.15);
    if t <= 0.0 {
        return;
    }
    for i in 1..=5 {
        let alpha = (t * (60.0 - 11.0 * i as f32)) as u8;
        let color = Color32::from_rgba_unmultiplied(0xE5, 0xC1, 0x58, alpha);
        ui.painter().rect_stroke(
            on.rect.expand(i as f32),
            radius + i as f32,
            (1.0, color),
            egui::StrokeKind::Middle,
        );
    }
}

fn book(ui: &mut egui::Ui) -> bool {
    let (r, response) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::click());
    glow(ui, &response, 19.0);
    let hot = response.hovered();
    let (fill, edge, ink) = if hot {
        (GOLD, Color32::BLACK, Color32::BLACK)
    } else {
        (
            Color32::from_rgba_unmultiplied(201, 162, 39, 20),
            GOLD,
            GOLD,
        )
    };
    let painter = ui.painter();
    painter.circle(r.center(), 18.0, fill, (1.5, edge));
    let at = |x: f32, y: f32| r.center() + egui::vec2(x, y);
    let pen = egui::Stroke::new(1.6, ink);
    for side in [-1.0, 1.0] {
        let page = vec![
            at(0.0, -5.0),
            at(side * 4.0, -7.0),
            at(side * 10.0, -6.0),
            at(side * 10.0, 6.0),
            at(side * 4.0, 5.0),
            at(0.0, 7.0),
        ];
        painter.add(egui::Shape::line(page, pen));
    }
    painter.line_segment([at(0.0, -5.0), at(0.0, 7.0)], pen);
    response.on_hover_text("Show the guide").clicked()
}

fn meter(ui: &mut egui::Ui, label: &str, level: f32) {
    let db = 20.0 * level.max(1e-6).log10();
    ui.horizontal(|ui| {
        ui.label(label);
        let color = if db > -3.0 { RED } else { GOLD };
        ui.add(
            egui::ProgressBar::new((db + 60.0) / 60.0)
                .fill(color)
                .desired_height(8.0),
        );
    });
}

const TOUR: [&str; 5] = [
    "Step 1: select your microphone, CABLE Input, and headphones.",
    "Step 2: select START. HEAR ME turns on monitoring. Ctrl+Shift+M toggles mute.",
    "The gate cuts background noise. Equalizer bands shape tone. The compressor evens out volume.",
    "Effects and enhancers. Pitch at 0 leaves pitch unchanged.",
    "Select a preset, adjust controls, and save to slot 1, 2, or 3.",
];

fn tour_flag() -> std::path::PathBuf {
    slot_file().with_file_name("tour_done")
}

fn hotkey(ctx: egui::Context) {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG};
    std::thread::spawn(move || {
        let mods = MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT;
        // SAFETY: RegisterHotKey registers a thread hotkey without a window, and `msg` stays valid across GetMessageW calls.
        unsafe {
            if RegisterHotKey(None, 1, mods, u32::from(b'M')).is_err() {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                MUTE.fetch_xor(true, Relaxed);
                ctx.request_repaint();
            }
        }
    });
}

const HISTORY: usize = 200;
const NAMES: [&str; N] = [
    "Mic Loudness",
    "Remove Background Noise",
    "Bass",
    "Middle",
    "Treble",
    "Keep Volume Steady",
    "Echo",
    "Room Sound",
    "Final Loudness",
    "Voice Pitch",
    "Soften Harsh S",
    "Warmth",
    "Brightness",
];

fn pick(ui: &mut egui::Ui, label: &str, value: &mut String, list: Vec<String>) -> bool {
    let before = value.clone();
    ui.label(label);
    let combo = egui::ComboBox::from_id_salt(label)
        .width(ui.available_width() - 8.0)
        .truncate()
        .selected_text(value.as_str())
        .show_ui(ui, |ui| {
            for n in &list {
                ui.selectable_value(value, n.clone(), n);
            }
        });
    glow(ui, &combo.response, 4.0);
    before != *value
}

fn big(ui: &mut egui::Ui, text: &str, active: bool) -> bool {
    let color = if active {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    let fill = if active {
        GOLD
    } else {
        Color32::from_rgb(0x1E, 0x1E, 0x22)
    };
    let size = egui::vec2(ui.available_width(), 34.0);
    let r = ui.add(
        egui::Button::new(head(text, 18.0).color(color))
            .fill(fill)
            .min_size(size),
    );
    glow(ui, &r, 4.0);
    r.clicked()
}

fn volume(ui: &mut egui::Ui, i: usize) {
    let mut db = f32::from_bits(FADER[i].load(Relaxed));
    let before = db.round() as i32;
    ui.spacing_mut().slider_width = (ui.available_width() - 62.0).max(100.0);
    ui.horizontal(|ui| {
        let r = ui.add(egui::Slider::new(&mut db, -30.0..=6.0).show_value(false));
        tick_steps(ui, &r, before, db.round() as i32);
        ui.label(head(&format!("{db:+.0} dB"), 14.0).color(WHITE));
    });
    FADER[i].store(db.to_bits(), Relaxed);
}

impl App {
    fn layout(&mut self, ui: &mut egui::Ui) -> bool {
        let mut restart = false;
        let bar =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 40.0));
        if ui
            .interact(bar, ui.id().with("titlebar"), egui::Sense::drag())
            .drag_started()
        {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let running = self.engine.is_some();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("TOTOMIX")
                    .font(egui::FontId::new(
                        28.0,
                        egui::FontFamily::Name("logo".into()),
                    ))
                    .color(GOLD),
            );
            let (state, color) = if !running {
                ("STOPPED", GRAY)
            } else if self.mute {
                ("MIC MUTED", RED)
            } else {
                ("LIVE", GOLD)
            };
            egui::Frame::new()
                .stroke((1.0, color))
                .corner_radius(6)
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.label(head(state, 12.0).color(color));
                });
            ui.colored_label(RED, &self.error);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if dot(ui, RED) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if dot(ui, Color32::from_rgb(0xF5, 0x9E, 0x0B)) {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                ui.add_space(10.0);
                if book(ui) {
                    self.tour = Some(0);
                }
                let on = ENABLED.load(Relaxed);
                let r = ui.button(if on { "Sounds: on" } else { "Sounds: off" });
                glow(ui, &r, 4.0);
                if r.clicked() {
                    ENABLED.store(!on, Relaxed);
                }
            });
        });
        ui.columns(3, |col| {
            self.rects[0] = card(&mut col[0], "1. Devices", |ui| {
                ui.set_min_height(286.0);
                restart |= pick(ui, "Your microphone", &mut self.input, self.inputs.clone());
                restart |= pick(
                    ui,
                    "Send voice to (CABLE Input)",
                    &mut self.output,
                    self.outputs.clone(),
                );
                let phones = std::iter::once("Off".to_string())
                    .chain(
                        self.outputs
                            .iter()
                            .filter(|n| !n.contains("CABLE"))
                            .cloned(),
                    )
                    .collect();
                restart |= pick(ui, "Your headphones", &mut self.monitor, phones);
                ui.add_space(6.0);
                ui.collapsing("Second input (optional)", |ui| {
                    let list = std::iter::once("Off".to_string())
                        .chain(self.inputs.iter().cloned())
                        .collect();
                    restart |= pick(ui, "Input", &mut self.aux, list);
                    volume(ui, 1);
                });
            });
            self.rects[1] = card(&mut col[1], "2. Go live", |ui| {
                ui.set_min_height(286.0);
                block(ui, |ui| {
                    ui.columns(3, |c| {
                        let stats = [
                            ("MIC", db_text(self.meters[0])),
                            ("SENT", db_text(self.meters[3])),
                            ("BUFFER", "20 ms".into()),
                        ];
                        for (ui, (label, value)) in c.iter_mut().zip(stats) {
                            ui.vertical_centered(|ui| {
                                ui.label(head(label, 11.0).color(GRAY));
                                ui.label(head(&value, 22.0).color(WHITE));
                            });
                        }
                    });
                    meter(ui, "", self.meters[0]);
                });
                if big(ui, if running { "STOP" } else { "START" }, !running) {
                    if running {
                        self.engine = None;
                    } else if self.output.is_empty()
                        || self.input.contains("CABLE Output")
                        || self.aux.contains("CABLE Output")
                    {
                        self.error = "Pick a real microphone and CABLE Input.".into();
                    } else {
                        self.error.clear();
                        self.engine = Some(self.start());
                    }
                }
                ui.columns(2, |c| {
                    if big(
                        &mut c[0],
                        if self.mute { "UNMUTE" } else { "MUTE" },
                        self.mute,
                    ) {
                        MUTE.fetch_xor(true, Relaxed);
                    }
                    let hearing = ROUTE[0].load(Relaxed);
                    if big(
                        &mut c[1],
                        if hearing { "HEARING" } else { "HEAR ME" },
                        hearing,
                    ) {
                        if !hearing && self.monitor == "Off" {
                            self.error = "Choose your headphones first.".into();
                        } else {
                            ROUTE[0].store(!hearing, Relaxed);
                            ROUTE[2].store(!hearing, Relaxed);
                            self.error.clear();
                        }
                    }
                });
                ui.label(head("HEADPHONE VOLUME", 11.0).color(GRAY));
                volume(ui, 2);
            });
            self.rects[4] = card(&mut col[2], "3. Voice style", |ui| {
                ui.set_min_height(286.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.columns(2, |half| {
                    for (i, p) in PRESETS.iter().enumerate() {
                        let ui = &mut half[i % 2];
                        let active = self.preset == i;
                        let text =
                            head(p.name, 13.0).color(if active { Color32::BLACK } else { WHITE });
                        let fill = if active { GOLD } else { Color32::TRANSPARENT };
                        let r = ui.add(
                            egui::Button::new(text)
                                .fill(fill)
                                .min_size(egui::vec2(ui.available_width(), 22.0)),
                        );
                        glow(ui, &r, 4.0);
                        if r.clicked() {
                            self.preset = i;
                            self.values = p.values;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.label(head("CUSTOM SLOTS", 11.0).color(GRAY));
                block(ui, |ui| {
                    for slot in 0..3 {
                        let saved = self.slots[slot];
                        let active = saved == Some((self.preset, self.values));
                        ui.horizontal(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(egui::vec2(8.0, 20.0), egui::Sense::hover());
                            ui.painter().circle_filled(
                                dot.center(),
                                3.5,
                                if active { GOLD } else { LINE },
                            );
                            ui.label(head(&format!("{}", slot + 1), 13.0).color(GRAY));
                            let preset_name = saved.map_or("Empty", |(p, _)| PRESETS[p].name);
                            let width = ui.available_width()
                                - 110.0
                                - 2.0 * ui.spacing().item_spacing.x
                                - 6.0;
                            if let Some((_, draft)) =
                                self.renaming.as_mut().filter(|(i, _)| *i == slot)
                            {
                                let edit = ui.add_sized(
                                    [width, 20.0],
                                    egui::TextEdit::singleline(draft)
                                        .desired_width(width - 10.0)
                                        .char_limit(20)
                                        .hint_text("Type a name"),
                                );
                                if edit.lost_focus() {
                                    if !ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                        self.names[slot] = draft.trim().to_string();
                                        if let Err(e) = save_names(&self.names) {
                                            self.error = format!("Save failed: {e}");
                                        }
                                    }
                                    self.renaming = None;
                                } else {
                                    edit.request_focus();
                                }
                            } else {
                                let custom = &self.names[slot];
                                let name = if custom.is_empty() {
                                    preset_name
                                } else {
                                    custom.as_str()
                                };
                                let text = head(name, 13.0).color(if active {
                                    GOLD
                                } else if saved.is_some() {
                                    WHITE
                                } else {
                                    GRAY
                                });
                                let load = ui
                                    .add_enabled_ui(saved.is_some(), |ui| {
                                        ui.add_sized(
                                            [width, 20.0],
                                            egui::Button::new(text)
                                                .frame(false)
                                                .truncate()
                                                .right_text(""),
                                        )
                                    })
                                    .inner
                                    .on_hover_text(preset_name);
                                glow(ui, &load, 4.0);
                                if load.clicked() {
                                    if let Some(v) = saved {
                                        (self.preset, self.values) = v;
                                    }
                                }
                            }
                            let rename =
                                ui.add_sized([60.0, 20.0], egui::Button::new(head("Rename", 12.0)));
                            glow(ui, &rename, 4.0);
                            if rename.clicked() {
                                self.renaming = Some((slot, self.names[slot].clone()));
                            }
                            let r = ui.add_sized(
                                [50.0, 20.0],
                                egui::Button::new(head("Save", 12.0)).stroke((1.0, LINE)),
                            );
                            glow(ui, &r, 4.0);
                            if r.clicked() {
                                self.slots[slot] = Some((self.preset, self.values));
                                if let Err(e) = save(&self.slots) {
                                    self.error = format!("Save failed: {e}");
                                }
                            }
                        });
                    }
                });
            });
        });
        ui.columns(3, |col| {
            self.rects[2] = card(&mut col[0], "Clean up", |ui| {
                self.sliders(ui, &[0, 1, 5, 10, 8])
            });
            card(&mut col[1], "Tone", |ui| {
                self.sliders(ui, &[2, 3, 4, 12, 11])
            });
            self.rects[3] = card(&mut col[2], "Effects", |ui| {
                self.sliders(ui, &[9, 6, 7]);
                ui.add_space(8.0);
                let r = ui.add_sized(
                    [ui.available_width(), 28.0],
                    egui::Button::new(head("Reset to preset", 13.0)).stroke((1.0, LINE)),
                );
                glow(ui, &r, 4.0);
                if r.clicked() {
                    self.values = PRESETS[self.preset].values;
                }
            });
        });
        card(
            ui,
            "Your voice. Input below the gold line stays muted as noise.",
            |ui| {
                let height = (ui.available_height() - 30.0).max(50.0);
                let (r, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), height),
                    egui::Sense::hover(),
                );
                let y = |db: f32| r.bottom() - ((db + 60.0) / 60.0).clamp(0.0, 1.0) * r.height();
                let step = r.width() / HISTORY as f32;
                for (i, level) in self.history.iter().enumerate() {
                    let db = 20.0 * level.max(1e-6).log10();
                    let x = r.left() + i as f32 * step;
                    let bar = egui::Rect::from_x_y_ranges(x..=x + step * 0.7, y(db)..=r.bottom());
                    ui.painter()
                        .rect_filled(bar, 0, if db > -3.0 { RED } else { GRAY });
                }
                ui.painter()
                    .hline(r.x_range(), y(self.values[1]), (1.0, GOLD));
            },
        );
        restart
    }

    fn sliders(&mut self, ui: &mut egui::Ui, list: &[usize]) {
        ui.set_min_height(204.0);
        ui.spacing_mut().slider_width = ui.available_width() - 8.0;
        ui.spacing_mut().item_spacing.y = 2.0;
        for &i in list {
            let (_, min, max) = CONTROLS[i];
            let (from, to) = if i == 5 { (max, min) } else { (min, max) };
            let signed = matches!(i, 2 | 3 | 4 | 9);
            let step = move |v: f32| {
                if signed {
                    v.round() as i32
                } else {
                    ((v - from) / (to - from) * 100.0).round() as i32
                }
            };
            let before = step(self.values[i]);
            let changed = self.values[i] != PRESETS[self.preset].values[i];
            let row = ui.horizontal(|ui| {
                ui.label(RichText::new(NAMES[i]).size(12.0).color(GRAY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = if signed {
                        format!("{before:+}")
                    } else {
                        format!("{before}%")
                    };
                    ui.label(head(&text, 15.0).color(if changed { GOLD } else { WHITE }));
                });
            });
            let slider =
                ui.add(egui::Slider::new(&mut self.values[i], from..=to).show_value(false));
            tick_steps(ui, &slider, before, step(self.values[i]));
            halo(ui, &slider, 8.0);
            help(ui, &row.response.union(slider), NAMES[i], HELP[i]);
        }
    }

    fn tour_overlay(&mut self, ctx: &egui::Context) {
        let Some(step) = self.tour else { return };
        let screen = ctx.content_rect();
        let target = self.rects[step].expand(4.0);
        let below = target.center().y < screen.center().y;
        let y = if below {
            screen.bottom() - 130.0
        } else {
            screen.top() + 40.0
        };
        let pos = egui::pos2(screen.center().x - 180.0, y);
        egui::Area::new(egui::Id::new("tour_dim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_response(screen.size(), egui::Sense::click_and_drag());
                let dim = Color32::from_black_alpha(190);
                let (s, t) = (screen, target);
                for r in [
                    egui::Rect::from_min_max(s.min, egui::pos2(s.right(), t.top())),
                    egui::Rect::from_min_max(egui::pos2(s.left(), t.bottom()), s.max),
                    egui::Rect::from_min_max(egui::pos2(s.left(), t.top()), t.left_bottom()),
                    egui::Rect::from_min_max(t.right_top(), egui::pos2(s.right(), t.bottom())),
                ] {
                    ui.painter().rect_filled(r, 0, dim);
                }
                let gold = egui::Stroke::new(2.0, GOLD);
                ui.painter()
                    .rect_stroke(t, 10, gold, egui::StrokeKind::Outside);
                let from = egui::pos2(screen.center().x, if below { y } else { y + 90.0 });
                let to = egui::pos2(t.center().x, if below { t.bottom() } else { t.top() });
                ui.painter().line_segment([from, to], gold);
            });
        let mut next = Some(step);
        egui::Area::new(egui::Id::new("tour_card"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                card(ui, &format!("STEP {} / {}", step + 1, TOUR.len()), |ui| {
                    ui.label(TOUR[step]);
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(step > 0, egui::Button::new("Back"))
                            .clicked()
                        {
                            next = Some(step - 1);
                        }
                        if ui.button("Next").clicked() {
                            next = (step + 1 < TOUR.len()).then_some(step + 1);
                        }
                        if ui.button("Skip").clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::Escape))
                        {
                            next = None;
                        }
                    });
                });
            });
        if next.is_none() {
            let _ = std::fs::create_dir_all(slot_file().with_file_name(""));
            let _ = std::fs::write(tour_flag(), "");
        }
        if next.is_some() && next != self.tour {
            play(Sound::Step);
        }
        self.tour = next;
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let mut restart = false;
        self.mute = MUTE.load(Relaxed);
        ui.painter().rect(
            ui.ctx().content_rect(),
            16,
            Color32::from_rgb(0x0B, 0x0B, 0x0D),
            (1.0, Color32::from_rgb(0x4A, 0x3F, 0x23)),
            egui::StrokeKind::Inside,
        );
        grid(ui);
        egui::Frame::new()
            .inner_margin(12)
            .show(ui, |ui| restart = self.layout(ui));
        self.tour_overlay(ui.ctx());

        if restart && self.engine.is_some() {
            self.engine = None;
            self.engine = Some(self.start());
        }
        let mut failed = false;
        if let Some(e) = &self.engine {
            let s = &e.stats;
            s.preset.store(self.preset as u32, Relaxed);
            for (slot, v) in s.values.iter().zip(self.values) {
                slot.store(v.to_bits(), Relaxed);
            }
            if let Ok(m) = s.error.lock() {
                if !m.is_empty() {
                    self.error.clone_from(&m);
                }
            }
            if s.stop.load(Relaxed) {
                failed = true;
                self.error = s.error.lock().map(|m| m.clone()).unwrap_or_default();
            }
        }
        if failed {
            self.engine = None;
        }
        for (m, a) in self.meters.iter_mut().zip(&METER) {
            *m = f32::from_bits(a.swap(0, Relaxed)).max(*m * 0.85);
        }
        if self.engine.is_some() {
            self.history.push_back(self.meters[0]);
            while self.history.len() > HISTORY {
                self.history.pop_front();
            }
            let (minimized, focused) = ui.input(|i| {
                let view = i.viewport();
                (view.minimized == Some(true), view.focused != Some(false))
            });
            if !minimized {
                let wait = if focused { 33 } else { 100 };
                ui.ctx().request_repaint_after(Duration::from_millis(wait));
            }
        }
    }
}

impl App {
    fn start(&self) -> Engine {
        let names = [&self.input, &self.aux, &self.monitor, &self.output].map(Clone::clone);
        Engine::start(names, self.preset, self.values)
    }
}
