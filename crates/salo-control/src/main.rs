use salo_control::system;
mod theme;

use chrono::{Local, TimeZone};
use eframe::egui::{self, RichText, ScrollArea, Vec2};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use system::{
    collect_snapshot, fetch_backups_local, fetch_logs, format_bytes, format_duration, needs_update,
    open_url, parse_backups_output, pick_bundle_file, run_admin_action, run_db_check, BackupEntry,
    CpuSampler, DbCheckReport, HostSnapshot, ServiceState, TailscaleMode,
};
use theme::{Palette, ThemeMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Dashboard,
    Network,
    Logs,
    Backups,
    Database,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QrTarget {
    Tailscale,
    Lan,
    Localhost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefreshKind {
    Snapshot,
    WithBackups,
    WithLogs,
}

enum WorkerRequest {
    RunAdmin {
        label: String,
        args: Vec<String>,
        refresh: RefreshKind,
    },
    FetchLogs {
        lines: usize,
        use_admin: bool,
    },
    FetchBackups {
        db_path: String,
        use_admin: bool,
    },
    DbCheck {
        db_path: String,
    },
}

enum WorkerEvent {
    ActionFinished {
        label: String,
        result: Result<String, String>,
        refresh: RefreshKind,
    },
    LogsLoaded {
        lines: Vec<String>,
        permission_denied: bool,
        error: Option<String>,
    },
    BackupsLoaded {
        entries: Vec<BackupEntry>,
        permission_denied: bool,
        error: Option<String>,
    },
    DbCheckDone(Result<DbCheckReport, String>),
}

struct ToastBanner {
    is_error: bool,
    message: String,
    action_url: Option<String>,
}

enum ConfirmDialog {
    RestoreBackup(String),
    FactoryReset { confirm_input: String },
}

struct SaloControlApp {
    tab: Tab,
    theme_mode: ThemeMode,
    snap: HostSnapshot,
    cpu_history: VecDeque<f32>,
    last_snapshot_at: Option<Instant>,

    snap_rx: Receiver<HostSnapshot>,
    poll_wake_tx: Sender<()>,
    worker_tx: Sender<WorkerRequest>,
    worker_rx: Receiver<WorkerEvent>,

    busy_label: Option<String>,
    toast: Option<ToastBanner>,
    confirm_dialog: Option<ConfirmDialog>,

    qr_target: QrTarget,

    log_lines: Vec<String>,
    log_filter: String,
    log_count: usize,
    log_auto_refresh: bool,
    log_perm_denied: bool,
    last_log_poll: Instant,

    backups: Vec<BackupEntry>,
    backups_perm_denied: bool,
    backups_loaded_once: bool,

    db_check_running: bool,
    db_report: Option<DbCheckReport>,

    bundle_path: String,
}

impl SaloControlApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let theme_mode = theme::load_saved_theme();
        let palette = theme::palette_for(theme_mode);
        theme::apply_salo_theme(&cc.egui_ctx, &palette);

        let mut initial_sampler = CpuSampler::default();
        let initial_snap = collect_snapshot(&mut initial_sampler);
        let initial_qr = if initial_snap.tailscale_dns.is_some()
            && initial_snap.tailscale_mode != TailscaleMode::LanOnly
        {
            QrTarget::Tailscale
        } else if initial_snap.lan_ip.is_some() {
            QrTarget::Lan
        } else {
            QrTarget::Localhost
        };

        let (snap_tx, snap_rx) = mpsc::channel();
        let (poll_wake_tx, poll_wake_rx) = mpsc::channel();
        let poller_ctx = cc.egui_ctx.clone();
        thread::spawn(move || {
            let mut sampler = initial_sampler;
            while let Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) =
                poll_wake_rx.recv_timeout(Duration::from_millis(2500))
            {
                let snap = collect_snapshot(&mut sampler);
                if snap_tx.send(snap).is_err() {
                    break;
                }
                poller_ctx.request_repaint();
            }
        });

        let (worker_tx, worker_req_rx) = mpsc::channel::<WorkerRequest>();
        let (worker_ev_tx, worker_rx) = mpsc::channel::<WorkerEvent>();
        let worker_ctx = cc.egui_ctx.clone();
        thread::spawn(move || {
            while let Ok(req) = worker_req_rx.recv() {
                let ev = match req {
                    WorkerRequest::RunAdmin {
                        label,
                        args,
                        refresh,
                    } => {
                        let result = run_admin_action(&args);
                        WorkerEvent::ActionFinished {
                            label,
                            result,
                            refresh,
                        }
                    }
                    WorkerRequest::FetchLogs { lines, use_admin } => {
                        let res = fetch_logs(lines, use_admin);
                        WorkerEvent::LogsLoaded {
                            lines: res.lines,
                            permission_denied: res.permission_denied,
                            error: res.error,
                        }
                    }
                    WorkerRequest::FetchBackups { db_path, use_admin } => {
                        if use_admin {
                            match run_admin_action(&["list-backups".to_string()]) {
                                Ok(raw) => WorkerEvent::BackupsLoaded {
                                    entries: parse_backups_output(&raw),
                                    permission_denied: false,
                                    error: None,
                                },
                                Err(err) => WorkerEvent::BackupsLoaded {
                                    entries: Vec::new(),
                                    permission_denied: false,
                                    error: Some(err),
                                },
                            }
                        } else {
                            match fetch_backups_local(&db_path) {
                                Ok(entries) => WorkerEvent::BackupsLoaded {
                                    entries,
                                    permission_denied: false,
                                    error: None,
                                },
                                Err(perm) => WorkerEvent::BackupsLoaded {
                                    entries: Vec::new(),
                                    permission_denied: perm,
                                    error: None,
                                },
                            }
                        }
                    }
                    WorkerRequest::DbCheck { db_path } => {
                        WorkerEvent::DbCheckDone(run_db_check(&db_path))
                    }
                };
                if worker_ev_tx.send(ev).is_err() {
                    break;
                }
                worker_ctx.request_repaint();
            }
        });

        let app = Self {
            tab: Tab::Dashboard,
            theme_mode,
            snap: initial_snap,
            cpu_history: VecDeque::from([0.0; 2]),
            last_snapshot_at: Some(Instant::now()),
            snap_rx,
            poll_wake_tx,
            worker_tx,
            worker_rx,
            busy_label: None,
            toast: None,
            confirm_dialog: None,
            qr_target: initial_qr,
            log_lines: Vec::new(),
            log_filter: String::new(),
            log_count: 250,
            log_auto_refresh: true,
            log_perm_denied: false,
            last_log_poll: Instant::now() - Duration::from_secs(10),
            backups: Vec::new(),
            backups_perm_denied: false,
            backups_loaded_once: false,
            db_check_running: false,
            db_report: None,
            bundle_path: detect_default_bundle_path(),
        };
        app.request_logs(false);
        app.request_backups(false);
        app
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.theme_mode = self.theme_mode.toggle();
        theme::save_theme(self.theme_mode);
        let p = theme::palette_for(self.theme_mode);
        theme::apply_salo_theme(ctx, &p);
    }

    fn trigger_admin(&mut self, label: &str, args: Vec<String>, refresh: RefreshKind) {
        if self.busy_label.is_some() {
            return;
        }
        self.busy_label = Some(label.to_string());
        self.toast = None;
        let _ = self.worker_tx.send(WorkerRequest::RunAdmin {
            label: label.to_string(),
            args,
            refresh,
        });
    }

    fn request_logs(&self, use_admin: bool) {
        let _ = self.worker_tx.send(WorkerRequest::FetchLogs {
            lines: self.log_count,
            use_admin,
        });
    }

    fn request_backups(&self, use_admin: bool) {
        let _ = self.worker_tx.send(WorkerRequest::FetchBackups {
            db_path: self.snap.db_path.clone(),
            use_admin,
        });
    }

    /// Starts a database check. Only the "Check now" button calls this: a check through
    /// salo-admin asks for a password, so it never runs on its own.
    fn request_db_check(&mut self) {
        if self.db_check_running {
            return;
        }
        self.db_check_running = true;
        let _ = self.worker_tx.send(WorkerRequest::DbCheck {
            db_path: self.snap.db_path.clone(),
        });
    }

    fn poll_channels(&mut self) {
        while let Ok(new_snap) = self.snap_rx.try_recv() {
            self.cpu_history.push_back(new_snap.cpu_percent);
            while self.cpu_history.len() > 40 {
                self.cpu_history.pop_front();
            }
            self.snap = new_snap;
            self.last_snapshot_at = Some(Instant::now());
        }

        while let Ok(ev) = self.worker_rx.try_recv() {
            match ev {
                WorkerEvent::ActionFinished {
                    label,
                    result,
                    refresh,
                } => {
                    self.busy_label = None;
                    match result {
                        Ok(output) => {
                            let url = extract_first_https_url(&output);
                            let msg = if output.is_empty() {
                                format!("{label} succeeded.")
                            } else {
                                output
                            };
                            self.toast = Some(ToastBanner {
                                is_error: false,
                                message: msg,
                                action_url: url,
                            });
                            let _ = self.poll_wake_tx.send(());
                            match refresh {
                                RefreshKind::Snapshot => {}
                                RefreshKind::WithBackups => self.request_backups(false),
                                RefreshKind::WithLogs => self.request_logs(false),
                            }
                        }
                        Err(err) => {
                            self.toast = Some(ToastBanner {
                                is_error: true,
                                message: format!("{label} failed: {err}"),
                                action_url: extract_first_https_url(&err),
                            });
                        }
                    }
                }
                WorkerEvent::LogsLoaded {
                    lines,
                    permission_denied,
                    error,
                } => {
                    if !lines.is_empty() || !permission_denied {
                        self.log_lines = lines;
                    }
                    self.log_perm_denied = permission_denied;
                    if let Some(err) = error {
                        if !permission_denied {
                            self.toast = Some(ToastBanner {
                                is_error: true,
                                message: format!("Log load failed: {err}"),
                                action_url: None,
                            });
                        }
                    }
                }
                WorkerEvent::BackupsLoaded {
                    entries,
                    permission_denied,
                    error,
                } => {
                    self.backups_loaded_once = true;
                    self.backups_perm_denied = permission_denied;
                    if !permission_denied {
                        self.backups = entries;
                    }
                    if let Some(err) = error {
                        self.toast = Some(ToastBanner {
                            is_error: true,
                            message: format!("Backup scan failed: {err}"),
                            action_url: None,
                        });
                    }
                }
                WorkerEvent::DbCheckDone(result) => {
                    self.db_check_running = false;
                    match result {
                        Ok(report) => self.db_report = Some(report),
                        Err(err) => {
                            self.toast = Some(ToastBanner {
                                is_error: true,
                                message: format!("Database check failed: {err}"),
                                action_url: None,
                            });
                        }
                    }
                }
            }
        }
    }

    fn selected_qr_url(&self) -> String {
        match self.qr_target {
            QrTarget::Tailscale => self
                .snap
                .tailscale_dns
                .as_ref()
                .map(|d| format!("https://{d}"))
                .unwrap_or_else(|| self.lan_or_local_url()),
            QrTarget::Lan => self.lan_or_local_url(),
            QrTarget::Localhost => format!("http://127.0.0.1:{}", self.snap.port),
        }
    }

    fn lan_or_local_url(&self) -> String {
        if let Some(ip) = &self.snap.lan_ip {
            format!("http://{ip}:{}", self.snap.port)
        } else {
            format!("http://127.0.0.1:{}", self.snap.port)
        }
    }
}

impl eframe::App for SaloControlApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_channels();

        if self.tab == Tab::Logs
            && self.log_auto_refresh
            && !self.log_perm_denied
            && self.last_log_poll.elapsed() >= Duration::from_secs(3)
        {
            self.last_log_poll = Instant::now();
            self.request_logs(false);
        }

        let dropped: Vec<String> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.as_ref().map(|p| p.display().to_string()))
                .collect()
        });
        if let Some(path) = dropped.into_iter().find(|p| p.ends_with(".tar.gz")) {
            self.bundle_path = path;
            self.tab = Tab::Backups;
        }

        let p = theme::palette_for(self.theme_mode);

        self.render_sidebar(ctx, &p);
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.bg_canvas).inner_margin(20.0))
            .show(ctx, |ui| {
                self.render_header(ui, &p);
                self.render_banners(ui, &p);
                ui.add_space(6.0);

                match self.tab {
                    Tab::Dashboard => self.render_dashboard(ui, ctx, &p),
                    Tab::Network => self.render_network(ui, ctx, &p),
                    Tab::Logs => self.render_logs(ui, ctx, &p),
                    Tab::Backups => self.render_backups(ui, &p),
                    Tab::Database => self.render_database(ui, &p),
                }
            });

        self.render_confirm_modal(ctx, &p);

        if self.busy_label.is_some() || self.db_check_running {
            ctx.request_repaint_after(Duration::from_millis(150));
        } else if self.tab == Tab::Logs && self.log_auto_refresh {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}

impl SaloControlApp {
    fn render_sidebar(&mut self, ctx: &egui::Context, p: &Palette) {
        let mut switch_theme = false;

        egui::SidePanel::left("salo_sidebar")
            .resizable(false)
            .exact_width(220.0)
            .frame(
                egui::Frame::none()
                    .fill(p.bg_sidebar)
                    .stroke(egui::Stroke::new(1.0_f32, p.border_subtle))
                    .inner_margin(16.0),
            )
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("SALO SERVER")
                        .color(p.accent)
                        .strong()
                        .size(18.0),
                );
                ui.label(
                    RichText::new("Control Center")
                        .color(p.text_muted)
                        .size(12.5),
                );
                ui.add_space(16.0);

                let nav_items = [
                    (Tab::Dashboard, "Dashboard", "Power, telemetry & URLs"),
                    (Tab::Network, "Network & Tailscale", "Exposure & phone QR"),
                    (Tab::Logs, "Live Logs", "Systemd service journal"),
                    (
                        Tab::Backups,
                        "Backups & Updates",
                        "Snapshots, restore & reset",
                    ),
                    (Tab::Database, "Database", "Health, migrations & integrity"),
                ];

                for (tab, title, sub) in nav_items {
                    let selected = self.tab == tab;
                    let fill = if selected {
                        p.accent_soft
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let stroke = if selected {
                        egui::Stroke::new(1.0_f32, p.accent)
                    } else {
                        egui::Stroke::NONE
                    };

                    let resp = egui::Frame::none()
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::symmetric(10.0, 9.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let title_color = if selected { p.accent } else { p.text_primary };
                            ui.label(RichText::new(title).color(title_color).strong().size(13.5));
                            ui.label(RichText::new(sub).color(p.text_muted).size(11.0));
                        })
                        .response
                        .interact(egui::Sense::click());

                    if resp.clicked() {
                        self.tab = tab;
                        if tab == Tab::Backups && !self.backups_loaded_once {
                            self.request_backups(false);
                        }
                    }
                    ui.add_space(4.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.label(
                        RichText::new(format!("{} · {}", self.snap.hostname, self.snap.host_arch))
                            .color(p.text_muted)
                            .size(11.5),
                    );
                    let helper_color = if self.snap.salo_admin_installed {
                        p.green
                    } else {
                        p.amber
                    };
                    let helper_text = if self.snap.salo_admin_installed {
                        "Admin helper ready (pkexec)"
                    } else {
                        "Preview mode (run install.sh)"
                    };
                    ui.label(RichText::new(helper_text).color(helper_color).size(11.0));
                    ui.add_space(6.0);

                    let btn_label = format!("Theme: {}  ⇄", self.theme_mode.label());
                    if ui
                        .add_sized([ui.available_width(), 30.0], egui::Button::new(btn_label))
                        .clicked()
                    {
                        switch_theme = true;
                    }
                });
            });

        if switch_theme {
            self.toggle_theme(ctx);
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.horizontal(|ui| {
            let title = match self.tab {
                Tab::Dashboard => "Server Dashboard",
                Tab::Network => "Network & Tailscale",
                Tab::Logs => "Live Server Logs",
                Tab::Backups => "Backups, Updates & Reset",
                Tab::Database => "Database Health",
            };
            ui.label(
                RichText::new(title)
                    .size(22.0)
                    .strong()
                    .color(p.text_primary),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Refresh").clicked() {
                    let _ = self.poll_wake_tx.send(());
                    if self.tab == Tab::Logs {
                        self.request_logs(false);
                    } else if self.tab == Tab::Backups {
                        self.request_backups(false);
                    }
                }

                let (api_text, api_color) = if self.snap.api_healthy {
                    match self.snap.api_has_users {
                        Some(false) => ("API OK · Factory Fresh (0 accounts)", p.accent),
                        Some(true) | None => ("API Healthy", p.green),
                    }
                } else if self.snap.service_state == ServiceState::Running {
                    ("Service Starting...", p.amber)
                } else {
                    ("API Offline", p.text_muted)
                };
                theme::status_pill(ui, api_text, api_color, p.is_dark);

                let svc_color = match self.snap.service_state {
                    ServiceState::Running => p.green,
                    ServiceState::Stopped => p.amber,
                    ServiceState::Failed => p.rose,
                    ServiceState::NotInstalled => p.text_muted,
                };
                theme::status_pill(ui, self.snap.service_state.label(), svc_color, p.is_dark);
            });
        });
        ui.add_space(4.0);
    }

    fn render_banners(&mut self, ui: &mut egui::Ui, p: &Palette) {
        if let Some(label) = &self.busy_label {
            egui::Frame::none()
                .fill(p.busy_fill)
                .stroke(egui::Stroke::new(1.0_f32, p.accent))
                .rounding(egui::Rounding::same(8.0))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!(
                                "Running: {label} (approve admin prompt if shown)..."
                            ))
                            .color(p.text_primary)
                            .strong(),
                        );
                    });
                });
            ui.add_space(6.0);
        }

        let mut dismiss_toast = false;
        let mut copy_url: Option<String> = None;
        let mut visit_url: Option<String> = None;

        if let Some(toast) = &self.toast {
            let (fill, stroke, text_col) = if toast.is_error {
                (p.toast_err_fill, p.rose, p.rose)
            } else {
                (p.toast_ok_fill, p.green, p.green)
            };
            egui::Frame::none()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0_f32, stroke))
                .rounding(egui::Rounding::same(8.0))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&toast.message).color(text_col));
                        if let Some(url) = &toast.action_url {
                            if ui.button("Open Approval Link").clicked() {
                                visit_url = Some(url.clone());
                            }
                            if ui.button("Copy Link").clicked() {
                                copy_url = Some(url.clone());
                            }
                        }
                        if ui.button("Dismiss").clicked() {
                            dismiss_toast = true;
                        }
                    });
                });
            ui.add_space(6.0);
        }

        if let Some(url) = visit_url {
            open_url(&url);
        }
        if let Some(url) = copy_url {
            ui.ctx().copy_text(url);
        }
        if dismiss_toast {
            self.toast = None;
        }
    }

    fn render_dashboard(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Palette) {
        ScrollArea::vertical().show(ui, |ui| {
            // 1. Server Power Card
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Salo Server Service (salo.service)")
                                .strong()
                                .size(16.0)
                                .color(p.text_primary),
                        );
                        let meta = if self.snap.service_installed {
                            format!(
                                "PID: {}  ·  Memory: {}  ·  Uptime: {}  ·  Bind: {}:{}  ·  DB: {}",
                                self.snap
                                    .main_pid
                                    .map(|pid| pid.to_string())
                                    .unwrap_or_else(|| "—".into()),
                                self.snap
                                    .server_rss_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "—".into()),
                                self.snap
                                    .uptime_secs
                                    .map(format_duration)
                                    .unwrap_or_else(|| "—".into()),
                                self.snap.host_bind,
                                self.snap.port,
                                self.snap
                                    .db_size_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "not created yet".into())
                            )
                        } else {
                            "Dedicated systemd service is not installed on this machine yet. Run install.sh (option 1) first."
                                .to_string()
                        };
                        ui.label(RichText::new(meta).color(p.text_muted).size(12.5));
                    });
                });

                ui.add_space(10.0);
                let busy = self.busy_label.is_some();
                let installed = self.snap.service_installed && self.snap.salo_admin_installed;

                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(
                        installed && !busy && self.snap.service_state != ServiceState::Running,
                        |ui| {
                            if ui
                                .button(RichText::new("Start Server").color(p.green).strong())
                                .clicked()
                            {
                                self.trigger_admin(
                                    "Start Salo Server",
                                    vec!["start".into()],
                                    RefreshKind::WithLogs,
                                );
                            }
                        },
                    );
                    ui.add_enabled_ui(
                        installed && !busy && self.snap.service_state == ServiceState::Running,
                        |ui| {
                            if ui
                                .button(RichText::new("Stop Server").color(p.rose).strong())
                                .clicked()
                            {
                                self.trigger_admin(
                                    "Stop Salo Server",
                                    vec!["stop".into()],
                                    RefreshKind::WithLogs,
                                );
                            }
                        },
                    );
                    ui.add_enabled_ui(installed && !busy, |ui| {
                        if ui
                            .button(RichText::new("Restart Server").color(p.accent).strong())
                            .clicked()
                        {
                            self.trigger_admin(
                                "Restart Salo Server",
                                vec!["restart".into()],
                                RefreshKind::WithLogs,
                            );
                        }
                    });

                    ui.separator();

                    let mut boot = self.snap.boot_enabled;
                    ui.add_enabled_ui(installed && !busy, |ui| {
                        if ui.checkbox(&mut boot, "Auto-start on boot").changed() {
                            let cmd = if boot { "enable-boot" } else { "disable-boot" };
                            let label = if boot {
                                "Enable Auto-Start"
                            } else {
                                "Disable Auto-Start"
                            };
                            self.trigger_admin(label, vec![cmd.into()], RefreshKind::Snapshot);
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // 2. Hardware Telemetry 2x2 Grid
            ui.columns(2, |cols| {
                theme::card_frame(p).show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("CPU Usage").color(p.text_muted).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{:.1}%", self.snap.cpu_percent))
                                    .color(p.accent)
                                    .strong()
                                    .size(16.0),
                            );
                        });
                    });
                    theme::sparkline(ui, &self.cpu_history, p.accent, p);
                });

                theme::card_frame(p).show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    let frac = if self.snap.mem_total_bytes > 0 {
                        self.snap.mem_used_bytes as f32 / self.snap.mem_total_bytes as f32
                    } else {
                        0.0
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("System RAM").color(p.text_muted).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} / {}",
                                    format_bytes(self.snap.mem_used_bytes),
                                    format_bytes(self.snap.mem_total_bytes)
                                ))
                                .color(p.green)
                                .strong(),
                            );
                        });
                    });
                    ui.add_space(8.0);
                    theme::metric_bar(ui, frac, p.green, p);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{:.0}% used", frac * 100.0))
                            .color(p.text_muted)
                            .size(12.0),
                    );
                });
            });

            ui.add_space(10.0);

            ui.columns(2, |cols| {
                theme::card_frame(p).show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    let frac = if self.snap.disk_total_bytes > 0 {
                        self.snap.disk_used_bytes as f32 / self.snap.disk_total_bytes as f32
                    } else {
                        0.0
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Storage (Data Partition)")
                                .color(p.text_muted)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} / {}",
                                    format_bytes(self.snap.disk_used_bytes),
                                    format_bytes(self.snap.disk_total_bytes)
                                ))
                                .color(p.purple)
                                .strong(),
                            );
                        });
                    });
                    ui.add_space(8.0);
                    theme::metric_bar(ui, frac, p.purple, p);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("DB path: {}", self.snap.db_path))
                            .color(p.text_muted)
                            .size(12.0),
                    );
                });

                theme::card_frame(p).show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("CPU / SoC Temperature")
                            .color(p.text_muted)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    match self.snap.temp_celsius {
                        Some(temp) => {
                            let temp_col = if temp >= 80.0 {
                                p.rose
                            } else if temp >= 65.0 {
                                p.amber
                            } else {
                                p.green
                            };
                            ui.label(
                                RichText::new(format!("{temp:.1} °C"))
                                    .color(temp_col)
                                    .strong()
                                    .size(22.0),
                            );
                            theme::metric_bar(ui, (temp / 100.0).clamp(0.0, 1.0), temp_col, p);
                        }
                        None => {
                            ui.label(
                                RichText::new("Sensor unavailable")
                                    .color(p.text_muted)
                                    .size(15.0),
                            );
                        }
                    }
                });
            });

            ui.add_space(12.0);

            // 3. Quick Access URLs
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Quick Access Links")
                        .strong()
                        .size(15.0)
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                let mut links = vec![(
                    "Localhost (This Machine)".to_string(),
                    format!("http://127.0.0.1:{}", self.snap.port),
                )];
                if self.snap.host_bind == "0.0.0.0" {
                    if let Some(ip) = &self.snap.lan_ip {
                        links.push((
                            "Home Wi-Fi (LAN)".to_string(),
                            format!("http://{ip}:{}", self.snap.port),
                        ));
                    }
                }
                if let Some(dns) = &self.snap.tailscale_dns {
                    if self.snap.tailscale_mode != TailscaleMode::LanOnly {
                        links.push((
                            format!("Tailscale ({})", self.snap.tailscale_mode.label()),
                            format!("https://{dns}"),
                        ));
                    }
                }

                for (label, url) in links {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{label}:")).color(p.text_muted));
                        ui.label(RichText::new(&url).color(p.accent).monospace());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Open").clicked() {
                                open_url(&url);
                            }
                            if ui.button("Copy").clicked() {
                                ctx.copy_text(url.clone());
                            }
                        });
                    });
                }
            });
        });
    }

    fn render_network(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Palette) {
        ScrollArea::vertical().show(ui, |ui| {
            // 1. Tailscale Connection Card
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Tailscale Network")
                            .strong()
                            .size(16.0)
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let ts_col = match self.snap.tailscale_state.as_str() {
                            "Running" => p.green,
                            "Stopped" => p.amber,
                            "NeedsLogin" => p.rose,
                            _ => p.text_muted,
                        };
                        theme::status_pill(ui, &self.snap.tailscale_state, ts_col, p.is_dark);
                    });
                });

                let details = if !self.snap.tailscale_installed {
                    "Tailscale CLI is not installed on this host. Install Tailscale if you want HTTPS remote access."
                        .to_string()
                } else {
                    format!(
                        "MagicDNS: {}   ·   Tailnet IP: {}   ·   Exposure: {}",
                        self.snap.tailscale_dns.as_deref().unwrap_or("—"),
                        self.snap.tailscale_ip.as_deref().unwrap_or("—"),
                        self.snap.tailscale_mode.label()
                    )
                };
                ui.label(RichText::new(details).color(p.text_muted).size(12.5));
                ui.add_space(10.0);

                let busy = self.busy_label.is_some();
                let can_ts =
                    self.snap.tailscale_installed && self.snap.salo_admin_installed && !busy;
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(can_ts && self.snap.tailscale_state != "Running", |ui| {
                        if ui
                            .button(RichText::new("Connect Tailscale").color(p.green).strong())
                            .clicked()
                        {
                            self.trigger_admin(
                                "Connect Tailscale",
                                vec!["tailscale-up".into()],
                                RefreshKind::Snapshot,
                            );
                        }
                    });
                    ui.add_enabled_ui(can_ts && self.snap.tailscale_state == "Running", |ui| {
                        if ui
                            .button(RichText::new("Disconnect Tailscale").color(p.amber).strong())
                            .clicked()
                        {
                            self.trigger_admin(
                                "Disconnect Tailscale",
                                vec!["tailscale-down".into()],
                                RefreshKind::Snapshot,
                            );
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // 2. Exposure Mode Selector (3 Cards)
            ui.label(
                RichText::new("Server Exposure Mode")
                    .strong()
                    .size(15.0)
                    .color(p.text_primary),
            );
            ui.add_space(6.0);

            let busy = self.busy_label.is_some();
            let can_mode =
                self.snap.tailscale_installed && self.snap.salo_admin_installed && !busy;

            ui.columns(3, |cols| {
                let modes = [
                    (
                        TailscaleMode::LanOnly,
                        "lan",
                        "LAN Only",
                        "Clears Tailscale Serve & Funnel rules. Accessible only on your local machine and Home Wi-Fi.",
                        p.text_muted,
                    ),
                    (
                        TailscaleMode::Serve,
                        "serve",
                        "Private Tailnet",
                        "HTTPS only for devices signed into your Tailscale account. Hidden from the public internet.",
                        p.accent,
                    ),
                    (
                        TailscaleMode::Funnel,
                        "funnel",
                        "Public Family Link",
                        "HTTPS reachable by family phones with invite codes — no Tailscale app needed on their phones.",
                        p.green,
                    ),
                ];

                for (idx, (mode, arg, title, desc, accent)) in modes.into_iter().enumerate() {
                    let active = self.snap.tailscale_mode == mode;
                    let mut frame = theme::card_frame(p);
                    if active {
                        frame = frame.stroke(egui::Stroke::new(1.5_f32, accent));
                    }
                    frame.show(&mut cols[idx], |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title).strong().color(p.text_primary));
                            if active {
                                theme::status_pill(ui, "Active", accent, p.is_dark);
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new(desc).color(p.text_muted).size(12.0));
                        ui.add_space(10.0);
                        ui.add_enabled_ui(can_mode && !active, |ui| {
                            if ui.button("Apply Mode").clicked() {
                                self.trigger_admin(
                                    &format!("Switch to {title}"),
                                    vec!["tailscale-mode".into(), arg.into()],
                                    RefreshKind::Snapshot,
                                );
                            }
                        });
                    });
                }
            });

            ui.add_space(12.0);

            // 3. Phone QR Code Card
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Connect Salo Android App / Browser")
                        .strong()
                        .size(15.0)
                        .color(p.text_primary),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.qr_target,
                        QrTarget::Tailscale,
                        "Tailscale HTTPS",
                    );
                    ui.selectable_value(&mut self.qr_target, QrTarget::Lan, "Home Wi-Fi (LAN)");
                    ui.selectable_value(&mut self.qr_target, QrTarget::Localhost, "Localhost");
                });

                ui.add_space(10.0);
                let url = self.selected_qr_url();
                ui.horizontal(|ui| {
                    theme::draw_qr_code(ui, &url, 152.0, p);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Server Address:").color(p.text_muted));
                        ui.label(
                            RichText::new(&url)
                                .color(p.accent)
                                .monospace()
                                .size(14.0),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "Paste this link into the Salo Android APK (or open it in any browser) to sign in or register an account.",
                            )
                            .color(p.text_muted)
                            .size(12.0),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Copy URL").clicked() {
                                ctx.copy_text(url.clone());
                            }
                            if ui.button("Open in Browser").clicked() {
                                open_url(&url);
                            }
                        });
                    });
                });
            });
        });
    }

    fn render_logs(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: &Palette) {
        theme::card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if ui.button("Refresh Now").clicked() {
                    self.request_logs(false);
                }
                ui.checkbox(&mut self.log_auto_refresh, "Auto-refresh (3s)");
                ui.separator();
                ui.label(RichText::new("Lines:").color(p.text_muted));
                for count in [100_usize, 250, 500] {
                    if ui
                        .selectable_label(self.log_count == count, format!("{count}"))
                        .clicked()
                    {
                        self.log_count = count;
                        self.request_logs(false);
                    }
                }
                ui.separator();
                ui.label(RichText::new("Filter:").color(p.text_muted));
                ui.add(egui::TextEdit::singleline(&mut self.log_filter).desired_width(160.0));
                if ui.button("Copy").clicked() {
                    ctx.copy_text(self.log_lines.join("\n"));
                }
                if self.log_perm_denied
                    && self.snap.salo_admin_installed
                    && ui
                        .button(RichText::new("Load with Admin").color(p.amber).strong())
                        .clicked()
                {
                    self.request_logs(true);
                }
            });

            if self.log_perm_denied {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "System journal requires admin/systemd-journal permissions on this host. Click 'Load with Admin' above to view logs.",
                    )
                    .color(p.amber)
                    .size(12.0),
                );
            }

            ui.add_space(8.0);
            let needle = self.log_filter.trim().to_ascii_lowercase();
            let avail_h = (ui.available_height() - 8.0).max(220.0);

            egui::Frame::none()
                .fill(p.bg_input)
                .stroke(egui::Stroke::new(1.0_f32, p.border_subtle))
                .rounding(egui::Rounding::same(8.0))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(avail_h)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let mut shown = 0_usize;
                            for line in &self.log_lines {
                                if !needle.is_empty() && !line.to_ascii_lowercase().contains(&needle)
                                {
                                    continue;
                                }
                                shown += 1;
                                let color = if line.contains(" ERROR ") || line.contains("error") {
                                    p.rose
                                } else if line.contains(" WARN ") || line.contains("warn") {
                                    p.amber
                                } else {
                                    p.text_primary
                                };
                                ui.label(RichText::new(line).monospace().size(11.5).color(color));
                            }
                            if shown == 0 {
                                ui.label(
                                    RichText::new("No matching log lines yet.")
                                        .color(p.text_muted)
                                        .monospace(),
                                );
                            }
                        });
                });
        });
    }

    fn render_backups(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let busy = self.busy_label.is_some();
        let can_admin = self.snap.salo_admin_installed && !busy;

        ScrollArea::vertical().show(ui, |ui| {
            // 1. Backups Card
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("SQLite Snapshots & Backups")
                            .strong()
                            .size(16.0)
                            .color(p.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(can_admin, |ui| {
                            if ui
                                .button(RichText::new("Backup Now").color(p.green).strong())
                                .clicked()
                            {
                                self.trigger_admin(
                                    "Create Database Backup",
                                    vec!["backup".into()],
                                    RefreshKind::WithBackups,
                                );
                            }
                        });
                        if ui.button("Refresh List").clicked() {
                            self.request_backups(false);
                        }
                        if self.backups_perm_denied
                            && can_admin
                            && ui
                                .button(
                                    RichText::new("Load Backups (Admin)")
                                        .color(p.amber)
                                        .strong(),
                                )
                                .clicked()
                        {
                            self.request_backups(true);
                        }
                    });
                });

                if self.backups_perm_denied {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Your user cannot read /var/lib/salo/backups directly yet. Click 'Load Backups (Admin)' or log out and back in after adding yourself to group 'salo'.",
                        )
                        .color(p.amber)
                        .size(12.0),
                    );
                } else if self.backups.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "No backups found yet. Click 'Backup Now' to create a safe WAL snapshot.",
                        )
                        .color(p.text_muted),
                    );
                } else {
                    ui.add_space(8.0);
                    let mut restore_target: Option<String> = None;
                    for entry in &self.backups {
                        let date_str = Local
                            .timestamp_opt(entry.mtime_epoch, 0)
                            .single()
                            .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                            .unwrap_or_else(|| "—".to_string());

                        egui::Frame::none()
                            .fill(p.bg_input)
                            .stroke(egui::Stroke::new(1.0_f32, p.border_subtle))
                            .rounding(egui::Rounding::same(8.0))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&entry.name)
                                                .strong()
                                                .color(p.text_primary),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{}  ·  {}  ·  {}",
                                                entry.kind.label(),
                                                format_bytes(entry.size_bytes),
                                                date_str
                                            ))
                                            .color(p.text_muted)
                                            .size(12.0),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.add_enabled_ui(can_admin, |ui| {
                                                if ui.button("Restore").clicked() {
                                                    restore_target = Some(entry.name.clone());
                                                }
                                            });
                                        },
                                    );
                                });
                            });
                        ui.add_space(4.0);
                    }
                    if let Some(name) = restore_target {
                        self.confirm_dialog = Some(ConfirmDialog::RestoreBackup(name));
                    }
                }
            });

            ui.add_space(12.0);

            // 2. Update Server From Bundle Card
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Update Salo Server In-Place")
                        .strong()
                        .size(16.0)
                        .color(p.text_primary),
                );
                ui.label(
                    RichText::new(
                        "Select or drop a newer salo-server-bundle.tar.gz archive. Keeps all accounts, database, config, and Tailscale rules (and takes a safety backup first).",
                    )
                    .color(p.text_muted)
                    .size(12.5),
                );
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.bundle_path)
                            .hint_text("/path/to/salo-server-bundle.tar.gz")
                            .desired_width((ui.available_width() - 250.0).max(200.0)),
                    );
                    if ui.button("Browse...").clicked() {
                        if let Some(chosen) = pick_bundle_file() {
                            self.bundle_path = chosen;
                        }
                    }
                    let bundle_valid = !self.bundle_path.trim().is_empty()
                        && Path::new(self.bundle_path.trim()).is_file();
                    ui.add_enabled_ui(can_admin && bundle_valid, |ui| {
                        if ui
                            .button(RichText::new("Update Server Now").color(p.accent).strong())
                            .clicked()
                        {
                            let path = self.bundle_path.trim().to_string();
                            self.trigger_admin(
                                "Update Salo Server",
                                vec!["update".into(), path],
                                RefreshKind::WithBackups,
                            );
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // 3. Danger Zone: Factory Reset
            theme::danger_card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Danger Zone: Factory Reset")
                                .strong()
                                .size(15.5)
                                .color(p.rose),
                        );
                        ui.label(
                            RichText::new(
                                "Wipes all accounts, logs, nutrition history, quests, and JWT secrets back to 0 accounts (saves a safety backup first).",
                            )
                            .color(p.text_muted)
                            .size(12.5),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(can_admin, |ui| {
                            if ui
                                .button(RichText::new("Factory Reset...").color(p.rose).strong())
                                .clicked()
                            {
                                self.confirm_dialog = Some(ConfirmDialog::FactoryReset {
                                    confirm_input: String::new(),
                                });
                            }
                        });
                    });
                });
            });
        });
    }

    fn render_database(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let mut check_clicked = false;

        ScrollArea::vertical().show(ui, |ui| {
            // 1. Server Card: what the running server reports on /api/v1/health.
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Server")
                            .strong()
                            .size(16.0)
                            .color(p.text_primary),
                    );
                    if !self.snap.api_healthy {
                        theme::status_pill(ui, "Server not reachable", p.rose, p.is_dark);
                    } else if needs_update(self.snap.api_level) {
                        theme::status_pill(ui, "Needs update", p.amber, p.is_dark);
                    }
                });
                ui.add_space(6.0);
                let dash = || "—".to_string();
                ui.label(
                    RichText::new(format!(
                        "Version: {}  ·  API level: {}  ·  Schema version: {}",
                        self.snap.server_version.clone().unwrap_or_else(dash),
                        self.snap
                            .api_level
                            .map(|v| v.to_string())
                            .unwrap_or_else(dash),
                        self.snap
                            .schema_version
                            .map(|v| v.to_string())
                            .unwrap_or_else(dash),
                    ))
                    .color(p.text_muted)
                    .size(12.5),
                );
            });

            ui.add_space(12.0);

            // 2. Check Card: runs only when asked.
            theme::card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Database Check")
                                .strong()
                                .size(16.0)
                                .color(p.text_primary),
                        );
                        let last = match &self.db_report {
                            Some(report) => format!("Last checked: {}", report.checked_at_local()),
                            None => "Not checked yet".to_string(),
                        };
                        ui.label(RichText::new(last).color(p.text_muted).size(12.5));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if self.db_check_running {
                            "Checking…"
                        } else {
                            "Check now"
                        };
                        ui.add_enabled_ui(!self.db_check_running, |ui| {
                            if ui
                                .button(RichText::new(label).color(p.accent).strong())
                                .clicked()
                            {
                                check_clicked = true;
                            }
                        });
                    });
                });

                let Some(report) = &self.db_report else {
                    return;
                };

                // Integrity
                ui.add_space(10.0);
                ui.label(RichText::new("Integrity").strong().color(p.text_primary));
                if report.integrity_ok {
                    ui.label(RichText::new("OK").color(p.green).strong());
                } else {
                    for line in &report.integrity {
                        ui.label(RichText::new(line).color(p.rose).size(12.5));
                    }
                }

                // Migrations
                ui.add_space(10.0);
                ui.label(RichText::new("Migrations").strong().color(p.text_primary));
                ui.label(
                    RichText::new(format!(
                        "{} of {} applied  ·  schema version {} (this server bundles {})",
                        report.applied_bundled_count(),
                        report.migrations.bundled.len(),
                        report.schema_version,
                        report.bundled_version
                    ))
                    .color(p.text_muted),
                );
                let join = |v: &[i64]| {
                    v.iter()
                        .map(|&n| report.migration_label(n))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                if !report.migrations.pending.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "Pending: {} (applied when the server next starts)",
                            join(&report.migrations.pending)
                        ))
                        .color(p.amber),
                    );
                }
                if !report.migrations.failed.is_empty() {
                    ui.label(
                        RichText::new(format!("Failed: {}", join(&report.migrations.failed)))
                            .color(p.rose),
                    );
                }
                if !report.migrations.unknown.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "From a newer server: {}",
                            join(&report.migrations.unknown)
                        ))
                        .color(p.amber),
                    );
                }

                // Tables
                ui.add_space(10.0);
                ui.label(RichText::new("Tables").strong().color(p.text_primary));
                if !report.integrity_ok {
                    ui.label(
                        RichText::new("Row counts skipped (integrity check failed)")
                            .color(p.text_muted),
                    );
                } else {
                    egui::Grid::new("db_table_counts")
                        .num_columns(2)
                        .spacing([24.0, 4.0])
                        .striped(true)
                        .show(ui, |ui| {
                            for table in &report.tables {
                                ui.label(RichText::new(&table.name).color(p.text_primary));
                                ui.label(RichText::new(table.rows.to_string()).color(p.text_muted));
                                ui.end_row();
                            }
                        });
                }
            });
        });

        if check_clicked {
            self.request_db_check();
        }
    }

    fn render_confirm_modal(&mut self, ctx: &egui::Context, p: &Palette) {
        let mut close = false;
        let mut pending_action: Option<(&str, Vec<String>, RefreshKind)> = None;

        if let Some(dialog) = &mut self.confirm_dialog {
            egui::Window::new("Confirm Action")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| match dialog {
                    ConfirmDialog::RestoreBackup(name) => {
                        ui.label(
                            RichText::new(format!("Restore backup '{name}'?"))
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "This will stop Salo, save a pre-restore safety backup of the current DB, restore the snapshot, and restart the server.",
                            )
                            .color(p.text_muted),
                        );
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui
                                .button(RichText::new("Restore Backup").color(p.amber).strong())
                                .clicked()
                            {
                                pending_action = Some((
                                    "Restore Backup",
                                    vec!["restore".into(), name.clone()],
                                    RefreshKind::WithBackups,
                                ));
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                    ConfirmDialog::FactoryReset { confirm_input } => {
                        ui.label(
                            RichText::new("Confirm Factory Reset (0 Accounts)")
                                .color(p.rose)
                                .strong()
                                .size(15.0),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Type RESET below to confirm wiping the active database back to factory-fresh state (a pre-reset backup will be kept).",
                            )
                            .color(p.text_muted),
                        );
                        ui.add_space(6.0);
                        ui.text_edit_singleline(confirm_input);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(confirm_input.trim() == "RESET", |ui| {
                                if ui
                                    .button(
                                        RichText::new("Wipe & Restart Fresh")
                                            .color(p.rose)
                                            .strong(),
                                    )
                                    .clicked()
                                {
                                    pending_action = Some((
                                        "Factory Reset",
                                        vec!["factory-reset".into()],
                                        RefreshKind::WithBackups,
                                    ));
                                    close = true;
                                }
                            });
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    }
                });
        }

        if close {
            self.confirm_dialog = None;
        }
        if let Some((label, args, refresh)) = pending_action {
            self.trigger_admin(label, args, refresh);
        }
    }
}

fn detect_default_bundle_path() -> String {
    let candidates = [
        "./salo-server-bundle.tar.gz",
        "../salo-server-bundle.tar.gz",
        "/home/rine/Projects/salo/salo-server-bundle.tar.gz",
    ];
    for c in candidates {
        if Path::new(c).is_file() {
            return c.to_string();
        }
    }
    String::new()
}

fn extract_first_https_url(text: &str) -> Option<String> {
    for tok in text.split_whitespace() {
        if tok.starts_with("https://") {
            return Some(tok.trim_end_matches(&['.', ',', ';', ')'][..]).to_string());
        }
    }
    None
}

fn main() -> eframe::Result<()> {
    let mut args = std::env::args().skip(1);
    if let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "Salo Server Control GUI v{}\n\nUsage:\n  salo-control [OPTIONS]\n\nOptions:\n  -h, --help       Show this help message\n  -V, --version    Print version",
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(());
            }
            "-V" | "--version" => {
                println!("salo-control {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => {}
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Salo Server Control")
            .with_inner_size([1060.0, 720.0])
            .with_min_inner_size([860.0, 580.0])
            .with_icon(Arc::new(theme::generate_window_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "Salo Server Control",
        options,
        Box::new(|cc| Ok(Box::new(SaloControlApp::new(cc)))),
    )
}
