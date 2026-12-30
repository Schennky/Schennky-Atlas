#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod checks;
mod cleanup;
mod facts;
mod modules;
mod nettest;
mod power;
mod registry;
mod theme;
mod update;
mod windows;

use actions::{Entry, Undo};
use checks::{score, Action, Check, Level, Module, Status};
use eframe::egui::{self, Color32, Frame, Layout, Margin, RichText, Sense, Stroke, TextureHandle};
use modules::network::{BENCHMARK_CATEGORY, BENCHMARK_ID};
use nettest::{DnsReport, SpeedReport};
use registry::{show, Live};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use theme::{bold, card, ghost_button, inset, nav_item, pill, primary_button, score_ring, toggle};

enum Outcome {
    Scanned(Result<facts::Facts, String>, Vec<Check>),
    Changed(Vec<(String, Result<String, String>)>, Vec<Entry>, Option<String>),
    Done(Result<(), String>, &'static str),
    Speed(Result<SpeedReport, String>),
    DnsBench(Result<DnsReport, String>),
}

#[derive(PartialEq, Clone, Copy)]
enum View {
    Overview,
    Module(Module),
    Inventory,
    Journal,
}

enum UpdateMsg {
    Checked(Result<Option<update::Release>, String>, bool),
    Downloaded(Result<std::path::PathBuf, String>),
}

/// Update state; the check and the download run on their own thread, beside scans and changes.
enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    CheckFailed(String),
    Available(update::Release),
    Downloading(update::Release),
    /// Downloaded and verified; installed as soon as no other task is running.
    Ready(update::Release, std::path::PathBuf),
    Failed(update::Release, String),
    /// Hidden with « Plus tard » until the user asks to see it again.
    Dismissed(update::Release),
}

struct Auditor {
    facts: Option<Result<facts::Facts, String>>,
    checks: Vec<Check>,
    selected: BTreeSet<String>,
    journal: Vec<Entry>,
    task: Option<Receiver<Outcome>>,
    confirm: bool,
    view: View,
    show_all: bool,
    notices: Vec<(bool, String)>,
    gradient: TextureHandle,
    logo: Option<TextureHandle>,
    speed: Option<Result<SpeedReport, String>>,
    dns_bench: Option<Result<DnsReport, String>>,
    /// Live status of the running measurement, and the flag that stops it.
    progress: nettest::Progress,
    cancel: Arc<AtomicBool>,
    measuring: bool,
    update: UpdateState,
    update_rx: Option<Receiver<UpdateMsg>>,
    update_progress: nettest::Progress,
}

fn risk_color(level: Level) -> Color32 {
    match level {
        Level::Low => theme::GREEN,
        Level::Medium => theme::ORANGE,
        Level::High => theme::RED,
    }
}

fn impact_color(level: Level) -> Color32 {
    match level {
        Level::Low => theme::BLUE,
        Level::Medium => theme::VIOLET,
        Level::High => theme::PINK,
    }
}

fn status_color(status: Status) -> Color32 {
    match status {
        Status::Problem => theme::RED,
        Status::Recommended => theme::CYAN,
        Status::Optional => theme::VIOLET,
        Status::Manual => theme::ORANGE,
        Status::Info => theme::MUTED,
        Status::Optimal => theme::GREEN,
    }
}

fn entry_needs_admin(entry: &Entry) -> bool {
    match &entry.undo {
        Undo::Registry(changes) => changes.iter().any(|c| c.hive == registry::Hive::Hklm),
        Undo::Dns(_) => true,
        Undo::Power(_) => false,
    }
}

fn section_title(ui: &mut egui::Ui, title: &str, count: usize) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(bold(17.0)).color(theme::TEXT));
        pill(ui, count.to_string(), theme::MUTED);
    });
    ui.add_space(2.0);
}

fn count(checks: &[Check], module: Module, status: Status) -> usize {
    checks.iter().filter(|c| c.module == module && c.status == status).count()
}

/// Badge shown next to a module: problems in red, otherwise recommendations in cyan.
fn module_badge(checks: &[Check], module: Module) -> Option<(usize, Color32)> {
    let problems = count(checks, module, Status::Problem);
    if problems > 0 {
        return Some((problems, theme::RED));
    }
    Some((count(checks, module, Status::Recommended), theme::CYAN))
}

impl Auditor {
    fn new(ctx: &egui::Context, gradient: TextureHandle) -> Self {
        let (journal, notices) = match actions::load_journal() {
            Ok(j) => (j, Vec::new()),
            Err(err) => (Vec::new(), vec![(false, err)]),
        };
        let logo = eframe::icon_data::from_png_bytes(LOGO_PNG).ok().map(|icon| {
            let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
            ctx.load_texture("logo", image, egui::TextureOptions::LINEAR)
        });
        let mut app = Auditor {
            facts: None,
            checks: Vec::new(),
            selected: BTreeSet::new(),
            journal,
            task: None,
            confirm: false,
            view: View::Overview,
            show_all: false,
            notices,
            gradient,
            logo,
            speed: None,
            dns_bench: None,
            progress: nettest::Progress::default(),
            cancel: Arc::new(AtomicBool::new(false)),
            measuring: false,
            update: UpdateState::Idle,
            update_rx: None,
            update_progress: nettest::Progress::default(),
        };
        app.scan(ctx);
        app.check_update(ctx, false);
        app
    }

    fn update_job(&mut self, ctx: &egui::Context, job: impl FnOnce() -> UpdateMsg + Send + 'static) {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new().spawn(move || {
            let _ = sender.send(job());
            ctx.request_repaint();
        });
        match spawned {
            Ok(_) => self.update_rx = Some(receiver),
            Err(err) => self.notices.push((false, format!("Impossible de lancer la tâche : {err}"))),
        }
    }

    /// `manual`: requested by the user, so the result is always reported.
    fn check_update(&mut self, ctx: &egui::Context, manual: bool) {
        if self.update_rx.is_some() {
            return;
        }
        self.update = UpdateState::Checking;
        self.update_job(ctx, move || UpdateMsg::Checked(update::check(), manual));
    }

    fn download_update(&mut self, ctx: &egui::Context, release: update::Release) {
        let Some(installer) = release.installer.clone() else { return };
        if let Ok(mut p) = self.update_progress.lock() {
            p.clear();
        }
        let progress = self.update_progress.clone();
        let repaint = ctx.clone();
        self.update = UpdateState::Downloading(release);
        self.update_job(ctx, move || {
            let done = Arc::new(AtomicBool::new(false));
            let ticker = {
                let done = done.clone();
                std::thread::spawn(move || {
                    while !done.load(Ordering::Relaxed) {
                        repaint.request_repaint();
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                })
            };
            let result = update::download(&installer, &progress);
            done.store(true, Ordering::Relaxed);
            let _ = ticker.join();
            UpdateMsg::Downloaded(result)
        });
    }

    fn finish_update(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.update_rx {
            let msg = match rx.try_recv() {
                Ok(msg) => Some(msg),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    self.update_rx = None;
                    self.update = UpdateState::CheckFailed("La vérification s’est interrompue.".into());
                    None
                }
            };
            if let Some(msg) = msg {
                self.update_rx = None;
                let state = std::mem::replace(&mut self.update, UpdateState::Idle);
                self.update = match (msg, state) {
                    (UpdateMsg::Checked(Ok(Some(release)), _), _) => UpdateState::Available(release),
                    (UpdateMsg::Checked(Ok(None), manual), _) => {
                        if manual {
                            self.notices.push((true, format!("Schennky Atlas {} est à jour.", update::CURRENT)));
                        }
                        UpdateState::UpToDate
                    }
                    (UpdateMsg::Checked(Err(err), manual), _) => {
                        if manual {
                            self.notices.push((false, err.clone()));
                        }
                        UpdateState::CheckFailed(err)
                    }
                    (UpdateMsg::Downloaded(Ok(path)), UpdateState::Downloading(release)) => UpdateState::Ready(release, path),
                    (UpdateMsg::Downloaded(Err(err)), UpdateState::Downloading(release)) => UpdateState::Failed(release, err),
                    (_, state) => state,
                };
            }
        }
        // Installing closes the app: wait until scans and changes are finished.
        if let UpdateState::Ready(release, path) = &self.update {
            if self.task.is_none() && !self.confirm {
                match update::launch(path) {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(err) => self.update = UpdateState::Failed(release.clone(), err),
                }
            }
        }
    }

    fn update_banner(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let release = match &self.update {
            UpdateState::Available(r) | UpdateState::Downloading(r) | UpdateState::Ready(r, _) | UpdateState::Failed(r, _) => r.clone(),
            _ => return,
        };
        ui.add_space(8.0);
        card(ui, theme::CYAN, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("Nouvelle version disponible : {}", release.version)).font(bold(16.0)).color(theme::TEXT));
                    ui.label(RichText::new(format!("Version installée : {}", update::CURRENT)).color(theme::MUTED));
                });
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    match &self.update {
                        UpdateState::Downloading(_) => {
                            let progress = self.update_progress.lock().map(|p| p.clone()).unwrap_or_default();
                            ui.label(RichText::new(if progress.is_empty() { "Téléchargement…".into() } else { progress }).color(theme::MUTED));
                            ui.spinner();
                        }
                        UpdateState::Ready(..) => {
                            ui.label(RichText::new("Installation dès la fin de l’opération en cours…").color(theme::MUTED));
                            ui.spinner();
                        }
                        _ => {
                            if release.installer.is_some() {
                                if primary_button(ui, self.gradient.id(), "Installer la mise à jour", true)
                                    .on_hover_text("Télécharge et vérifie l’installeur, puis ferme l’application, installe la mise à jour et la relance.")
                                    .clicked()
                                {
                                    self.download_update(ctx, release.clone());
                                }
                            }
                            if ui.add(ghost_button("Plus tard")).clicked() {
                                self.update = UpdateState::Dismissed(release.clone());
                            }
                        }
                    }
                    if ui.add(ghost_button("Voir les nouveautés")).clicked() {
                        if let Err(err) = update::open_page(&release.page) {
                            self.notices.push((false, err));
                        }
                    }
                });
            });
            if let UpdateState::Failed(_, err) = &self.update {
                theme::toast(ui, false, err);
            }
            if release.installer.is_none() {
                ui.label(RichText::new("Aucun installeur n’est joint à cette release : télécharge-la depuis la page GitHub.").color(theme::ORANGE));
            }
            if !release.notes.is_empty() {
                egui::CollapsingHeader::new("Nouveautés").id_salt("update-notes").show(ui, |ui| {
                    let notes: String = release.notes.chars().take(2000).collect();
                    egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| ui.label(RichText::new(notes).color(theme::MUTED)));
                });
            }
        });
    }

    fn is_admin(&self) -> bool {
        matches!(&self.facts, Some(Ok(f)) if f.is_admin)
    }

    fn start(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Outcome + Send + 'static) {
        self.cancel.store(false, Ordering::Relaxed);
        if let Ok(mut p) = self.progress.lock() {
            p.clear();
        }
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        match std::thread::Builder::new().spawn(move || {
            let _ = sender.send(job());
            ctx.request_repaint();
        }) {
            Ok(_) => self.task = Some(receiver),
            Err(err) => self.notices.push((false, format!("Impossible de lancer la tâche : {err}"))),
        }
    }

    /// Repaints regularly so that the progress line of a measurement stays current.
    fn start_measure(&mut self, ctx: &egui::Context, job: impl FnOnce(&nettest::Progress, &AtomicBool) -> Outcome + Send + 'static) {
        let (progress, cancel) = (self.progress.clone(), self.cancel.clone());
        let repaint = ctx.clone();
        self.start(ctx, move || {
            let done = Arc::new(AtomicBool::new(false));
            let ticker = {
                let done = done.clone();
                std::thread::spawn(move || {
                    while !done.load(Ordering::Relaxed) {
                        repaint.request_repaint();
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                })
            };
            let outcome = job(&progress, &cancel);
            done.store(true, Ordering::Relaxed);
            let _ = ticker.join();
            outcome
        });
        self.measuring = self.task.is_some();
    }

    fn run_speedtest(&mut self, ctx: &egui::Context) {
        self.start_measure(ctx, |progress, cancel| Outcome::Speed(nettest::speedtest(progress, cancel)));
    }

    fn run_dns_benchmark(&mut self, ctx: &egui::Context) {
        let current = match &self.facts {
            Some(Ok(f)) => f.net.active().map(|a| a.dns.clone()).unwrap_or_default(),
            _ => Vec::new(),
        };
        self.start_measure(ctx, move |progress, cancel| Outcome::DnsBench(nettest::dns_benchmark(&current, progress, cancel)));
    }

    /// Adds (or refreshes) the recommendation derived from the last DNS benchmark.
    fn with_benchmark(&self, checks: &mut Vec<Check>, facts: &Result<facts::Facts, String>) {
        checks.retain(|c| c.id != BENCHMARK_ID);
        if let (Some(Ok(report)), Ok(facts)) = (&self.dns_bench, facts) {
            checks.extend(modules::network::benchmark_check(&Live, facts, report));
        }
    }

    fn scan(&mut self, ctx: &egui::Context) {
        self.start(ctx, || {
            let facts = facts::scan();
            let power = power::scan();
            let empty = facts::Facts::default();
            let checks = checks::evaluate(&Live, facts.as_ref().unwrap_or(&empty), &power);
            Outcome::Scanned(facts, checks)
        });
    }

    fn finish_task(&mut self, ctx: &egui::Context) {
        let Some(task) = &self.task else { return };
        let outcome = match task.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.task = None;
                self.notices.push((false, "La tâche s’est interrompue sans résultat.".into()));
                return;
            }
        };
        self.task = None;
        self.measuring = false;
        match outcome {
            Outcome::Scanned(facts, mut checks) => {
                self.with_benchmark(&mut checks, &facts);
                self.selected.retain(|id| checks.iter().any(|c| &c.id == id && c.applicable()));
                self.checks = checks;
                self.facts = Some(facts);
            }
            Outcome::Changed(results, journal, save_error) => {
                self.journal = journal;
                for (title, result) in results {
                    self.notices.push(match result {
                        Ok(message) => (true, format!("{title} : {message}")),
                        Err(err) => (false, format!("{title} : {err}")),
                    });
                }
                if let Some(err) = save_error {
                    self.notices.push((false, format!("Journal non enregistré : {err}")));
                }
                self.selected.clear();
                self.scan(ctx);
            }
            Outcome::Done(result, success) => self.notices.push(match result {
                Ok(()) => (true, success.into()),
                Err(err) => (false, err),
            }),
            Outcome::Speed(result) => self.speed = Some(result),
            Outcome::DnsBench(result) => {
                self.dns_bench = Some(result);
                self.selected.remove(BENCHMARK_ID);
                let mut checks = std::mem::take(&mut self.checks);
                if let Some(facts) = &self.facts {
                    self.with_benchmark(&mut checks, facts);
                }
                self.checks = checks;
            }
        }
    }

    fn chosen(&self) -> Vec<&Check> {
        self.checks.iter().filter(|c| self.selected.contains(&c.id) && c.applicable()).collect()
    }

    fn apply_selected(&mut self, ctx: &egui::Context) {
        let chosen: Vec<Check> = self.chosen().into_iter().cloned().collect();
        let mut journal = self.journal.clone();
        self.start(ctx, move || {
            let mut results = Vec::new();
            let mut save_error = None;
            for check in chosen {
                let (result, entry) = actions::apply(&Live, &check);
                if let Some(entry) = entry {
                    journal.push(entry);
                    // Saved after each change so an interruption never loses an undo record.
                    if let Err(err) = actions::save_journal(&journal) {
                        save_error = Some(err);
                    }
                }
                results.push((check.title, result));
            }
            Outcome::Changed(results, journal, save_error)
        });
    }

    fn undo(&mut self, ctx: &egui::Context, indices: Vec<usize>) {
        let mut journal = self.journal.clone();
        self.start(ctx, move || {
            let mut results = Vec::new();
            let mut save_error = None;
            // Most recent first; stop at the first failure to keep a consistent history.
            for index in indices.into_iter().rev() {
                let entry = journal[index].clone();
                let result = actions::undo(&Live, &entry);
                let ok = result.is_ok();
                results.push((format!("Annulation : {}", entry.title), result.map(|()| "fait".to_string())));
                if !ok {
                    break;
                }
                journal.remove(index);
                if let Err(err) = actions::save_journal(&journal) {
                    save_error = Some(err);
                }
            }
            Outcome::Changed(results, journal, save_error)
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let tex = self.gradient.id();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new((logo.id(), egui::vec2(44.0, 44.0))));
                ui.add_space(4.0);
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(RichText::new("Schennky").font(bold(22.0)).color(theme::TEXT));
                    ui.label(RichText::new("Atlas").font(bold(22.0)).color(theme::CYAN));
                });
                ui.label(RichText::new("Boîte à outils Windows").small().color(theme::MUTED));
            });
        });
        ui.add_space(14.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        let problems = self.checks.iter().filter(|c| c.status == Status::Problem).count();
        if nav_item(ui, tex, "🏠", "Vue d’ensemble", Some((problems, theme::RED)), self.view == View::Overview).clicked() {
            self.view = View::Overview;
        }
        ui.add_space(10.0);
        ui.label(RichText::new("MODULES").small().color(theme::MUTED));
        for module in Module::ALL {
            let badge = module_badge(&self.checks, module);
            if nav_item(ui, tex, module.icon(), module.label(), badge, self.view == View::Module(module)).clicked() {
                self.view = View::Module(module);
            }
        }
        ui.add_space(10.0);
        ui.label(RichText::new("OUTILS").small().color(theme::MUTED));
        if nav_item(ui, tex, "📋", "Inventaire", None, self.view == View::Inventory).clicked() {
            self.view = View::Inventory;
        }
        let journal = Some((self.journal.len(), theme::VIOLET));
        if nav_item(ui, tex, "↺", "Journal", journal, self.view == View::Journal).clicked() {
            self.view = View::Journal;
        }
        ui.with_layout(Layout::bottom_up(egui::Align::Min), |ui| {
            let ctx = ui.ctx().clone();
            let (text, color) = match &self.update {
                UpdateState::Checking => ("Recherche de mises à jour…".to_string(), theme::MUTED),
                UpdateState::UpToDate => ("À jour".to_string(), theme::GREEN),
                UpdateState::CheckFailed(_) => ("Mises à jour : vérification impossible".to_string(), theme::ORANGE),
                UpdateState::Available(r)
                | UpdateState::Downloading(r)
                | UpdateState::Ready(r, _)
                | UpdateState::Failed(r, _)
                | UpdateState::Dismissed(r) => (format!("Version {} disponible", r.version), theme::CYAN),
                UpdateState::Idle => (String::new(), theme::MUTED),
            };
            let idle = self.update_rx.is_none() && !matches!(self.update, UpdateState::Ready(..));
            if let UpdateState::Dismissed(release) = &self.update {
                if ui.add(egui::Button::new(RichText::new("Afficher la mise à jour").small().color(theme::CYAN)).frame(false)).clicked() {
                    self.update = UpdateState::Available(release.clone());
                }
            } else if ui.add_enabled(idle, egui::Button::new(RichText::new("Rechercher les mises à jour").small()).frame(false)).clicked() {
                self.check_update(&ctx, true);
            }
            if !text.is_empty() {
                let label = ui.label(RichText::new(text).small().color(color));
                if let UpdateState::CheckFailed(err) = &self.update {
                    label.on_hover_text(err);
                }
            }
            ui.label(RichText::new(format!("Schennky Atlas {}{}", update::CURRENT, if update::CURRENT.starts_with("0.") { " (bêta)" } else { "" })).small().color(theme::MUTED));
        });
    }

    fn header(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tex = self.gradient.id();
        let busy = self.task.is_some();
        let admin_state = self.facts.as_ref().map(|f| matches!(f, Ok(f) if f.is_admin));
        let (title, subtitle) = match self.view {
            View::Overview => ("Vue d’ensemble".to_string(), "Bilan de tous les modules après un scan en lecture seule."),
            View::Module(m) => (format!("{}  {}", m.icon(), m.label()), m.tagline()),
            View::Inventory => ("Inventaire".to_string(), "Matériel et système détectés."),
            View::Journal => ("Journal".to_string(), "Changements appliqués et annulation."),
        };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).font(bold(22.0)).color(theme::TEXT));
                ui.label(RichText::new(subtitle).color(theme::MUTED));
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, tex, "Relancer le scan", !busy && !self.confirm).clicked() {
                    self.scan(ctx);
                }
                if ui
                    .add_enabled(!busy && admin_state == Some(true), ghost_button("Point de restauration"))
                    .on_disabled_hover_text("Nécessite les droits administrateur.")
                    .clicked()
                {
                    self.start(ctx, || Outcome::Done(actions::create_restore_point(), "Point de restauration créé par Windows."));
                }
                match admin_state {
                    Some(true) => {
                        pill(ui, "● Administrateur", theme::GREEN);
                    }
                    Some(false) => {
                        if ui.add_enabled(!busy, ghost_button("Relancer en administrateur")).clicked() {
                            match actions::relaunch_as_admin() {
                                Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                                Err(err) => self.notices.push((false, err)),
                            }
                        }
                        pill(ui, "● Sans droits admin", theme::ORANGE);
                    }
                    None => {}
                }
                if busy {
                    let progress = self.progress.lock().map(|p| p.clone()).unwrap_or_default();
                    let text = if progress.is_empty() { "Opération en cours…".to_string() } else { progress };
                    ui.label(RichText::new(text).color(theme::MUTED));
                    ui.spinner();
                }
            });
        });
        self.update_banner(ui, ctx);
        if !self.notices.is_empty() {
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                for (ok, message) in &self.notices {
                    theme::toast(ui, *ok, message);
                }
            });
            if ui.add(ghost_button("Effacer les messages")).clicked() {
                self.notices.clear();
            }
        }
    }

    fn scanning(&self, ui: &mut egui::Ui) -> bool {
        if !self.checks.is_empty() {
            return false;
        }
        ui.vertical_centered(|ui| {
            ui.add_space(90.0);
            ui.spinner();
            ui.label(RichText::new("Scan en cours… (environ 20 secondes)").font(bold(16.0)));
            ui.label(
                RichText::new("Lecture seule : sécurité, journaux d’événements, matériel, stockage, et quelques pings et requêtes DNS pour le réseau.")
                    .color(theme::MUTED),
            );
        });
        true
    }

    fn overview(&mut self, ui: &mut egui::Ui) {
        if self.scanning(ui) {
            return;
        }
        let mut go = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pill(ui, "1 · Scan en lecture seule", theme::CYAN);
                pill(ui, "2 · Classement par risque et impact", theme::VIOLET);
                pill(ui, "3 · Tu choisis ce qui est appliqué", theme::PINK);
            });
            ui.add_space(8.0);
            let problems: Vec<&Check> = self.checks.iter().filter(|c| c.status == Status::Problem).collect();
            if problems.is_empty() {
                theme::toast(ui, true, "Aucun problème important détecté. Les modules ci-dessous proposent encore des améliorations.");
            } else {
                card(ui, theme::RED, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Problèmes détectés").font(bold(17.0)));
                        pill(ui, problems.len().to_string(), theme::RED);
                    });
                    for c in &problems {
                        let row = ui
                            .horizontal(|ui| {
                                ui.label(RichText::new(c.module.icon()).color(theme::RED));
                                ui.label(RichText::new(&c.title).color(theme::TEXT));
                                ui.label(RichText::new(format!("— {}", c.module.label())).small().color(theme::MUTED));
                            })
                            .response
                            .interact(Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if row.clicked() {
                            go = Some(c.module);
                        }
                    }
                });
            }
            ui.add_space(10.0);
            let columns = if ui.available_width() > 900.0 { 3 } else { 2 };
            for row in Module::ALL.chunks(columns) {
                ui.columns(columns, |cols| {
                    for (col, module) in cols.iter_mut().zip(row) {
                        if self.module_tile(col, *module) {
                            go = Some(*module);
                        }
                    }
                });
                ui.add_space(6.0);
            }
        });
        if let Some(module) = go {
            self.view = View::Module(module);
        }
    }

    fn module_tile(&self, ui: &mut egui::Ui, module: Module) -> bool {
        let value = score(&self.checks, module);
        let accent = value.map_or(theme::MUTED, theme::score_color);
        let rect = card(ui, accent, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(150.0);
            ui.horizontal(|ui| {
                score_ring(ui, value, 58.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("{}  {}", module.icon(), module.label())).font(bold(15.5)));
                    ui.add(egui::Label::new(RichText::new(module.tagline()).small().color(theme::MUTED)).wrap());
                });
            });
            ui.horizontal_wrapped(|ui| {
                for status in [Status::Problem, Status::Recommended, Status::Optional, Status::Manual] {
                    let n = count(&self.checks, module, status);
                    if n > 0 {
                        pill(ui, format!("{n} {}", status.label().to_lowercase()), status_color(status));
                    }
                }
                if [Status::Problem, Status::Recommended, Status::Optional, Status::Manual]
                    .iter()
                    .all(|s| count(&self.checks, module, *s) == 0)
                {
                    pill(ui, "Rien à signaler", theme::GREEN);
                }
            });
            ui.min_rect()
        });
        ui.interact(rect, ui.id().with(("tile", module)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    fn check_card(&mut self, ui: &mut egui::Ui, check: &Check, editable: bool, admin: bool) -> Option<String> {
        let tex = self.gradient.id();
        let mut open = None;
        card(ui, status_color(check.status), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if check.applicable() {
                    let allowed = editable && (admin || !check.admin);
                    let mut on = self.selected.contains(&check.id);
                    let response = ui
                        .add_enabled(allowed, toggle(&mut on, tex))
                        .on_disabled_hover_text("Relance l’application en administrateur pour ce réglage.");
                    if response.changed() {
                        if on {
                            // Only one DNS change per apply: they target the same adapter.
                            if matches!(check.action, Some(Action::Dns(_))) {
                                for other in &self.checks {
                                    if other.id != check.id && matches!(other.action, Some(Action::Dns(_))) {
                                        self.selected.remove(&other.id);
                                    }
                                }
                            }
                            self.selected.insert(check.id.clone());
                        } else {
                            self.selected.remove(&check.id);
                        }
                    }
                }
                pill(ui, check.status.label(), status_color(check.status));
                ui.add(egui::Label::new(RichText::new(&check.title).font(bold(15.5))).wrap());
            });
            if !check.finding.is_empty() {
                inset(ui, &check.finding);
            }
            if !check.advice.is_empty() {
                ui.label(&check.advice);
            }
            if check.status.actionable() {
                ui.horizontal_wrapped(|ui| {
                    pill(ui, format!("Risque {}", check.risk.label().to_lowercase()), risk_color(check.risk));
                    pill(ui, format!("Impact {}", check.impact.label().to_lowercase()), impact_color(check.impact));
                    if check.admin {
                        pill(ui, "Admin requis", theme::MUTED);
                    }
                    if let Some(r) = check.restart {
                        pill(ui, r, theme::MUTED);
                    }
                    if check.reversible() {
                        pill(ui, "Réversible", theme::MUTED);
                    } else if check.applicable() {
                        pill(ui, "Irréversible", theme::ORANGE);
                    }
                });
                ui.label(RichText::new(format!("Risque : {}", check.risk_note)).small().color(theme::MUTED));
                ui.label(RichText::new(format!("Impact : {}", check.impact_note)).small().color(theme::MUTED));
            }
            if let Some(Action::Open(target)) = &check.action {
                let label = if target.starts_with("http") { "Ouvrir la page web" } else { "Ouvrir" };
                if ui.add(ghost_button(label)).on_hover_text(target).clicked() {
                    open = Some(target.clone());
                }
            }
        });
        ui.add_space(4.0);
        open
    }

    fn module_view(&mut self, ui: &mut egui::Ui, module: Module) {
        if self.scanning(ui) {
            return;
        }
        let tex = self.gradient.id();
        let admin = self.is_admin();
        let editable = self.task.is_none() && !self.confirm;
        let checks: Vec<Check> = self.checks.iter().filter(|c| c.module == module).cloned().collect();
        let stats = [Status::Problem, Status::Recommended, Status::Optional, Status::Manual, Status::Optimal]
            .map(|s| (s, checks.iter().filter(|c| c.status == s).count()));
        ui.horizontal(|ui| {
            score_ring(ui, score(&self.checks, module), 78.0);
            ui.columns(stats.len(), |cols| {
                for (col, (status, n)) in cols.iter_mut().zip(stats) {
                    theme::stat(col, n, status.label(), status_color(status));
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(toggle(&mut self.show_all, tex));
            ui.label(RichText::new("Afficher aussi les points OK et les informations").color(theme::MUTED));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(editable, ghost_button("Tout désélectionner")).clicked() {
                    self.selected.clear();
                }
                if ui
                    .add_enabled(editable, ghost_button("Sélectionner les recommandés"))
                    .on_hover_text("Uniquement les changements réversibles de ce module, avec statut Problème ou Recommandé.")
                    .clicked()
                {
                    for c in &checks {
                        if c.status <= Status::Recommended && c.reversible() && (admin || !c.admin) {
                            self.selected.insert(c.id.clone());
                        }
                    }
                }
            });
        });
        ui.add_space(4.0);

        let mut categories: Vec<&'static str> = Vec::new();
        for c in &checks {
            if !categories.contains(&c.category) {
                categories.push(c.category);
            }
        }
        let mut open = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if module == Module::Network {
                if let Some(target) = self.network_tools(ui, editable, admin) {
                    open = Some(target);
                }
            }
            let mut shown = 0;
            for category in categories {
                if category == BENCHMARK_CATEGORY {
                    continue;
                }
                let items: Vec<&Check> = checks
                    .iter()
                    .filter(|c| c.category == category && (self.show_all || c.status.actionable()))
                    .collect();
                if items.is_empty() {
                    continue;
                }
                shown += items.len();
                section_title(ui, category, items.len());
                for check in items {
                    if let Some(target) = self.check_card(ui, check, editable, admin) {
                        open = Some(target);
                    }
                }
            }
            if shown == 0 {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("✔ Tout est en ordre dans ce module").font(bold(18.0)).color(theme::GREEN));
                    ui.label(RichText::new("Active « Afficher aussi les points OK » pour voir le détail.").color(theme::MUTED));
                });
            }
        });
        if let Some(target) = open {
            if let Err(err) = actions::open(&target) {
                self.notices.push((false, err));
            }
        }
    }

    fn network_tools(&mut self, ui: &mut egui::Ui, editable: bool, admin: bool) -> Option<String> {
        let tex = self.gradient.id();
        let idle = self.task.is_none() && !self.confirm;
        let mut run_speed = false;
        let mut run_dns = false;
        section_title(ui, "Outils de mesure", 2);
        let mbps = |v: f64| if v >= 1000.0 { format!("{:.2} Gbit/s", v / 1000.0) } else { format!("{v:.0} Mbit/s") };

        card(ui, theme::CYAN, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("⚡ Speedtest multi-serveurs").font(bold(15.5)));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.measuring && ui.add(ghost_button("Arrêter")).clicked() {
                        self.cancel.store(true, Ordering::Relaxed);
                    }
                    run_speed = primary_button(ui, tex, "Lancer le speedtest", idle).clicked();
                });
            });
            let servers: Vec<String> = nettest::SPEED_SERVERS.iter().map(|s| format!("{} {}", s.name, s.location)).collect();
            ui.label(
                RichText::new(format!(
                    "Latence, débit descendant et débit montant mesurés vers {} serveurs ({}), puis moyenne. Environ 1 minute ; transfère plusieurs centaines de Mo (davantage en fibre). Ferme les téléchargements en cours pour un résultat fiable.",
                    servers.len(),
                    servers.join(", ")
                ))
                .small()
                .color(theme::MUTED),
            );
            match &self.speed {
                None => {}
                Some(Err(err)) => theme::toast(ui, false, err),
                Some(Ok(report)) => {
                    ui.add_space(6.0);
                    ui.columns(3, |cols| {
                        let show = |v: Option<f64>, f: &dyn Fn(f64) -> String| v.map_or("—".into(), f);
                        theme::stat(&mut cols[0], show(report.download(), &mbps), "Débit descendant moyen", theme::CYAN);
                        theme::stat(&mut cols[1], show(report.upload(), &mbps), "Débit montant moyen", theme::VIOLET);
                        theme::stat(&mut cols[2], show(report.latency(), &|v| format!("{v:.0} ms")), "Latence moyenne", theme::GREEN);
                    });
                    ui.add_space(6.0);
                    egui::Grid::new("speed").striped(true).spacing([24.0, 6.0]).show(ui, |ui| {
                        for head in ["Serveur", "Lieu", "Latence", "Descendant", "Montant"] {
                            ui.label(RichText::new(head).small().color(theme::MUTED));
                        }
                        ui.end_row();
                        for row in &report.rows {
                            ui.label(row.name);
                            ui.label(RichText::new(row.location).color(theme::MUTED));
                            ui.label(row.latency.map_or("—".into(), |v| format!("{v:.0} ms")));
                            match &row.download {
                                Ok(v) => ui.label(mbps(*v)),
                                Err(e) => ui.colored_label(theme::ORANGE, "échec").on_hover_text(e),
                            };
                            match &row.upload {
                                None => ui.label(RichText::new("non proposé").color(theme::MUTED)),
                                Some(Ok(v)) => ui.label(mbps(*v)),
                                Some(Err(e)) => ui.colored_label(theme::ORANGE, "échec").on_hover_text(e),
                            };
                            ui.end_row();
                        }
                    });
                    ui.label(
                        RichText::new("Les moyennes ignorent les serveurs en échec. Le débit montant n’est mesuré que sur les serveurs qui l’acceptent.")
                            .small()
                            .color(theme::MUTED),
                    );
                }
            }
        });
        ui.add_space(4.0);

        card(ui, theme::VIOLET, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("🧭 Benchmark DNS").font(bold(15.5)));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    run_dns = primary_button(ui, tex, "Lancer le benchmark DNS", idle && self.facts.is_some()).clicked();
                });
            });
            ui.label(
                RichText::new(format!(
                    "Compare {} résolveurs publics ({}) et ton DNS actuel sur 12 domaines courants, en alternant les serveurs. Classement par temps médian ; un serveur avec plus de {:.0} % d’échecs est écarté. Environ 20 secondes.",
                    modules::network::PROVIDERS.len() * 2,
                    modules::network::PROVIDERS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", "),
                    nettest::MAX_FAILURE_RATE * 100.0
                ))
                .small()
                .color(theme::MUTED),
            );
            match &self.dns_bench {
                None => {}
                Some(Err(err)) => theme::toast(ui, false, err),
                Some(Ok(report)) => {
                    let pick = report.pick().map(|(a, b)| (a.ip.clone(), b.ip.clone()));
                    ui.add_space(6.0);
                    egui::Grid::new("dns-bench").striped(true).spacing([24.0, 5.0]).show(ui, |ui| {
                        for head in ["#", "Fournisseur", "Adresse", "Médiane", "Échecs", ""] {
                            ui.label(RichText::new(head).small().color(theme::MUTED));
                        }
                        ui.end_row();
                        for (i, row) in report.rows.iter().enumerate() {
                            let color = if row.eligible() { theme::TEXT } else { theme::MUTED };
                            ui.label(RichText::new((i + 1).to_string()).color(theme::MUTED));
                            ui.label(RichText::new(row.provider.unwrap_or("DNS actuel (box / FAI)")).color(color));
                            ui.label(RichText::new(&row.ip).monospace().color(color));
                            ui.label(RichText::new(row.median.map_or("—".into(), |m| format!("{m:.0} ms"))).color(color));
                            let fail_color = if row.failures == 0 { theme::MUTED } else { theme::ORANGE };
                            ui.label(RichText::new(format!("{}/{}", row.failures, row.total)).color(fail_color));
                            ui.horizontal(|ui| {
                                if pick.as_ref().is_some_and(|(p, _)| *p == row.ip) {
                                    pill(ui, "Primaire", theme::GREEN);
                                }
                                if pick.as_ref().is_some_and(|(_, s)| *s == row.ip) {
                                    pill(ui, "Secondaire", theme::CYAN);
                                }
                                if row.current {
                                    pill(ui, "Actuel", theme::VIOLET);
                                }
                            });
                            ui.end_row();
                        }
                    });
                    if pick.is_none() {
                        theme::toast(ui, false, "Pas assez de serveurs fiables de deux fournisseurs différents pour proposer un changement.");
                    }
                }
            }
        });
        ui.add_space(4.0);

        let mut open = None;
        if let Some(check) = self.checks.iter().find(|c| c.id == BENCHMARK_ID).cloned() {
            open = self.check_card(ui, &check, editable, admin);
        }
        let ctx = ui.ctx().clone();
        if run_speed {
            self.run_speedtest(&ctx);
        }
        if run_dns {
            self.run_dns_benchmark(&ctx);
        }
        open
    }

    fn inventory_view(&self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match &self.facts {
            None => {
                ui.spinner();
            }
            Some(Err(err)) => theme::toast(ui, false, err),
            Some(Ok(facts)) => {
                for (name, rows) in facts.inventory() {
                    card(ui, theme::CYAN, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(name).font(bold(16.0)));
                        for row in rows {
                            ui.label(RichText::new(row).color(theme::MUTED));
                        }
                    });
                    ui.add_space(4.0);
                }
                let errors = facts.all_errors();
                if !errors.is_empty() {
                    card(ui, theme::ORANGE, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("Informations non lues").font(bold(16.0)));
                        for err in errors {
                            ui.colored_label(theme::ORANGE, err);
                        }
                    });
                }
            }
        });
    }

    fn journal_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Chaque changement réversible est enregistré avec sa valeur d’origine dans %LOCALAPPDATA%\\SchennkyAtlas\\journal.json. L’annulation reste possible après fermeture de l’application ; elle est refusée si le réglage a été modifié entre-temps par autre chose. Les nettoyages de fichiers sont définitifs et n’apparaissent pas ici.").color(theme::MUTED));
        ui.add_space(4.0);
        if self.journal.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.label(RichText::new("Aucun changement appliqué").font(bold(18.0)).color(theme::MUTED));
            });
            return;
        }
        let admin = self.is_admin();
        let idle = self.task.is_none();
        let all_allowed = admin || !self.journal.iter().any(entry_needs_admin);
        if ui
            .add_enabled(idle && all_allowed, ghost_button("Tout annuler (du plus récent au plus ancien)"))
            .on_disabled_hover_text("Relance l’application en administrateur.")
            .clicked()
        {
            self.undo(ctx, (0..self.journal.len()).collect());
        }
        ui.add_space(4.0);
        let mut chosen = None;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (index, entry) in self.journal.iter().enumerate().rev() {
                card(ui, theme::VIOLET, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&entry.title).font(bold(15.5)));
                        pill(ui, &entry.applied_at, theme::MUTED);
                        if let Some(r) = &entry.restart {
                            pill(ui, r, theme::MUTED);
                        }
                    });
                    let detail = match &entry.undo {
                        Undo::Registry(changes) => changes
                            .iter()
                            .map(|c| format!("{}\\{}\\{} : {} -> {}", c.hive.name(), c.path, c.name, show(&c.before), show(&c.after)))
                            .collect::<Vec<_>>()
                            .join("\n"),
                        Undo::Power(change) => format!("{} -> {}", power::label(change.before), power::label(change.target)),
                        Undo::Dns(change) => {
                            let list = |v: &Vec<String>| if v.is_empty() { "automatique (DHCP)".to_string() } else { v.join(", ") };
                            format!("{} : DNS {} -> {}", change.adapter, list(&change.before), list(&change.after))
                        }
                    };
                    inset(ui, &detail);
                    if ui
                        .add_enabled(idle && (admin || !entry_needs_admin(entry)), ghost_button("Annuler ce changement"))
                        .on_disabled_hover_text("Relance l’application en administrateur.")
                        .clicked()
                    {
                        chosen = Some(index);
                    }
                });
                ui.add_space(4.0);
            }
        });
        if let Some(index) = chosen {
            self.undo(ctx, vec![index]);
        }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        if !self.confirm {
            return;
        }
        let tex = self.gradient.id();
        let chosen = self.chosen();
        let high = chosen.iter().any(|c| c.risk == Level::High);
        let irreversible: Vec<&str> = chosen.iter().filter(|c| !c.reversible()).map(|c| c.title.as_str()).collect();
        let restarts: BTreeSet<&str> = chosen.iter().filter_map(|c| c.restart).collect();
        let mut decision = None;
        let modal = egui::Modal::new(egui::Id::new("confirm"))
            .backdrop_color(Color32::from_black_alpha(170))
            .frame(
                Frame::new()
                    .fill(theme::CARD)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(20)
                    .inner_margin(Margin::same(24))
                    .shadow(ctx.style().visuals.window_shadow),
            )
            .show(ctx, |ui| {
                ui.set_width(600.0);
                ui.label(RichText::new("Confirmer les changements").font(bold(20.0)));
                ui.label(RichText::new(format!("{} changement(s) vont être appliqués :", chosen.len())).color(theme::MUTED));
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for c in &chosen {
                        ui.horizontal(|ui| {
                            ui.label(c.module.icon());
                            pill(ui, format!("Risque {}", c.risk.label().to_lowercase()), risk_color(c.risk));
                            ui.add(egui::Label::new(&c.title).wrap());
                        });
                    }
                });
                ui.add_space(4.0);
                if !irreversible.is_empty() {
                    theme::toast(
                        ui,
                        false,
                        &format!("Irréversible — ces fichiers seront supprimés définitivement : {}.", irreversible.join(", ")),
                    );
                }
                if high {
                    theme::toast(ui, false, "La sélection contient au moins un changement à risque élevé. Relis sa description.");
                }
                if !restarts.is_empty() {
                    ui.label(format!("Prise d’effet : {}.", restarts.into_iter().collect::<Vec<_>>().join(", ")));
                }
                ui.label(RichText::new("Conseil : crée d’abord un point de restauration. Les réglages restent réversibles depuis le Journal.").color(theme::MUTED));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, tex, "Appliquer", true).clicked() {
                        decision = Some(true);
                    }
                    if ui.add(ghost_button("Annuler")).clicked() {
                        decision = Some(false);
                    }
                });
            });
        if decision.is_none() && modal.should_close() {
            decision = Some(false);
        }
        match decision {
            Some(true) => {
                self.confirm = false;
                self.apply_selected(ctx);
            }
            Some(false) => self.confirm = false,
            None => {}
        }
    }
}

impl eframe::App for Auditor {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.finish_task(ctx);
        self.finish_update(ctx);
        if self.task.is_some() && ctx.input(|i| i.viewport().close_requested()) {
            // A running measurement stops within a second; the window can then be closed.
            self.cancel.store(true, Ordering::Relaxed);
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let bar = Frame::new()
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .inner_margin(Margin::symmetric(24, 14));
        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(250.0)
            .frame(bar.inner_margin(Margin::symmetric(14, 16)))
            .show(ctx, |ui| self.sidebar(ui));
        egui::TopBottomPanel::top("header").frame(bar).show(ctx, |ui| self.header(ui, ctx));
        if !matches!(self.view, View::Inventory | View::Journal) || !self.selected.is_empty() {
            egui::TopBottomPanel::bottom("apply").frame(bar).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let n = self.chosen().len();
                    ui.label(RichText::new(n.to_string()).font(bold(20.0)).color(theme::VIOLET));
                    ui.label(RichText::new("changement(s) sélectionné(s), tous modules confondus").color(theme::MUTED));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        let enabled = self.task.is_none() && !self.confirm && n > 0;
                        if primary_button(ui, self.gradient.id(), "Appliquer la sélection", enabled).clicked() {
                            self.confirm = true;
                        }
                    });
                });
            });
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(theme::BG).inner_margin(Margin::symmetric(24, 16)))
            .show(ctx, |ui| match self.view {
                View::Overview => self.overview(ui),
                View::Module(module) => self.module_view(ui, module),
                View::Inventory => self.inventory_view(ui),
                View::Journal => self.journal_view(ui, ctx),
            });
        self.confirm_window(ctx);
    }
}

const LOGO_PNG: &[u8] = include_bytes!("../assets/atlas-256.png");

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Schennky Atlas")
        .with_inner_size([1280.0, 880.0])
        .with_min_inner_size([980.0, 600.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(LOGO_PNG) {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "Schennky Atlas",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| {
            let gradient = theme::install(&cc.egui_ctx);
            Ok(Box::new(Auditor::new(&cc.egui_ctx, gradient)))
        }),
    )
}
