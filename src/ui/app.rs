//! Aplicación gráfica de Discarium (egui/eframe).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Layout, Margin, RichText, ScrollArea, Stroke, Ui, Vec2,
};
use serde::{Deserialize, Serialize};

use discarium::backend::Backend;
use discarium::core::model::{
    DriveInfo, DriveState, JobResult, JobStatus, MediaInfo, MediaKind, Phase, ProfileKind,
    ProgressEvent, ReadPolicy, APP_VERSION,
};
use discarium::engine::{run_job, JobError};
use discarium::i18n::{sector_progress, strings, Lang, Strings};
use discarium::output::{self, format_bytes, format_thousands, validate_destination};

use super::icon;
use super::theme::{self, Palette};

/// Configuración mínima persistente (tema, idioma y última carpeta).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Config {
    dark: Option<bool>,
    lang: Option<String>,
    destination: Option<String>,
}

fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("discarium").join("config.json"))
}

fn load_config() -> Config {
    config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_config(cfg: &Config) {
    let Some(path) = config_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(path, text);
    }
}

enum EngineMsg {
    Event(ProgressEvent),
    Done(Result<Box<JobResult>, JobError>),
}

struct RunningJob {
    cancel: Arc<AtomicBool>,
    rx: Receiver<EngineMsg>,
}

struct ProbeResult {
    path: String,
    result: Result<MediaInfo, String>,
}

#[derive(Clone, Default)]
struct ProgressSnapshot {
    sectors_done: u32,
    total: u32,
    speed_bytes_s: f64,
    elapsed_secs: f64,
    verify_fraction: Option<f32>,
    verify_detail: String,
}

#[derive(Clone)]
enum Outcome {
    Finished(Box<JobResult>),
    Failed(String),
}

/// Estado de la aplicación.
pub struct DiscariumApp {
    backend: Arc<Backend>,
    lang: Lang,
    strings: &'static Strings,
    dark: bool,
    palette: Palette,
    style_dirty: bool,

    drives: Vec<DriveInfo>,
    selected: Option<usize>,
    probe_rx: Option<Receiver<ProbeResult>>,
    probing_path: Option<String>,
    media: Option<MediaInfo>,
    probe_error: Option<String>,

    destination: String,
    last_destination: String,
    dest_error: Option<String>,
    dest_ok: bool,
    preview_dir: Option<PathBuf>,
    needed_bytes: Option<u64>,
    available_bytes: Option<u64>,

    job: Option<RunningJob>,
    phase: Option<Phase>,
    progress: ProgressSnapshot,
    log: Vec<String>,
    outcome: Option<Outcome>,
    details_open: bool,
    scroll_to: Option<ScrollTarget>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollTarget {
    Action,
    Result,
}

impl DiscariumApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = load_config();
        let lang = cfg.lang.as_deref().map(Lang::from_code).unwrap_or(Lang::Es);
        let dark = cfg.dark.unwrap_or(false);
        let backend = Arc::new(Backend::system());
        let destination = std::env::var("DISCARIUM_DESTINATION")
            .ok()
            .or(cfg.destination)
            .unwrap_or_default();
        let mut app = DiscariumApp {
            backend,
            lang,
            strings: strings(lang),
            dark,
            palette: Palette::for_mode(dark),
            style_dirty: true,
            drives: Vec::new(),
            selected: None,
            probe_rx: None,
            probing_path: None,
            media: None,
            probe_error: None,
            destination: destination.clone(),
            last_destination: String::new(),
            dest_error: None,
            dest_ok: false,
            preview_dir: None,
            needed_bytes: None,
            available_bytes: None,
            job: None,
            phase: None,
            progress: ProgressSnapshot::default(),
            log: Vec::new(),
            outcome: None,
            details_open: false,
            scroll_to: None,
        };
        theme::apply(&cc.egui_ctx, &app.palette);
        app.style_dirty = false;
        app.refresh_drives();
        app
    }

    fn persist(&self) {
        save_config(&Config {
            dark: Some(self.dark),
            lang: Some(self.lang.code().to_string()),
            destination: if self.destination.is_empty() {
                None
            } else {
                Some(self.destination.clone())
            },
        });
    }

    fn refresh_drives(&mut self) {
        let previous = self
            .selected
            .and_then(|i| self.drives.get(i))
            .map(|d| d.path.clone());
        self.drives = self.backend.list_drives();
        self.selected = previous
            .and_then(|p| self.drives.iter().position(|d| d.path == p))
            .or(if self.drives.is_empty() {
                None
            } else {
                Some(0)
            });
        self.media = None;
        self.probe_error = None;
        self.start_probe();
    }

    fn selected_drive(&self) -> Option<&DriveInfo> {
        self.selected.and_then(|i| self.drives.get(i))
    }

    fn start_probe(&mut self) {
        self.media = None;
        self.probe_error = None;
        let Some(drive) = self.selected_drive().cloned() else {
            return;
        };
        if drive.state != DriveState::Ready {
            return;
        }
        let backend = self.backend.clone();
        let (tx, rx) = channel();
        let path = drive.path.clone();
        let path_thread = path.clone();
        std::thread::spawn(move || {
            let result = backend
                .open_source(&drive)
                .map(|src| src.media().clone())
                .map_err(|e| e.to_string());
            let _ = tx.send(ProbeResult {
                path: path_thread,
                result,
            });
        });
        self.probe_rx = Some(rx);
        self.probing_path = Some(path);
    }

    fn poll_probe(&mut self, ctx: &egui::Context) {
        if self.probe_rx.is_none() {
            return;
        }
        let received = self
            .probe_rx
            .as_ref()
            .map(|rx| rx.try_recv())
            .unwrap_or(Err(std::sync::mpsc::TryRecvError::Disconnected));
        match received {
            Ok(res) => {
                self.probe_rx = None;
                self.probing_path = None;
                let current = self.selected_drive().map(|d| d.path.clone());
                if current.as_deref() == Some(res.path.as_str()) {
                    match res.result {
                        Ok(media) => {
                            self.media = Some(media);
                            self.probe_error = None;
                            self.refresh_destination();
                        }
                        Err(e) => {
                            self.media = None;
                            self.probe_error = Some(e);
                        }
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.probe_rx = None;
                self.probing_path = None;
            }
        }
    }

    fn poll_job(&mut self, ctx: &egui::Context) {
        let mut finished = false;
        let mut received: Vec<EngineMsg> = Vec::new();
        if let Some(job) = &self.job {
            for _ in 0..256 {
                match job.rx.try_recv() {
                    Ok(msg) => received.push(msg),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        finished = true;
                        break;
                    }
                }
            }
        }
        for msg in received {
            match msg {
                EngineMsg::Event(ev) => match ev {
                    ProgressEvent::Phase(p) => self.phase = Some(p),
                    ProgressEvent::Reading {
                        sectors_done,
                        total,
                        speed_bytes_s,
                        elapsed_secs,
                        ..
                    } => {
                        self.progress.sectors_done = sectors_done;
                        self.progress.total = total;
                        self.progress.speed_bytes_s = speed_bytes_s;
                        self.progress.elapsed_secs = elapsed_secs;
                    }
                    ProgressEvent::Verifying { fraction, detail } => {
                        self.progress.verify_fraction = fraction;
                        self.progress.verify_detail = detail;
                    }
                    ProgressEvent::Log(text) => self.push_log(text),
                },
                EngineMsg::Done(result) => {
                    self.outcome = Some(match result {
                        Ok(job) => Outcome::Finished(job),
                        Err(e) => Outcome::Failed(e.to_string()),
                    });
                    finished = true;
                }
            }
        }
        if finished {
            self.job = None;
            self.phase = None;
            self.refresh_destination();
            if self.outcome.is_some() {
                self.scroll_to = Some(ScrollTarget::Result);
            }
        } else if self.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    fn push_log(&mut self, text: String) {
        self.log.push(text);
        if self.log.len() > 400 {
            let excess = self.log.len() - 400;
            self.log.drain(0..excess);
        }
    }

    /// Recalcula la validación del destino si el texto ha cambiado.
    fn refresh_destination(&mut self) {
        let dest = self.destination.trim().to_string();
        self.dest_error = None;
        self.dest_ok = false;
        self.preview_dir = None;
        self.needed_bytes = self.media.as_ref().map(output::estimate_needed_bytes);
        self.available_bytes = None;

        if dest.is_empty() {
            return;
        }
        let path = PathBuf::from(&dest);
        match validate_destination(&path) {
            Err(output::OutputError::NotADirectory(msg)) => {
                self.dest_error = Some(msg);
            }
            Err(e) => {
                self.dest_error = Some(e.to_string());
            }
            Ok(canonical) => {
                let label = self.media.as_ref().and_then(|m| m.label.as_deref());
                self.preview_dir = output::preview_output_dir(&canonical, label);
                match discarium::backend::linux::available_space(&canonical) {
                    Some(avail) => {
                        self.available_bytes = Some(avail);
                        if let Some(needed) = self.needed_bytes {
                            if avail < needed {
                                self.dest_error = Some(self.strings.dest_no_space.to_string());
                            } else {
                                self.dest_ok = true;
                            }
                        } else {
                            self.dest_ok = true;
                        }
                    }
                    None => {
                        self.dest_error = Some(self.strings.dest_invalid.to_string());
                    }
                }
            }
        }
        self.last_destination = self.destination.clone();
    }

    fn can_start(&self) -> bool {
        self.job.is_none()
            && self.dest_ok
            && self.media.as_ref().map(|m| m.supported).unwrap_or(false)
    }

    fn start_job(&mut self, ctx: &egui::Context) {
        if !self.can_start() {
            return;
        }
        let (Some(drive), Some(_media)) = (self.selected_drive().cloned(), self.media.clone())
        else {
            return;
        };
        let dest = PathBuf::from(self.destination.trim());
        let backend = self.backend.clone();
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_thread = cancel.clone();
        let tx_events = tx.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<Box<JobResult>, JobError> {
                let mut source = backend
                    .open_source(&drive)
                    .map_err(|e| JobError::Io(e.to_string()))?;
                // Comprueba que el medio sigue siendo el mismo que se mostró.
                let policy = ReadPolicy::default();
                run_job(
                    source.as_mut(),
                    &drive,
                    &dest,
                    &policy,
                    &cancel_thread,
                    &mut |ev| {
                        let _ = tx_events.send(EngineMsg::Event(ev));
                    },
                )
                .map(Box::new)
            })();
            let _ = tx.send(EngineMsg::Done(result));
        });
        self.job = Some(RunningJob { cancel, rx });
        self.outcome = None;
        self.log.clear();
        self.progress = ProgressSnapshot::default();
        self.phase = Some(Phase::Preparing);
        self.scroll_to = Some(ScrollTarget::Action);
        ctx.request_repaint();
    }

    fn style_toggle(&mut self, ctx: &egui::Context) {
        self.dark = !self.dark;
        self.palette = Palette::for_mode(self.dark);
        theme::apply(ctx, &self.palette);
        self.persist();
    }

    fn lang_toggle(&mut self) {
        self.lang = self.lang.other();
        self.strings = strings(self.lang);
        self.persist();
    }

    /// Abre una ruta con la aplicación predeterminada del escritorio.
    fn open_external(path: &Path) {
        let _ = std::process::Command::new("xdg-open")
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// Tarjeta visual con borde redondeado. Devuelve el valor interno y su rectángulo.
fn card_rect<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> (R, egui::Rect) {
    let response = egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.card_stroke))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add(ui)
        });
    (response.inner, response.response.rect)
}

/// Tarjeta visual con borde redondeado.
fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_rect(ui, p, add).0
}

/// Par clave-valor sin salto de fila (permite rejillas de dos pares por fila).
fn kv_pair(ui: &mut Ui, p: &Palette, key: &str, value: &str) {
    ui.label(RichText::new(key).size(13.0).color(p.text_weak));
    ui.label(RichText::new(value).size(13.5).color(p.text));
}

fn section_title(ui: &mut Ui, p: &Palette, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(4.0, 15.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(2), p.accent);
        ui.add_space(2.0);
        ui.label(RichText::new(title).size(15.5).strong().color(p.text));
    });
    ui.add_space(2.0);
}

fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.5).strong().color(fg));
        });
}

fn banner(ui: &mut Ui, p: &Palette, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(text).size(13.5).color(fg).strong());
        });
    let _ = p;
}

fn kv_row(ui: &mut Ui, p: &Palette, key: &str, value: &str) {
    ui.label(RichText::new(key).size(13.0).color(p.text_weak));
    ui.label(RichText::new(value).size(13.5).color(p.text));
    ui.end_row();
}

impl eframe::App for DiscariumApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_probe(ctx);
        self.poll_job(ctx);
        if self.destination != self.last_destination || self.last_destination.is_empty() {
            self.refresh_destination();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // Barra inferior fija durante un trabajo en curso: el botón de
        // cancelación queda siempre accesible, también en ventanas pequeñas o
        // con escalado al 150 %, sin tapar el contenido desplazable.
        if self.job.is_some() {
            let s = self.strings;
            let p = self.palette;
            let cancelling = self
                .job
                .as_ref()
                .map(|j| j.cancel.load(Ordering::Relaxed))
                .unwrap_or(false);
            let phase_text = match self.phase.unwrap_or(Phase::Preparing) {
                Phase::Preparing => s.phase_preparing,
                Phase::Reading => s.phase_reading,
                Phase::WritingDerived => s.phase_derived,
                Phase::Verifying => s.phase_verifying,
                Phase::WritingReport => s.phase_report,
                Phase::Finished => s.phase_finished,
            };
            let mut cancel_clicked = false;
            egui::Panel::bottom("barra_cancelacion")
                .frame(
                    egui::Frame::new()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0, p.card_stroke))
                        .inner_margin(Margin::symmetric(18, 10)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(phase_text).size(13.5).strong().color(p.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    !cancelling,
                                    egui::Button::new(
                                        RichText::new(if cancelling {
                                            s.cancel_requested
                                        } else {
                                            s.cancel
                                        })
                                        .size(14.0)
                                        .strong()
                                        .color(p.err),
                                    )
                                    .fill(p.card)
                                    .stroke(Stroke::new(1.0, p.err))
                                    .corner_radius(CornerRadius::same(9))
                                    .min_size(Vec2::new(124.0, 34.0)),
                                )
                                .clicked()
                            {
                                cancel_clicked = true;
                            }
                        });
                    });
                });
            if cancel_clicked {
                if let Some(job) = &self.job {
                    job.cancel.store(true, Ordering::Relaxed);
                }
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(self.palette.bg))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(10.0);
                        let max_width = 1040.0;
                        let min_side = 18.0;
                        let avail = ui.available_width();
                        let content_w = (avail - 2.0 * min_side).max(320.0).min(max_width);
                        let side = ((avail - content_w) / 2.0).max(0.0);
                        ui.horizontal(|ui| {
                            if side > 0.0 {
                                ui.add_space(side);
                            }
                            ui.vertical(|ui| {
                                ui.set_width(content_w);
                                self.draw_all(ui);
                            });
                            if side > 0.0 {
                                ui.add_space(side);
                            }
                        });
                        // Margen inferior para que el final del contenido no
                        // quede pegado a la barra de cancelación ni al borde.
                        ui.add_space(38.0);
                    });
            });
    }
}

impl DiscariumApp {
    fn draw_all(&mut self, ui: &mut Ui) {
        let p = self.palette;
        let ctx = ui.ctx().clone();
        self.draw_header(ui, &ctx);
        ui.add_space(8.0);
        self.draw_drive_card(ui, &p);
        ui.add_space(6.0);
        self.draw_media_card(ui, &p);
        ui.add_space(6.0);
        self.draw_destination_card(ui, &p);
        ui.add_space(6.0);
        let action_rect = self.draw_action_card(ui, &p);
        if self.scroll_to == Some(ScrollTarget::Action) {
            ui.scroll_to_rect(action_rect.expand(8.0), Some(Align::Center));
            self.scroll_to = None;
        }
        if self.outcome.is_some() {
            ui.add_space(6.0);
            let result_rect = self.draw_result_card(ui, &p);
            if self.scroll_to == Some(ScrollTarget::Result) {
                ui.scroll_to_rect(result_rect.expand(8.0), Some(Align::Center));
                self.scroll_to = None;
            }
        }
        ui.add_space(6.0);
        self.draw_details_card(ui, &p);
    }

    fn draw_header(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let p = self.palette;
        ui.horizontal(|ui| {
            icon::paint_icon(ui, 46.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add_space(1.0);
                ui.label(RichText::new("Discarium").size(25.0).strong().color(p.text));
                ui.label(
                    RichText::new(format!("{} · v{}", self.strings.subtitle, APP_VERSION))
                        .size(12.5)
                        .color(p.text_weak),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let theme_label = if self.dark {
                    self.strings.theme_switch_light
                } else {
                    self.strings.theme_switch_dark
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(theme_label).size(12.5).strong().color(p.text),
                        )
                        .fill(p.chip_bg)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(62.0, 28.0)),
                    )
                    .on_hover_text(if self.dark {
                        self.strings.theme_tip_light
                    } else {
                        self.strings.theme_tip_dark
                    })
                    .clicked()
                {
                    self.style_toggle(ctx);
                }
                let lang_label = self.lang.other().label();
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(lang_label).size(12.5).strong().color(p.text),
                        )
                        .fill(p.chip_bg)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(40.0, 28.0)),
                    )
                    .on_hover_text(if self.lang == Lang::Es {
                        "Switch to English"
                    } else {
                        "Cambiar a español"
                    })
                    .clicked()
                {
                    self.lang_toggle();
                }
            });
        });
    }

    fn draw_drive_card(&mut self, ui: &mut Ui, p: &Palette) {
        let s = self.strings;
        card(ui, p, |ui| {
            section_title(ui, p, s.section_drive);
            if self.drives.is_empty() {
                ui.label(RichText::new(s.no_drives).strong().size(14.5).color(p.text));
                ui.label(
                    RichText::new(s.no_drives_hint)
                        .size(13.0)
                        .color(p.text_weak),
                );
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Button::new(RichText::new(s.refresh).size(13.5))
                            .corner_radius(CornerRadius::same(9)),
                    )
                    .clicked()
                    && self.job.is_none()
                {
                    self.refresh_drives();
                }
                return;
            }
            ui.horizontal(|ui| {
                let refresh_w = 112.0;
                let combo_w = (ui.available_width() - refresh_w - 10.0).max(160.0);
                let selected_text = self
                    .selected_drive()
                    .map(|d| d.display_name())
                    .unwrap_or_default();
                let mut chosen: Option<usize> = None;
                egui::ComboBox::from_id_salt("selector_unidad")
                    .width(combo_w)
                    .selected_text(RichText::new(selected_text).size(14.0))
                    .show_ui(ui, |ui| {
                        for (i, d) in self.drives.iter().enumerate() {
                            let label = d.display_name();
                            if ui
                                .selectable_label(self.selected == Some(i), label)
                                .clicked()
                            {
                                chosen = Some(i);
                            }
                        }
                    });
                let refresh = ui
                    .add_sized(
                        Vec2::new(refresh_w, 32.0),
                        egui::Button::new(RichText::new(s.refresh).size(13.5))
                            .corner_radius(CornerRadius::same(9)),
                    )
                    .clicked();
                if let Some(i) = chosen {
                    if self.job.is_none() && self.selected != Some(i) {
                        self.selected = Some(i);
                        self.start_probe();
                    }
                }
                if refresh && self.job.is_none() {
                    self.refresh_drives();
                }
            });
            ui.add_space(4.0);
            if let Some(drive) = self.selected_drive().cloned() {
                ui.horizontal_wrapped(|ui| {
                    let (text, fg, bg) = match drive.state {
                        DriveState::Ready => (s.state_ready, p.ok, p.ok_soft),
                        DriveState::NoDisc => (s.state_nodisc, p.text_weak, p.chip_bg),
                        DriveState::TrayOpen => (s.state_tray, p.text_weak, p.chip_bg),
                        DriveState::NotReady => (s.state_notready, p.warn, p.warn_soft),
                        DriveState::UnknownMedia => (s.state_unknown_media, p.warn, p.warn_soft),
                        DriveState::NoPermission => (s.state_noperm, p.err, p.err_soft),
                        DriveState::Unavailable => (s.state_unavailable, p.err, p.err_soft),
                    };
                    badge(ui, text, fg, bg);
                    if drive.simulated {
                        badge(ui, s.simulated, p.accent, p.accent_soft);
                    }
                    let model = if drive.vendor.is_empty() && drive.model.is_empty() {
                        "—".to_string()
                    } else {
                        format!("{} {}", drive.vendor, drive.model)
                            .trim()
                            .to_string()
                    };
                    ui.label(
                        RichText::new(format!("{}: {}", s.drive_model, model))
                            .size(13.0)
                            .color(p.text),
                    );
                    ui.label(RichText::new("·").size(13.0).color(p.text_weak));
                    ui.label(
                        RichText::new(format!("{}: {}", s.drive_device, drive.path))
                            .size(13.0)
                            .color(p.text),
                    );
                });
                if let Some(detail) = &drive.detail {
                    if !drive.simulated && drive.state != DriveState::Ready {
                        ui.label(RichText::new(detail).size(12.0).color(p.text_weak));
                    }
                }
            }
        });
    }

    fn draw_media_card(&mut self, ui: &mut Ui, p: &Palette) {
        let s = self.strings;
        card(ui, p, |ui| {
            section_title(ui, p, s.section_media);
            let Some(drive) = self.selected_drive().cloned() else {
                ui.label(RichText::new(s.no_media_body).size(13.5).color(p.text_weak));
                return;
            };
            if drive.state != DriveState::Ready {
                ui.label(RichText::new(s.no_media_title).strong().color(p.text));
                ui.label(RichText::new(s.no_media_body).size(13.5).color(p.text_weak));
                return;
            }
            if self.probing_path.is_some() && self.media.is_none() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(s.probing).size(13.5).color(p.text_weak));
                });
                return;
            }
            if let Some(err) = &self.probe_error {
                banner(
                    ui,
                    p,
                    &format!("{}: {err}", s.probe_failed),
                    p.err,
                    p.err_soft,
                );
                return;
            }
            let Some(media) = self.media.clone() else {
                ui.label(RichText::new(s.no_media_body).size(13.5).color(p.text_weak));
                return;
            };
            // Etiqueta y tipo como titulares.
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        media
                            .label
                            .clone()
                            .unwrap_or_else(|| s.no_label.to_string()),
                    )
                    .size(21.0)
                    .strong()
                    .color(p.text),
                );
                ui.add_space(4.0);
                badge(ui, &media_type_label(&media, s), p.accent, p.accent_soft);
            });
            ui.add_space(2.0);
            let tracks_text = format!(
                "{} {} · {} {}",
                media.tracks.len(),
                if media.tracks.len() == 1 {
                    s.track_one
                } else {
                    s.track_many
                },
                media.sessions.unwrap_or(0),
                if media.sessions == Some(1) {
                    s.session_one
                } else {
                    s.session_many
                }
            );
            let sector_desc = if media.is_raw_cd() {
                format!(
                    "Mode {} · {} B",
                    media.sector_mode.unwrap_or(1),
                    media.sector_size
                )
            } else {
                format!("{} B", media.sector_size)
            };
            egui::Grid::new("rejilla_medio")
                .num_columns(4)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    kv_pair(
                        ui,
                        p,
                        s.capacity,
                        &format!(
                            "{} · {} {}",
                            format_bytes(media.user_capacity_bytes()),
                            format_thousands(u64::from(media.total_sectors)),
                            s.sectors.to_lowercase()
                        ),
                    );
                    kv_pair(ui, p, s.tracks, &tracks_text);
                    ui.end_row();
                    kv_pair(ui, p, s.sector_format, &sector_desc);
                    kv_pair(
                        ui,
                        p,
                        s.filesystem,
                        media.filesystem.as_deref().unwrap_or("—"),
                    );
                    ui.end_row();
                });
            if !media.supported {
                ui.add_space(6.0);
                let reason = media
                    .unsupported_reason
                    .clone()
                    .unwrap_or_else(|| s.not_supported.to_string());
                banner(
                    ui,
                    p,
                    &format!("{}: {reason}", s.not_supported),
                    p.warn,
                    p.warn_soft,
                );
            } else if !media.notes.is_empty() {
                ui.add_space(6.0);
                for note in &media.notes {
                    ui.label(
                        RichText::new(format!("· {note}"))
                            .size(12.0)
                            .color(p.text_weak),
                    );
                }
            }
        });
    }

    fn draw_destination_card(&mut self, ui: &mut Ui, p: &Palette) {
        let s = self.strings;
        let editing_enabled = self.job.is_none();
        card(ui, p, |ui| {
            section_title(ui, p, s.section_destination);
            ui.horizontal(|ui| {
                let btn_w = 150.0;
                let edit_w = (ui.available_width() - btn_w - 10.0).max(180.0);
                ui.add_enabled(
                    editing_enabled,
                    egui::TextEdit::singleline(&mut self.destination)
                        .hint_text(s.destination_placeholder)
                        .desired_width(edit_w)
                        .margin(Margin::symmetric(10, 8)),
                );
                let choose = ui
                    .add_enabled(
                        editing_enabled,
                        egui::Button::new(RichText::new(s.choose_folder).size(13.5))
                            .corner_radius(CornerRadius::same(9))
                            .min_size(Vec2::new(btn_w, 36.0)),
                    )
                    .clicked();
                if choose {
                    let start_dir = if self.destination.is_empty() {
                        std::env::var_os("HOME").map(PathBuf::from)
                    } else {
                        Some(PathBuf::from(&self.destination))
                    };
                    let mut dialog = rfd::FileDialog::new().set_title(s.choose_folder);
                    if let Some(dir) = start_dir {
                        if dir.is_dir() {
                            dialog = dialog.set_directory(dir);
                        }
                    }
                    if let Some(folder) = dialog.pick_folder() {
                        self.destination = folder.to_string_lossy().to_string();
                    }
                }
            });
            ui.add_space(4.0);
            if self.destination.trim().is_empty() {
                ui.label(RichText::new(s.dest_empty).size(12.5).color(p.text_weak));
            } else if let Some(err) = &self.dest_error {
                ui.label(RichText::new(err).size(12.5).color(p.err));
            } else if self.dest_ok {
                ui.horizontal_wrapped(|ui| {
                    if let Some(preview) = &self.preview_dir {
                        ui.label(
                            RichText::new(format!("{}:", s.output_folder))
                                .size(12.5)
                                .color(p.text_weak),
                        );
                        ui.label(
                            RichText::new(preview.to_string_lossy().to_string())
                                .size(12.5)
                                .strong()
                                .color(p.text),
                        )
                        .on_hover_text(s.no_overwrite_note);
                    }
                    if let (Some(needed), Some(avail)) = (self.needed_bytes, self.available_bytes) {
                        ui.label(
                            RichText::new(format!(
                                "({} {}, {} {})",
                                s.needed_space.to_lowercase(),
                                format_bytes(needed),
                                s.available_space.to_lowercase(),
                                format_bytes(avail)
                            ))
                            .size(12.0)
                            .color(p.text_weak),
                        );
                    }
                });
            }
        });
    }

    fn draw_action_card(&mut self, ui: &mut Ui, p: &Palette) -> egui::Rect {
        let s = self.strings;
        let (_, rect) = card_rect(ui, p, |ui| {
            if let Some(job) = &self.job {
                // Trabajo en curso: estado, progreso y cancelación.
                let phase_text = match self.phase.unwrap_or(Phase::Preparing) {
                    Phase::Preparing => s.phase_preparing,
                    Phase::Reading => s.phase_reading,
                    Phase::WritingDerived => s.phase_derived,
                    Phase::Verifying => s.phase_verifying,
                    Phase::WritingReport => s.phase_report,
                    Phase::Finished => s.phase_finished,
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(phase_text).size(15.0).strong().color(p.text));
                    if job.cancel.load(Ordering::Relaxed) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(s.cancel_requested)
                                    .size(13.5)
                                    .strong()
                                    .color(p.warn),
                            );
                        });
                    }
                });
                ui.add_space(4.0);

                let fraction = match self.phase {
                    Some(Phase::Reading) => {
                        if self.progress.total > 0 {
                            Some(self.progress.sectors_done as f32 / self.progress.total as f32)
                        } else {
                            None
                        }
                    }
                    Some(Phase::Verifying) => self.progress.verify_fraction,
                    Some(Phase::Finished) => Some(1.0),
                    _ => None,
                };
                if let Some(frac) = fraction {
                    ui.add(
                        egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                            .desired_width(ui.available_width())
                            .fill(p.accent)
                            .corner_radius(CornerRadius::same(6))
                            .animate(self.phase == Some(Phase::Reading)),
                    );
                } else {
                    ui.add(
                        egui::ProgressBar::new(0.0)
                            .desired_width(ui.available_width())
                            .fill(p.accent)
                            .corner_radius(CornerRadius::same(6))
                            .animate(true),
                    );
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if self.phase == Some(Phase::Reading) && self.progress.total > 0 {
                        let pct =
                            100.0 * self.progress.sectors_done as f64 / self.progress.total as f64;
                        ui.label(
                            RichText::new(format!(
                                "{} · {:.1} %",
                                sector_progress(
                                    self.progress.sectors_done,
                                    self.progress.total,
                                    self.lang == Lang::Es
                                ),
                                pct
                            ))
                            .size(12.5)
                            .color(p.text_weak),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.progress.elapsed_secs > 1.5 && self.progress.sectors_done > 0 {
                                let remaining_sectors = self
                                    .progress
                                    .total
                                    .saturating_sub(self.progress.sectors_done);
                                let rate = self.progress.sectors_done as f64
                                    / self.progress.elapsed_secs.max(0.001);
                                let eta = remaining_sectors as f64 / rate.max(0.001);
                                ui.label(
                                    RichText::new(format!(
                                        "{} {} · {} {}",
                                        s.speed,
                                        format_bytes(self.progress.speed_bytes_s.max(0.0) as u64)
                                            + "/s",
                                        s.remaining,
                                        format_duration(eta)
                                    ))
                                    .size(12.5)
                                    .color(p.text_weak),
                                );
                            }
                        });
                    } else if self.phase == Some(Phase::Verifying) {
                        ui.label(
                            RichText::new(self.progress.verify_detail.clone())
                                .size(12.5)
                                .color(p.text_weak),
                        );
                    }
                });
            } else {
                // Sin trabajo en curso: botón principal.
                let enabled = self.can_start();
                let label = s.start.to_string();
                let btn = ui.add_enabled(
                    enabled,
                    egui::Button::new(RichText::new(label).size(16.0).strong().color(if enabled {
                        p.on_accent
                    } else {
                        p.text_weak
                    }))
                    .fill(if enabled { p.accent } else { p.chip_bg })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(10))
                    .min_size(Vec2::new(ui.available_width(), 46.0)),
                );
                if btn.clicked() {
                    self.start_job(ui.ctx());
                }
            }
        });
        rect
    }

    fn draw_result_card(&mut self, ui: &mut Ui, p: &Palette) -> egui::Rect {
        let s = self.strings;
        let (_, rect) = card_rect(ui, p, |ui| {
            section_title(ui, p, s.result_title);
            match self.outcome.clone() {
                Some(Outcome::Failed(msg)) => {
                    banner(ui, p, &msg, p.err, p.err_soft);
                }
                Some(Outcome::Finished(job)) => {
                    let (text, fg, bg) = match job.status {
                        JobStatus::Completed => (s.status_completed, p.ok, p.ok_soft),
                        JobStatus::PartialWithErrors => (s.status_partial, p.warn, p.warn_soft),
                        JobStatus::Cancelled => (s.status_cancelled, p.warn, p.warn_soft),
                        JobStatus::Failed => (s.status_failed, p.err, p.err_soft),
                        JobStatus::Unsupported => (s.status_unsupported, p.err, p.err_soft),
                    };
                    ui.horizontal(|ui| {
                        badge(ui, text, fg, bg);
                    });
                    if job.status == JobStatus::PartialWithErrors {
                        ui.add_space(4.0);
                        ui.label(RichText::new(s.partial_note).size(12.5).color(p.text_weak));
                    }
                    ui.add_space(6.0);
                    egui::Grid::new("rejilla_resultado")
                        .num_columns(2)
                        .spacing([18.0, 6.0])
                        .show(ui, |ui| {
                            kv_row(ui, p, s.preserved_in, &job.output_dir.to_string_lossy());
                            kv_row(
                                ui,
                                p,
                                s.recovered,
                                &format_thousands(u64::from(job.coverage.recovered)),
                            );
                            kv_row(
                                ui,
                                p,
                                s.unreadable,
                                &format_thousands(u64::from(job.coverage.unreadable)),
                            );
                            if job.coverage.unreadable > 0 {
                                kv_row(
                                    ui,
                                    p,
                                    s.unreadable_checked,
                                    &format_thousands(u64::from(
                                        job.coverage.unreadable_confirmed(),
                                    )),
                                );
                                kv_row(
                                    ui,
                                    p,
                                    s.unreadable_blocks,
                                    &format_thousands(u64::from(job.coverage.unreadable_in_block)),
                                );
                            }
                            kv_row(
                                ui,
                                p,
                                s.not_verifiable,
                                &format_thousands(u64::from(job.coverage.not_verifiable)),
                            );
                            kv_row(
                                ui,
                                p,
                                s.unexamined,
                                &format_thousands(u64::from(job.coverage.unexamined)),
                            );
                            kv_row(
                                ui,
                                p,
                                s.profile,
                                &format!(
                                    "{} ({})",
                                    profile_label(job.profile.profile, s),
                                    confidence_label(job.profile.confidence, s)
                                ),
                            );
                            kv_row(ui, p, s.duration, &format_duration(job.duration_secs));
                        });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let dir = job.output_dir.clone();
                        if ui
                            .add(
                                egui::Button::new(RichText::new(s.open_folder).size(13.5))
                                    .corner_radius(CornerRadius::same(9)),
                            )
                            .clicked()
                        {
                            DiscariumApp::open_external(&dir);
                        }
                        let report = job.output_dir.join("INFORME_PRESERVACION.md");
                        if report.is_file()
                            && ui
                                .add(
                                    egui::Button::new(RichText::new(s.open_report).size(13.5))
                                        .corner_radius(CornerRadius::same(9)),
                                )
                                .clicked()
                        {
                            DiscariumApp::open_external(&report);
                        }
                    });
                }
                None => {}
            }
        });
        rect
    }

    fn draw_details_card(&mut self, ui: &mut Ui, p: &Palette) {
        let s = self.strings;
        card(ui, p, |ui| {
            let header = egui::CollapsingHeader::new(
                RichText::new(s.details).size(14.5).strong().color(p.text),
            )
            .default_open(self.details_open)
            .show(ui, |ui| {
                // Evidencias del perfil si ya hay resultado.
                if let Some(Outcome::Finished(job)) = &self.outcome {
                    ui.label(
                        RichText::new(s.evidence)
                            .size(12.5)
                            .strong()
                            .color(p.text_weak),
                    );
                    for e in &job.profile.evidence {
                        ui.label(RichText::new(format!("· {e}")).size(12.0).color(p.text));
                    }
                    if !job.profile.anomalies.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(s.anomalies)
                                .size(12.5)
                                .strong()
                                .color(p.text_weak),
                        );
                        for a in &job.profile.anomalies {
                            ui.label(RichText::new(format!("· {a}")).size(12.0).color(p.text));
                        }
                    }
                    ui.add_space(6.0);
                }
                ui.label(RichText::new(s.log).size(12.5).strong().color(p.text_weak));
                ui.add_space(2.0);
                egui::Frame::new()
                    .fill(if p.dark {
                        Color32::from_rgb(0x10, 0x16, 0x1F)
                    } else {
                        Color32::from_rgb(0xF6, 0xF8, 0xFB)
                    })
                    .stroke(Stroke::new(1.0, p.card_stroke))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ScrollArea::vertical()
                            .max_height(180.0)
                            .auto_shrink([false, false])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if self.log.is_empty() {
                                    ui.label(
                                        RichText::new(s.log_empty)
                                            .monospace()
                                            .size(12.0)
                                            .color(p.text_weak),
                                    );
                                } else {
                                    for line in &self.log {
                                        ui.label(
                                            RichText::new(line)
                                                .monospace()
                                                .size(12.0)
                                                .color(p.text),
                                        );
                                    }
                                }
                            });
                    });
            });
            self.details_open = !header.fully_closed();
        });
    }
}

fn media_type_label(media: &MediaInfo, s: &Strings) -> String {
    let _ = s;
    match media.kind {
        MediaKind::CdRom => "CD-ROM".to_string(),
        MediaKind::DvdRom => "DVD-ROM".to_string(),
        MediaKind::CdAudio => "CD-DA".to_string(),
        MediaKind::MixedMode => "Modo mixto".to_string(),
        MediaKind::DataMultisesion => "Multisesión".to_string(),
        MediaKind::Unknown => "Desconocido".to_string(),
    }
}

fn profile_label(profile: ProfileKind, s: &Strings) -> String {
    match profile {
        ProfileKind::Convencional => s.profile_convencional.to_string(),
        ProfileKind::AnilloFx => s.profile_fx.to_string(),
        ProfileKind::SafeDisc => s.profile_safedisc.to_string(),
        ProfileKind::Generico => s.profile_generic.to_string(),
    }
}

fn confidence_label(c: discarium::core::model::Confidence, s: &Strings) -> String {
    use discarium::core::model::Confidence::*;
    match c {
        Identificada => s.conf_identified.to_string(),
        Probable => s.conf_probable.to_string(),
        Desconocida => s.conf_unknown.to_string(),
    }
}

fn format_duration(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duraciones_legibles() {
        assert_eq!(format_duration(0.0), "00:00");
        assert_eq!(format_duration(65.0), "01:05");
        assert_eq!(format_duration(3725.0), "01:02:05");
    }

    #[test]
    fn config_ida_y_vuelta() {
        let cfg = Config {
            dark: Some(true),
            lang: Some("en".into()),
            destination: Some("/tmp".into()),
        };
        let text = serde_json::to_string(&cfg).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back.dark, Some(true));
        assert_eq!(back.lang.as_deref(), Some("en"));
    }
}
