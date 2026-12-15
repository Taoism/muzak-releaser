//! Graphical front end (egui). Windows and Linux.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use muzak_releaser::config::{Config, Theme};
use muzak_releaser::release::{self, Mode, ReleaseInfo};
use muzak_releaser::scan::{self, Scan};
use muzak_releaser::text::Case;
use std::path::PathBuf;
use std::sync::mpsc;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Tracks,
    Nfo,
    Settings,
    Log,
}

enum Job {
    Scanned(Box<anyhow::Result<Scan>>),
    Generated(anyhow::Result<(PathBuf, Vec<String>, u64)>),
}

struct App {
    cfg: Config,
    cfg_path: PathBuf,
    dir: String,
    scan: Option<Scan>,
    info: ReleaseInfo,
    tab: Tab,
    log: Vec<String>,
    status: String,
    busy: bool,
    rx: Option<mpsc::Receiver<Job>>,
    confirm: Option<Mode>,
    nfo_cache: Option<(u64, String)>,
    new_addition: String,
    applied_theme: Option<Theme>,
}

/// The NFO preview uses a CP437 VGA font (PxPlus IBM VGA 8x16, CC BY-SA 4.0, VileR / int10h.org).
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "vga".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!("../../assets/PxPlus_IBM_VGA_8x16.ttf"))),
    );
    fonts.families.insert(egui::FontFamily::Name("nfo".into()), vec!["vga".into()]);
    ctx.set_fonts(fonts);
}

fn hash_state(info: &ReleaseInfo, cfg: &Config) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    toml::to_string(info).unwrap_or_default().hash(&mut h);
    toml::to_string(cfg).unwrap_or_default().hash(&mut h);
    h.finish()
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, start_dir: Option<String>, tab: Tab) -> Self {
        let cfg_path = Config::default_path();
        let cfg = Config::load(&cfg_path).unwrap_or_default();
        let dir = start_dir.unwrap_or_else(|| cfg.last_dir.clone());
        let mut app = Self {
            cfg,
            cfg_path,
            dir,
            scan: None,
            info: ReleaseInfo::default(),
            tab,
            log: vec![format!("Muzak Releaser v{}", release::VERSION)],
            status: String::new(),
            busy: false,
            rx: None,
            confirm: None,
            nfo_cache: None,
            new_addition: String::new(),
            applied_theme: None,
        };
        install_fonts(&cc.egui_ctx);
        app.apply_theme(&cc.egui_ctx);
        if !app.dir.is_empty() && std::path::Path::new(&app.dir).is_dir() {
            app.start_scan(&cc.egui_ctx);
        }
        app
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        if self.applied_theme == Some(self.cfg.theme) {
            return;
        }
        self.applied_theme = Some(self.cfg.theme);
        let (pref, sys) = match self.cfg.theme {
            Theme::System => (egui::ThemePreference::System, egui::SystemTheme::SystemDefault),
            Theme::Light => (egui::ThemePreference::Light, egui::SystemTheme::Light),
            Theme::Dark => (egui::ThemePreference::Dark, egui::SystemTheme::Dark),
        };
        ctx.set_theme(pref);
        // native title bar follows too
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(sys));
    }

    fn save_cfg(&mut self) {
        if let Err(e) = self.cfg.save(&self.cfg_path) {
            self.log.push(format!("cannot save settings: {e}"));
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        let dir = PathBuf::from(self.dir.trim());
        let sep = self.cfg.track_separator.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Job::Scanned(Box::new(scan::scan(&dir, &sep))));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.busy = true;
        self.status = "reading folder ...".into();
    }

    fn start_generate(&mut self, ctx: &egui::Context, mode: Mode) {
        let Some(sc) = self.scan.clone() else { return };
        let info = self.info.clone();
        let mut cfg = self.cfg.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = release::generate(&sc, &info, &mut cfg, mode).map(|o| (o.release_dir, o.log, cfg.release_counter));
            let _ = tx.send(Job::Generated(r));
            ctx.request_repaint();
        });
        self.rx = Some(rx);
        self.busy = true;
        self.status = "generating release ...".into();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        let Ok(job) = rx.try_recv() else { return };
        self.rx = None;
        self.busy = false;
        let job = match job {
            Job::Scanned(r) => Ok(*r),
            other => Err(other),
        };
        match job {
            Ok(Ok(sc)) => {
                self.info = ReleaseInfo::from_scan(&sc, &self.cfg);
                self.status = format!("{} tracks on {} CD(s)", sc.tracks.len(), sc.cd_count());
                for w in &sc.warnings {
                    self.log.push(format!("warning: {w}"));
                }
                self.log.push(format!("scanned {}", sc.root.display()));
                self.cfg.last_dir = sc.root.display().to_string();
                self.save_cfg();
                self.scan = Some(sc);
                self.nfo_cache = None;
            }
            Ok(Err(e)) => {
                self.status = format!("scan failed: {e}");
                self.log.push(self.status.clone());
            }
            Err(Job::Generated(Ok((dir, log, counter)))) => {
                self.log.extend(log);
                self.cfg.release_counter = counter;
                self.status = format!("done: {}", dir.display());
                self.log.push(self.status.clone());
                self.dir = dir.display().to_string();
                self.save_cfg();
                self.tab = Tab::Log;
                // read the result back
                self.start_scan(ctx);
            }
            Err(Job::Generated(Err(e))) => {
                self.status = format!("failed: {e}");
                self.log.push(self.status.clone());
                self.tab = Tab::Log;
            }
            Err(Job::Scanned(_)) => {} // handled above
        }
    }

    fn form(&mut self, ui: &mut egui::Ui) {
        let r = &mut self.info;
        egui::Grid::new("form").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            let text = |ui: &mut egui::Ui, label: &str, v: &mut String| {
                ui.label(label);
                ui.add(egui::TextEdit::singleline(v).desired_width(f32::INFINITY));
                ui.end_row();
            };
            text(ui, "Artist", &mut r.artist);
            text(ui, "Album", &mut r.album);
            text(ui, "Year", &mut r.year);
            text(ui, "Genre", &mut r.genre);
            text(ui, "Style", &mut r.style);
            text(ui, "Label", &mut r.label);
            ui.label("Cat. No.");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut r.catno).desired_width(110.0));
                ui.checkbox(&mut r.catno_in_name, "in name");
                ui.checkbox(&mut r.catno_in_album_tag, "in album tag");
            });
            ui.end_row();
            let combo = |ui: &mut egui::Ui, label: &str, v: &mut String, items: &[&str]| {
                ui.label(label);
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(label).selected_text(v.clone()).width(130.0).show_ui(ui, |ui| {
                        for it in items {
                            ui.selectable_value(v, it.to_string(), if it.is_empty() { "(none)" } else { it });
                        }
                    });
                    ui.add(egui::TextEdit::singleline(v).desired_width(f32::INFINITY));
                });
                ui.end_row();
            };
            combo(ui, "Source", &mut r.source, release::SOURCES);
            combo(ui, "Special", &mut r.special, release::SPECIALS);
            combo(ui, "Type", &mut r.release_type, release::TYPES);
            text(ui, "Language", &mut r.language);
            text(ui, "Country", &mut r.country);
            text(ui, "Liveset date", &mut r.live_date);
            text(ui, "Street date", &mut r.street_date);
            text(ui, "Release date", &mut r.release_date);
            text(ui, "Buy URL", &mut r.url2);
            text(ui, "Comment tag", &mut r.comment);
        });

        ui.add_space(6.0);
        ui.label("Additions");
        ui.horizontal_wrapped(|ui| {
            for a in release::ADDITIONS {
                let mut on = r.additions.iter().any(|x| x == a);
                if ui.toggle_value(&mut on, *a).changed() {
                    if on {
                        r.additions.push(a.to_string());
                    } else {
                        r.additions.retain(|x| x != a);
                    }
                }
            }
            let custom: Vec<String> =
                r.additions.iter().filter(|a| !release::ADDITIONS.contains(&a.as_str())).cloned().collect();
            for a in custom {
                let mut on = true;
                if ui.toggle_value(&mut on, &a).changed() && !on {
                    r.additions.retain(|x| x != &a);
                }
            }
            ui.add(egui::TextEdit::singleline(&mut self.new_addition).desired_width(60.0).hint_text("own"));
            if ui.small_button("+").clicked() && !self.new_addition.trim().is_empty() {
                r.additions.push(self.new_addition.trim().to_string());
                self.new_addition.clear();
            }
        });
        ui.label("Flags");
        ui.horizontal_wrapped(|ui| {
            for f in release::FLAGS {
                let mut on = r.flags.iter().any(|x| x == f);
                if ui.toggle_value(&mut on, *f).changed() {
                    if on {
                        r.flags.push(f.to_string());
                    } else {
                        r.flags.retain(|x| x != f);
                    }
                }
            }
            ui.toggle_value(&mut r.internal, "_INT");
        });
        ui.add_space(6.0);
        ui.label("Release notes (#Rnotes)");
        ui.add(egui::TextEdit::multiline(&mut r.notes).desired_rows(4).desired_width(f32::INFINITY));
    }

    fn tracks_tab(&mut self, ui: &mut egui::Ui) {
        let Some(sc) = &self.scan else {
            ui.label("Open a release folder.");
            return;
        };
        let names = release::compute_names(sc, &self.info, &self.cfg);
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            egui::Grid::new("tracks").striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in ["CD", "#", "Artist", "Title", "Time", "Bitrate", "New name"] {
                    ui.strong(h);
                }
                ui.end_row();
                for (i, t) in sc.tracks.iter().enumerate() {
                    if self.info.tracks.len() <= i {
                        self.info.tracks.push(Default::default());
                    }
                    let e = &mut self.info.tracks[i];
                    ui.label(t.cd.to_string());
                    ui.label(format!("{:02}", t.number));
                    ui.add_sized([150.0, 20.0], egui::TextEdit::singleline(&mut e.artist));
                    ui.add_sized([220.0, 20.0], egui::TextEdit::singleline(&mut e.title));
                    ui.label(muzak_releaser::text::fmt_mmss(t.secs.round() as u64, true));
                    ui.label(format!("{}{}", t.kbps, if t.vbr { " VBR" } else { "" }));
                    ui.monospace(names.tracks.get(i).cloned().unwrap_or_default());
                    ui.end_row();
                }
                for (p, n) in sc.covers.iter().zip(&names.covers) {
                    ui.label("");
                    ui.label("");
                    ui.label("cover");
                    ui.label(p.file_name().unwrap_or_default().to_string_lossy());
                    ui.label("");
                    ui.label("");
                    ui.monospace(n);
                    ui.end_row();
                }
            });
        });
    }

    fn nfo_tab(&mut self, ui: &mut egui::Ui) {
        let Some(sc) = &self.scan else {
            ui.label("Open a release folder.");
            return;
        };
        let h = hash_state(&self.info, &self.cfg);
        if self.nfo_cache.as_ref().is_none_or(|(k, _)| *k != h) {
            let names = release::compute_names(sc, &self.info, &self.cfg);
            let nfo = release::render_nfo(
                sc,
                &self.info,
                &names,
                &self.cfg,
                self.cfg.release_counter + 1,
                &release::load_skl(&self.cfg),
            );
            self.nfo_cache = Some((h, nfo.text.replace("\r\n", "\n")));
        }
        let text = self.nfo_cache.as_ref().map(|(_, t)| t.clone()).unwrap_or_default();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add(
                egui::Label::new(egui::RichText::new(text).family(egui::FontFamily::Name("nfo".into())).size(16.0))
                    .extend(),
            );
        });
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.cfg;
        let mut changed = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.heading("Group");
            egui::Grid::new("grp").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                for (label, v) in [
                    ("Group tag", &mut c.group),
                    ("URL (#Url)", &mut c.url),
                    ("Ripper", &mut c.ripper),
                    ("Supplier", &mut c.supplier),
                    ("Grabber", &mut c.grabber),
                    ("Encoder fallback", &mut c.encoder),
                    ("Comment tag", &mut c.comment),
                    ("Template (.skl)", &mut c.skl),
                ] {
                    ui.label(label);
                    changed |= ui.add(egui::TextEdit::singleline(v).desired_width(360.0)).changed();
                    ui.end_row();
                }
            });
            if ui.button("Choose .skl ...").clicked()
                && let Some(p) = rfd::FileDialog::new().add_filter("skl", &["skl", "nfo", "txt"]).pick_file() {
                    c.skl = p.display().to_string();
                    changed = true;
                }
            ui.label("Group news (#Gnews)");
            changed |= ui
                .add(egui::TextEdit::multiline(&mut c.group_news).desired_rows(3).desired_width(f32::INFINITY))
                .changed();

            ui.separator();
            ui.heading("Naming");
            egui::Grid::new("case").num_columns(2).show(ui, |ui| {
                for (label, v) in [
                    ("Folder case", &mut c.dir_case),
                    ("File case", &mut c.file_case),
                    ("nfo/sfv/m3u case", &mut c.meta_case),
                    ("Tag case", &mut c.tag_case),
                ] {
                    ui.label(label);
                    egui::ComboBox::from_id_salt(label).selected_text(v.label()).show_ui(ui, |ui| {
                        for k in Case::ALL {
                            changed |= ui.selectable_value(v, k, k.label()).changed();
                        }
                    });
                    ui.end_row();
                }
                ui.label("Date format");
                changed |= ui.text_edit_singleline(&mut c.date_format).changed();
                ui.end_row();
                ui.label("Liveset date in name");
                changed |= ui.text_edit_singleline(&mut c.live_date_format).changed();
                ui.end_row();
                ui.label("VBR prefix");
                changed |= ui.text_edit_singleline(&mut c.vbr_string).changed();
                ui.end_row();
                ui.label("Decimal separator");
                changed |= ui.text_edit_singleline(&mut c.decimal_separator).changed();
                ui.end_row();
                ui.label("Artist/title separator");
                changed |= ui.text_edit_singleline(&mut c.track_separator).changed();
                ui.end_row();
                ui.label("Warn above name length");
                changed |= ui.add(egui::DragValue::new(&mut c.filename_limit).range(0..=255)).changed();
                ui.end_row();
            });
            for (label, v) in [
                ("Group tag on track files", &mut c.group_on_files),
                ("Group tag on nfo/sfv/m3u/jpg", &mut c.group_on_meta),
                ("Artist in track file names", &mut c.artist_in_filenames),
                ("Rename the folder to the release name", &mut c.rename_dir),
                ("Space before kbps", &mut c.space_before_kbps),
                ("Leading zero in times", &mut c.time_leading_zero),
                ("Wrap long values in the nfo", &mut c.wrap_tags),
            ] {
                changed |= ui.checkbox(v, label).changed();
            }
            ui.separator();
            ui.heading("Tags and files");
            for (label, v) in [
                ("Write ID3v1.1 (MP3)", &mut c.id3v1),
                ("ID3v2.3 instead of ID3v2.4", &mut c.id3v23),
                ("Track tag as n/total", &mut c.track_with_total),
                ("Multi-CD: track tag restarts at 1 per CD", &mut c.multicd_tag_restart),
                ("Remove pictures from FLAC files", &mut c.flac_remove_pictures),
                ("Label in comment tag", &mut c.label_in_comment),
                ("Size/date comments in .sfv", &mut c.sfv_comments),
                ("Multi-CD super .m3u", &mut c.super_m3u),
                ("Remove EXIF/IPTC from covers", &mut c.strip_jpeg_meta),
            ] {
                changed |= ui.checkbox(v, label).changed();
            }
            ui.horizontal(|ui| {
                ui.label("Release counter (#Rc)");
                changed |= ui.add(egui::DragValue::new(&mut c.release_counter)).changed();
            });
            ui.separator();
            ui.heading("Character replacements");
            let mut remove = None;
            for (i, (from, to)) in c.replacements.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    changed |= ui.add(egui::TextEdit::singleline(from).desired_width(40.0)).changed();
                    ui.label("→");
                    changed |= ui.add(egui::TextEdit::singleline(to).desired_width(60.0)).changed();
                    if ui.small_button("✕").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                c.replacements.remove(i);
                changed = true;
            }
            if ui.button("Add replacement").clicked() {
                c.replacements.push((String::new(), String::new()));
            }
            ui.add_space(8.0);
            ui.label(format!("Settings file: {}", self.cfg_path.display()));
        });
        if changed {
            self.save_cfg();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.apply_theme(&ctx);

        // dropped folder
        let dropped: Option<PathBuf> = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(p) = dropped {
            let p = if p.is_dir() { p } else { p.parent().map(PathBuf::from).unwrap_or(p) };
            self.dir = p.display().to_string();
            self.start_scan(&ctx);
        }

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Folder");
                let resp = ui.add(egui::TextEdit::singleline(&mut self.dir).desired_width(ui.available_width() - 330.0));
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.start_scan(&ctx);
                }
                if ui.button("Browse ...").clicked() {
                    let mut d = rfd::FileDialog::new();
                    if std::path::Path::new(&self.dir).is_dir() {
                        d = d.set_directory(&self.dir);
                    }
                    if let Some(p) = d.pick_folder() {
                        self.dir = p.display().to_string();
                        self.start_scan(&ctx);
                    }
                }
                if ui.add_enabled(!self.busy, egui::Button::new("Rescan")).clicked() {
                    self.start_scan(&ctx);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let before = self.cfg.theme;
                    egui::ComboBox::from_id_salt("theme")
                        .selected_text(match self.cfg.theme {
                            Theme::System => "System",
                            Theme::Light => "Light",
                            Theme::Dark => "Dark",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.cfg.theme, Theme::System, "System");
                            ui.selectable_value(&mut self.cfg.theme, Theme::Light, "Light");
                            ui.selectable_value(&mut self.cfg.theme, Theme::Dark, "Dark");
                        });
                    ui.label("Theme");
                    if before != self.cfg.theme {
                        self.save_cfg();
                    }
                });
            });
            ui.add_space(4.0);
        });

        egui::Panel::bottom("bottom").show(ui, |ui| {
            ui.add_space(4.0);
            if let Some(sc) = &self.scan {
                let names = release::compute_names(sc, &self.info, &self.cfg);
                ui.horizontal(|ui| {
                    ui.label("Release name");
                    let mut name = if self.info.name_override.is_empty() {
                        names.release.clone()
                    } else {
                        self.info.name_override.clone()
                    };
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut name)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(ui.available_width() - 90.0),
                    );
                    if resp.changed() {
                        self.info.name_override = name;
                    }
                    if ui
                        .add_enabled(!self.info.name_override.is_empty(), egui::Button::new("Auto"))
                        .on_hover_text("Go back to the generated name")
                        .clicked()
                    {
                        self.info.name_override.clear();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("nfo/sfv/m3u");
                    ui.monospace(&names.meta_base);
                });
                for w in sc.warnings.iter().chain(&names.warnings) {
                    ui.colored_label(ui.visuals().warn_fg_color, format!("⚠ {w}"));
                }
            }
            ui.horizontal(|ui| {
                let ready = self.scan.as_ref().is_some_and(|s| !s.tracks.is_empty()) && !self.busy;
                if ui.add_enabled(ready, egui::Button::new("Generate release")).clicked() {
                    self.confirm = Some(Mode::Full);
                }
                if ui
                    .add_enabled(ready, egui::Button::new("Rename only"))
                    .on_hover_text("Renamer mode: tag and rename, no nfo/sfv/m3u")
                    .clicked()
                {
                    self.confirm = Some(Mode::RenameOnly);
                }
                if self.busy {
                    ui.spinner();
                }
                ui.label(&self.status);
            });
            ui.add_space(4.0);
        });

        egui::Panel::left("form").resizable(true).default_size(430.0).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.add_space(4.0);
                self.form(ui);
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Tracks, "Tracks");
                ui.selectable_value(&mut self.tab, Tab::Nfo, "NFO preview");
                ui.selectable_value(&mut self.tab, Tab::Settings, "Settings");
                ui.selectable_value(&mut self.tab, Tab::Log, "Log");
            });
            ui.separator();
            match self.tab {
                Tab::Tracks => self.tracks_tab(ui),
                Tab::Nfo => self.nfo_tab(ui),
                Tab::Settings => self.settings_tab(ui),
                Tab::Log => {
                    egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                        for l in &self.log {
                            ui.monospace(l);
                        }
                    });
                }
            }
        });

        if let Some(mode) = self.confirm {
            let name = self
                .scan
                .as_ref()
                .map(|sc| release::compute_names(sc, &self.info, &self.cfg).release)
                .unwrap_or_default();
            egui::Window::new("Confirm")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| {
                    ui.label(match mode {
                        Mode::Full => "Write tags, rename files, replace .nfo/.sfv/.m3u and create:",
                        Mode::RenameOnly => "Write tags and rename files for:",
                    });
                    ui.monospace(&name);
                    ui.horizontal(|ui| {
                        if ui.button("Go").clicked() {
                            self.confirm = None;
                            self.start_generate(&ctx, mode);
                        }
                        if ui.button("Cancel").clicked() {
                            self.confirm = None;
                        }
                    });
                });
        }
    }
}

fn main() -> eframe::Result {
    // muzak-releaser-gui [FOLDER] [--tab tracks|nfo|settings|log]
    let mut start_dir = None;
    let mut tab = Tab::Tracks;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--tab" {
            tab = match args.next().as_deref() {
                Some("nfo") => Tab::Nfo,
                Some("settings") => Tab::Settings,
                Some("log") => Tab::Log,
                _ => Tab::Tracks,
            };
        } else {
            start_dir = Some(a);
        }
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Muzak Releaser")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([900.0, 600.0])
        .with_drag_and_drop(true);
    // MUZAK_RELEASER_WINDOW_POS=x,y places the window (used for testing on a given monitor)
    let forced_pos = std::env::var("MUZAK_RELEASER_WINDOW_POS").ok().and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some(egui::pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
    });
    if let Some(p) = forced_pos {
        viewport = viewport.with_position(p);
    }
    let options = eframe::NativeOptions {
        viewport,
        // remember size/position between runs, unless a position was forced
        persist_window: forced_pos.is_none(),
        ..Default::default()
    };
    eframe::run_native("Muzak Releaser", options, Box::new(|cc| Ok(Box::new(App::new(cc, start_dir, tab)))))
}
