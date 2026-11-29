// ByteLock - made by RMS Studios.
// Copyright (C) 2026 RMS Studios <https://github.com/RMS-Studios/ByteLock>
// SPDX-License-Identifier: GPL-3.0-or-later
// This header must be kept in all copies and modified versions (see NOTICE, GPL-3.0 section 7(b)).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use bytelock_core::update::{self, Release};
use bytelock_core::{
    self as core, build_info, header, Info, KeyStrength, Level, LockOptions, Progress,
    UnlockOptions,
};
use eframe::egui::{self, Color32, RichText, TextEdit, Ui};
use zeroize::Zeroize;

const ERROR: Color32 = Color32::from_rgb(240, 110, 110);
const WARN: Color32 = Color32::from_rgb(235, 190, 90);
const GOOD: Color32 = Color32::from_rgb(126, 196, 150);
const ACCENT: Color32 = Color32::from_rgb(126, 176, 220);

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Lock,
    Unlock,
}

struct Job {
    title: &'static str,
    progress: Arc<Progress>,
    rx: Receiver<Result<String, String>>,
}

struct Outcome {
    ok: bool,
    text: String,
}

/// Why a locked file's header can't be read, and whether updating ByteLock
/// would fix it.
struct InfoError {
    text: String,
    needs_update: bool,
}

/// Checks for a newer build right away and then every 5 seconds. It stops
/// once it finds one (the prompt is showing), so after the user answers it
/// doesn't ask again until ByteLock is restarted.
fn watch_updates(ctx: egui::Context, fake: bool) -> Option<Receiver<Release>> {
    if !fake && (update::disabled() || !build_info::known()) {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("update-check".into())
        .spawn(move || loop {
            let found = if fake {
                Some(fake_release())
            } else {
                update::check(Duration::from_secs(4))
            };
            if let Some(r) = found {
                let _ = tx.send(r);
                ctx.request_repaint();
                return;
            }
            std::thread::sleep(Duration::from_secs(5));
        })
        .ok()?;
    Some(rx)
}

/// For screenshots of the prompt before any real release exists.
fn fake_release() -> Release {
    Release {
        commit: "f00dfacecafe0000000000000000000000000000".into(),
        short: "f00dfac".into(),
        commit_time: build_info::commit_time() + 1,
        date: "2026-12-01".into(),
        title: "ByteLock f00dfac (2026-12-01)".into(),
        url: format!("https://github.com/{}/releases/latest", update::REPO),
    }
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../../../assets/icon/bytelock-64.png"))
        .ok()?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("bytelock-logo", color, egui::TextureOptions::LINEAR))
}

pub struct App {
    tab: Tab,

    items: Vec<PathBuf>,
    key: String,
    key2: String,
    show_key: bool,
    hint: String,
    level: Level,
    out_dir: Option<PathBuf>,
    delete_originals: bool,
    confirm_delete: bool,
    strength_for: String,
    strength: Option<KeyStrength>,

    locked: Option<PathBuf>,
    info: Option<Result<Info, InfoError>>,
    ukey: String,
    show_ukey: bool,
    uout: Option<PathBuf>,
    uoverwrite: bool,

    job: Option<Job>,
    outcome: Option<Outcome>,

    shot: Option<PathBuf>,
    shot_frames: u32,

    logo: Option<egui::TextureHandle>,
    update_rx: Option<Receiver<Release>>,
    update: Option<Release>,
    show_about: bool,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: Vec<PathBuf>,
        shot: Option<PathBuf>,
        key: Option<String>,
        fake_update: bool,
        show_about: bool,
    ) -> Self {
        cc.egui_ctx.global_style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 7.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
        });
        let mut app = App {
            tab: Tab::Lock,
            items: Vec::new(),
            key: String::new(),
            key2: String::new(),
            show_key: false,
            hint: String::new(),
            level: Level::Standard,
            out_dir: None,
            delete_originals: false,
            confirm_delete: false,
            strength_for: String::new(),
            strength: None,
            locked: None,
            info: None,
            ukey: String::new(),
            show_ukey: false,
            uout: None,
            uoverwrite: false,
            job: None,
            outcome: None,
            shot,
            shot_frames: 0,
            logo: load_logo(&cc.egui_ctx),
            update_rx: watch_updates(cc.egui_ctx.clone(), fake_update),
            update: None,
            show_about,
        };
        app.add_paths(paths);
        if let Some(k) = key {
            app.key2 = k.clone();
            app.ukey = k.clone();
            app.key = k;
        }
        app
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.len() == 1 && is_blk(&paths[0]) {
            self.open_locked(paths[0].clone());
            return;
        }
        for p in paths {
            if !self.items.contains(&p) {
                self.items.push(p);
            }
        }
        if !self.items.is_empty() {
            self.tab = Tab::Lock;
        }
    }

    fn open_locked(&mut self, p: PathBuf) {
        self.info = Some(core::info(&p).map_err(|e| InfoError {
            needs_update: matches!(
                e,
                core::Error::UnsupportedMethod { .. }
                    | core::Error::NeedsNewer { .. }
                    | core::Error::UnsupportedVersion(_)
            ),
            text: title_case(&e.to_string()),
        }));
        self.locked = Some(p);
        self.tab = Tab::Unlock;
    }

    fn clear_keys(&mut self) {
        self.key.zeroize();
        self.key2.zeroize();
        self.ukey.zeroize();
        self.strength_for.zeroize();
        self.strength = None;
    }

    fn poll(&mut self, ui: &Ui) {
        let Some(job) = &self.job else { return };
        match job.rx.try_recv() {
            Ok(res) => {
                let ok = res.is_ok();
                self.outcome = Some(Outcome {
                    ok,
                    text: res.unwrap_or_else(|e| e),
                });
                self.job = None;
                if ok {
                    self.clear_keys();
                    self.items.clear();
                    self.delete_originals = false;
                    if let Some(p) = &self.locked {
                        if !p.exists() {
                            self.locked = None;
                            self.info = None;
                        }
                    }
                } else {
                    // Keep the lock form, but a wrong unlock key goes.
                    self.ukey.zeroize();
                }
            }
            Err(mpsc::TryRecvError::Empty) => {
                ui.ctx().request_repaint_after(Duration::from_millis(80))
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.outcome = Some(Outcome {
                    ok: false,
                    text: "the worker stopped unexpectedly".into(),
                });
                self.job = None;
            }
        }
    }

    fn spawn(
        &mut self,
        title: &'static str,
        work: impl FnOnce(&Progress) -> Result<String, String> + Send + 'static,
    ) {
        let progress = Arc::new(Progress::new());
        let p = progress.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work(&p));
        });
        self.outcome = None;
        self.job = Some(Job {
            title,
            progress,
            rx,
        });
    }

    fn handle_drops(&mut self, ui: &Ui) {
        let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if !dropped.is_empty() && self.job.is_none() {
            self.add_paths(dropped);
        }
    }

    // ------------------------------------------------------------ lock tab

    fn lock_tab(&mut self, ui: &mut Ui) {
        section(ui, "1. What to lock");
        ui.horizontal(|ui| {
            if ui.button("Add files...").clicked() {
                if let Some(fs) = rfd::FileDialog::new().pick_files() {
                    self.add_paths(fs);
                }
            }
            if ui.button("Add folder...").clicked() {
                if let Some(ds) = rfd::FileDialog::new().pick_folders() {
                    self.add_paths(ds);
                }
            }
            if !self.items.is_empty() && ui.button("Clear").clicked() {
                self.items.clear();
            }
        });
        if self.items.is_empty() {
            ui.label(RichText::new("Or drop files and folders onto this window.").weak());
        } else {
            let mut remove = None;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .max_height(120.0)
                    .show(ui, |ui| {
                        for (i, p) in self.items.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("x")
                                    .on_hover_text("Remove from the list")
                                    .clicked()
                                {
                                    remove = Some(i);
                                }
                                let icon = if p.is_dir() { "[folder]" } else { "[file]" };
                                ui.label(RichText::new(icon).weak().small());
                                ui.add(egui::Label::new(p.display().to_string()).truncate());
                            });
                        }
                    });
            });
            if let Some(i) = remove {
                self.items.remove(i);
            }
        }

        section(ui, "2. Key");
        ui.label(
            RichText::new(
                "ByteLock never saves your key. Forget it and the files are gone for good.",
            )
            .color(WARN),
        );
        egui::Grid::new("keys")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label("Key");
                ui.add(
                    TextEdit::singleline(&mut self.key)
                        .password(!self.show_key)
                        .desired_width(f32::INFINITY),
                );
                ui.end_row();
                ui.label("Again");
                ui.add(
                    TextEdit::singleline(&mut self.key2)
                        .password(!self.show_key)
                        .desired_width(f32::INFINITY),
                );
                ui.end_row();
            });
        ui.checkbox(&mut self.show_key, "Show key");
        if self.strength_for != self.key {
            self.strength_for.zeroize();
            self.strength_for = self.key.clone();
            self.strength = (!self.key.is_empty()).then(|| core::key_strength(&self.key));
        }
        if let Some(s) = &self.strength {
            ui.horizontal(|ui| {
                let color = [ERROR, ERROR, WARN, GOOD, GOOD][s.score.min(4) as usize];
                ui.add(
                    egui::ProgressBar::new((s.score as f32 + 1.0) / 5.0)
                        .desired_width(140.0)
                        .fill(color),
                );
                ui.label(RichText::new(format!("Key strength: {}", s.label)).color(color));
            });
            if let Some(w) = &s.warning {
                ui.label(RichText::new(w).small().weak());
            }
        }
        if !self.key2.is_empty() && self.key != self.key2 {
            ui.label(RichText::new("The two keys don't match.").color(ERROR));
        }

        section(ui, "3. Hint (optional)");
        ui.add(
            TextEdit::singleline(&mut self.hint)
                .hint_text("e.g. \"first pet + street, no spaces\"")
                .desired_width(f32::INFINITY),
        );
        ui.label(
            RichText::new("The hint isn't protected by your key. It's hidden from text editors, but any copy of ByteLock shows it to whoever has the file, so make it mean something only to you.")
                .small()
                .weak(),
        );
        let hint_problem = if self.key.is_empty() {
            None
        } else {
            core::check_key_and_hint(&self.key, &self.hint).err()
        };
        if let Some(e) = &hint_problem {
            ui.label(RichText::new(e.to_string()).color(ERROR));
        }

        section(ui, "4. Strength");
        ui.horizontal(|ui| {
            for l in Level::ALL {
                ui.selectable_value(
                    &mut self.level,
                    l,
                    RichText::new(title_case(l.name())).strong(),
                );
            }
        });
        ui.label(RichText::new(self.level.summary()).color(ACCENT));
        ui.add(egui::Label::new(RichText::new(self.level.describe()).small()).wrap());
        ui.label(
            RichText::new(
                "Every level uses the same strong encryption (XChaCha20-Poly1305, 256-bit key). \
                 Higher levels make each wrong guess slower; a long, unusual key protects you far more than the level.",
            )
            .small()
            .weak(),
        );

        section(ui, "5. Save to");
        ui.horizontal(|ui| {
            let where_ = match &self.out_dir {
                Some(d) => d.display().to_string(),
                None => "Same folder as the first item".to_string(),
            };
            if ui.button("Choose...").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.out_dir = Some(d);
                }
            }
            if self.out_dir.is_some() && ui.small_button("Reset").clicked() {
                self.out_dir = None;
            }
            ui.add(egui::Label::new(where_).truncate());
        });
        let del_color = if self.delete_originals {
            ERROR
        } else {
            ui.visuals().text_color()
        };
        ui.checkbox(&mut self.delete_originals, RichText::new("Delete the originals after locking").color(del_color))
            .on_hover_text("Only after the locked file has been written and checked. This is a normal delete, not a secure wipe.");

        ui.add_space(10.0);
        let ready = !self.items.is_empty()
            && !self.key.is_empty()
            && self.key == self.key2
            && hint_problem.is_none();
        let busy = self.job.is_some();
        if ui
            .add_enabled(
                ready && !busy,
                egui::Button::new(RichText::new("Lock").strong().size(16.0))
                    .min_size(egui::vec2(120.0, 32.0)),
            )
            .clicked()
        {
            if self.delete_originals {
                self.confirm_delete = true;
            } else {
                self.start_lock();
            }
        }
    }

    fn start_lock(&mut self) {
        let items = self.items.clone();
        let key = zeroize::Zeroizing::new(self.key.clone());
        let opts = LockOptions {
            level: self.level,
            hint: self.hint.trim().to_string(),
            output: self.out_dir.clone(),
            overwrite: false,
            delete_originals: self.delete_originals,
        };
        self.spawn("Locking", move |p| {
            let r = core::lock(&items, &key, &opts, Some(p)).map_err(|e| e.to_string())?;
            let mut s = format!(
                "Locked {} file(s) and {} folder(s), {}, into\n{}",
                r.files,
                r.folders,
                human(r.bytes),
                r.output.display()
            );
            if r.originals_deleted && r.not_deleted.is_empty() {
                s.push_str("\n\nThe originals were deleted.");
            }
            for (p, e) in &r.not_deleted {
                s.push_str(&format!("\nCould not delete {}: {e}", p.display()));
            }
            if !r.skipped.is_empty() {
                s.push_str(&format!(
                    "\n\nSkipped {} link(s) or special file(s), e.g. {}",
                    r.skipped.len(),
                    r.skipped[0].display()
                ));
            }
            if let Some((path, why)) = r.not_portable.first() {
                s.push_str(&format!(
                    "\n\n{} item(s) won't unlock on Windows, e.g. {path}: {why}. They unlock fine on Linux and macOS.",
                    r.not_portable.len()
                ));
            }
            Ok(s)
        });
    }

    fn confirm_delete_prompt(&mut self, ui: &mut Ui) {
        if !self.confirm_delete {
            return;
        }
        let mut answer = None;
        let resp = egui::Modal::new(egui::Id::unique("confirm-delete")).show(ui.ctx(), |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new("Delete the originals?").strong().size(18.0).color(ERROR));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(format!(
                    "After {} item(s) are locked and the locked file is checked, the originals are deleted. \
                     Without the key, nobody (including ByteLock) can get them back.",
                    self.items.len()
                ))
                .wrap(),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Lock and delete").color(ERROR)).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if resp.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            self.confirm_delete = false;
            if yes {
                self.start_lock();
            }
        }
    }

    // ---------------------------------------------------------- unlock tab

    fn unlock_tab(&mut self, ui: &mut Ui) {
        section(ui, "1. Locked file");
        ui.horizontal(|ui| {
            if ui.button("Open .blk file...").clicked() {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("ByteLock", &["blk"])
                    .add_filter("All files", &["*"])
                    .pick_file()
                {
                    self.open_locked(p);
                }
            }
            match &self.locked {
                Some(p) => ui.add(egui::Label::new(p.display().to_string()).truncate()),
                None => ui.label(RichText::new("or drop one onto this window").weak()),
            };
        });
        match &self.info {
            None => return,
            Some(Err(e)) => {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(&e.text).color(ERROR)).wrap());
                    if e.needs_update {
                        ui.add_space(4.0);
                        let url = format!("https://github.com/{}/releases/latest", update::REPO);
                        if ui
                            .button("Get the latest ByteLock")
                            .on_hover_text(&url)
                            .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&url));
                        }
                    }
                });
                return;
            }
            Some(Ok(info)) => {
                let h = &info.header;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if h.hint.is_empty() {
                        ui.label(RichText::new("No hint was saved with this file.").weak());
                    } else {
                        ui.label(RichText::new("Hint").small().weak());
                        ui.label(RichText::new(&h.hint).size(16.0).color(ACCENT));
                    }
                    ui.label(
                        RichText::new(format!(
                            "{} · level {} · Argon2id {} MiB, {} passes",
                            human(info.file_size),
                            h.level,
                            h.kdf.mem_mib(),
                            h.kdf.iterations
                        ))
                        .small()
                        .weak(),
                    );
                    let method = header::method(h.method)
                        .map(|m| m.label())
                        .unwrap_or_else(|| format!("v{}", h.method));
                    let made = match &h.made_by {
                        Some(b) => format!("made by build {}", b.describe()),
                        None => "made by an early ByteLock (hint stored as plain text)".to_string(),
                    };
                    let older = if h.older_method() {
                        ", older but still supported"
                    } else {
                        ""
                    };
                    ui.label(
                        RichText::new(format!("encryption {method}{older} · {made}"))
                            .small()
                            .weak(),
                    );
                });
            }
        }

        section(ui, "2. Key");
        let resp = ui.add(
            TextEdit::singleline(&mut self.ukey)
                .password(!self.show_ukey)
                .desired_width(f32::INFINITY),
        );
        ui.checkbox(&mut self.show_ukey, "Show key");

        section(ui, "3. Unlock into");
        ui.horizontal(|ui| {
            if ui.button("Choose...").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.uout = Some(d);
                }
            }
            if self.uout.is_some() && ui.small_button("Reset").clicked() {
                self.uout = None;
            }
            match &self.uout {
                Some(d) => ui.add(egui::Label::new(d.display().to_string()).truncate()),
                None => ui.label("Same folder as the locked file"),
            };
        });
        ui.checkbox(
            &mut self.uoverwrite,
            "Replace files and folders that already exist with the same names",
        );

        ui.add_space(10.0);
        let ready = !self.ukey.is_empty() && self.job.is_none();
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let clicked = ui
            .add_enabled(
                ready,
                egui::Button::new(RichText::new("Unlock").strong().size(16.0))
                    .min_size(egui::vec2(120.0, 32.0)),
            )
            .clicked();
        if ready && (clicked || enter) {
            let path = self.locked.clone().unwrap();
            let key = zeroize::Zeroizing::new(self.ukey.clone());
            let opts = UnlockOptions {
                output_dir: self.uout.clone(),
                overwrite: self.uoverwrite,
            };
            self.spawn("Unlocking", move |p| {
                let r = core::unlock(&path, &key, &opts, Some(p)).map_err(|e| e.to_string())?;
                let mut s = format!(
                    "Unlocked {} file(s) and {} folder(s), {}:",
                    r.files,
                    r.folders,
                    human(r.bytes)
                );
                for c in r.created.iter().take(8) {
                    s.push_str(&format!("\n{}", c.display()));
                }
                if r.created.len() > 8 {
                    s.push_str(&format!("\n...and {} more", r.created.len() - 8));
                }
                Ok(s)
            });
        }
    }

    // ------------------------------------------------------------- status

    fn status(&mut self, ui: &mut Ui) {
        if let Some(job) = &self.job {
            let p = &job.progress;
            let (done, total) = p.bytes();
            let text = if total > 0 {
                format!(
                    "{}: {}  {} / {}",
                    job.title,
                    p.stage().label(),
                    human(done),
                    human(total)
                )
            } else {
                format!("{}: {}...", job.title, p.stage().label())
            };
            ui.horizontal(|ui| {
                let bar = if total > 0 {
                    egui::ProgressBar::new(p.fraction())
                } else {
                    egui::ProgressBar::new(0.0).animate(true)
                };
                ui.add(bar.text(text).desired_width(ui.available_width() - 80.0));
                if ui.button("Cancel").clicked() {
                    p.cancel();
                }
            });
        } else if let Some(o) = &self.outcome {
            let (color, head) = if o.ok {
                (GOOD, "Done")
            } else {
                (ERROR, "Didn't work")
            };
            ui.label(RichText::new(head).strong().color(color));
            ui.add(egui::Label::new(&o.text).wrap());
        } else {
            ui.label(RichText::new("Nothing running.").weak());
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll(ui);
        self.handle_drops(ui);

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Some(logo) = &self.logo {
                    ui.add(egui::Image::new((logo.id(), egui::vec2(22.0, 22.0))));
                }
                ui.label(RichText::new("ByteLock").strong().size(18.0));
                ui.add_space(16.0);
                ui.selectable_value(&mut self.tab, Tab::Lock, RichText::new("Lock").size(15.0));
                ui.selectable_value(
                    &mut self.tab,
                    Tab::Unlock,
                    RichText::new("Unlock").size(15.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("About").clicked() {
                        self.show_about = true;
                    }
                    ui.label(
                        RichText::new(format!("build {}", build_info::short()))
                            .small()
                            .weak(),
                    )
                    .on_hover_text(format!(
                        "ByteLock {}\nOpens encryption up to v{}",
                        build_info::VERSION,
                        header::max_method()
                    ));
                });
            });
            ui.add_space(4.0);
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.add_space(4.0);
            self.status(ui);
            ui.add_space(4.0);
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_enabled_ui(self.job.is_none(), |ui| match self.tab {
                        Tab::Lock => self.lock_tab(ui),
                        Tab::Unlock => self.unlock_tab(ui),
                    });
                });
        });
        self.confirm_delete_prompt(ui);
        self.update_prompt(ui);
        self.about(ui);
        self.screenshot(ui);
    }
}

impl App {
    /// The GPL's Appropriate Legal Notices: who made it, the copyright, no
    /// warranty, and where the license and source are.
    fn about(&mut self, ui: &mut Ui) {
        if !self.show_about {
            return;
        }
        let mut close = false;
        let resp = egui::Modal::new(egui::Id::unique("about")).show(ui.ctx(), |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                if let Some(logo) = &self.logo {
                    ui.add(egui::Image::new((logo.id(), egui::vec2(48.0, 48.0))));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new("ByteLock").strong().size(20.0));
                    ui.label(RichText::new("made by RMS Studios").color(ACCENT));
                    ui.label(
                        RichText::new(format!("Version {} · encryption up to v{}", build_info::version(), header::max_method()))
                            .small()
                            .weak(),
                    );
                });
            });
            ui.add_space(8.0);
            ui.label(RichText::new(build_info::COPYRIGHT).strong());
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    "This program comes with ABSOLUTELY NO WARRANTY. It is free software: you can redistribute it \
                     and/or modify it under the terms of the GNU General Public License, version 3 or (at your \
                     option) any later version. Modified versions must stay under the same license, keep the \
                     RMS Studios copyright notices, and be marked as changed (see NOTICE).",
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Source code").on_hover_text(build_info::REPO_URL).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(build_info::REPO_URL));
                }
                if ui.button("License (GPL-3.0)").clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.gnu.org/licenses/gpl-3.0.html"));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(RichText::new("  Close  ").strong()).clicked() {
                        close = true;
                    }
                });
            });
        });
        if close || resp.should_close() {
            self.show_about = false;
        }
    }

    fn update_prompt(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.update_rx {
            if let Ok(r) = rx.try_recv() {
                self.update = Some(r);
                self.update_rx = None;
            }
        }
        if self.confirm_delete {
            return; // one prompt at a time; this one waits
        }
        let Some(r) = self.update.clone() else { return };
        let mut close = false;
        let resp = egui::Modal::new(egui::Id::unique("update-available")).show(ui.ctx(), |ui| {
            ui.set_width(420.0);
            ui.horizontal(|ui| {
                if let Some(logo) = &self.logo {
                    ui.add(egui::Image::new((logo.id(), egui::vec2(36.0, 36.0))));
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new("Update available").strong().size(18.0));
                    ui.label(RichText::new("It's recommended to update.").color(ACCENT));
                });
            });
            ui.add_space(8.0);
            egui::Grid::new("update-versions")
                .num_columns(2)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    ui.label("New build");
                    ui.label(
                        RichText::new(format!("{} ({})", r.short, r.date))
                            .monospace()
                            .strong(),
                    );
                    ui.end_row();
                    ui.label("You have");
                    ui.label(RichText::new(build_info::short()).monospace());
                    ui.end_row();
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .button(RichText::new("  Update  ").strong())
                    .on_hover_text(&r.url)
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&r.url));
                    close = true;
                }
                if ui
                    .button("Ignore")
                    .on_hover_text("Don't ask again until ByteLock is restarted")
                    .clicked()
                {
                    close = true;
                }
            });
        });
        if close || resp.should_close() {
            self.update = None;
        }
    }

    fn screenshot(&mut self, ui: &mut Ui) {
        let Some(out) = &self.shot else { return };
        self.shot_frames += 1;
        ui.ctx().request_repaint();
        if self.shot_frames == 4 {
            let out = out.clone();
            ui.ctx().request_screenshot(move |img| {
                let [w, h] = img.size;
                let px: Vec<u8> = img
                    .pixels
                    .iter()
                    .flat_map(|c| c.to_srgba_unmultiplied())
                    .collect();
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, px) {
                    let _ = buf.save(&out);
                }
                std::process::exit(0);
            });
        }
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).strong().size(15.0));
}

fn is_blk(p: &Path) -> bool {
    p.is_file()
        && p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(core::EXTENSION))
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn human(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < units.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", units[u])
    }
}
