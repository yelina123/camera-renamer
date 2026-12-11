//! 主窗口：左侧导航 + 七个页面 + 弹框 / 提示条。

mod pages;
mod theme;

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{Align, Color32, Layout, RichText, Rounding};

use ccr_core::camera::{scan_cameras, CameraInfo};
use ccr_core::importer::{collect_images, plan_names, Conflict, ReplaceReport, Report};
use ccr_core::naming::{sort_items, FileItem, Rule, SortKey};
use ccr_core::quick::{plan_quick, quick_message, QuickPlan};
use ccr_core::settings::{load as load_settings, OutMode, OutSettings, Settings};

use theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Files,
    Rules,
    Output,
    Replace,
    Ppt,
    Settings,
}

impl Page {
    fn nav(self) -> &'static str {
        match self {
            Page::Home => "主页",
            Page::Files => "重命名 · 文件",
            Page::Rules => "重命名 · 规则",
            Page::Output => "重命名 · 输出",
            Page::Replace => "批量替换",
            Page::Ppt => "PPT 导入",
            Page::Settings => "设置",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Page::Home => "把照片导进相机，不该是一件手工活",
            Page::Files => "拖文件或文件夹进来，自动排序、实时预览新名字",
            Page::Rules => "前缀、起止号、补零位数、固定后缀、强制扩展名",
            Page::Output => "复制到新目录 / 原地重命名 / 直接写进相机",
            Page::Replace => "保留旧文件名，只把内容换成新文件",
            Page::Ppt => "在 PowerPoint 里点「导入到相机」，或用这里单独导一个文件",
            Page::Settings => "设置会自动保存，下次打开还是上次的样子",
        }
    }
}

pub enum Msg {
    Progress(usize, usize),
    CopyDone(Report, String, bool),
    RenameDone(Report),
    ReplaceDone(ReplaceReport),
    Scanned(Vec<CameraInfo>),
    Daemon(ccr_service::Running),
    PptDone(Result<usize, String>),
    Toast(String, bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    QuickImport,
    RenameCopy,
    RenameCamera,
    RenameInPlace,
    Replace,
    None,
}

pub struct Dialog {
    pub title: String,
    pub body: String,
    pub yes: String,
    pub cancel: Option<String>,
    pub action: Action,
    pub danger: bool,
}

pub struct Toast {
    text: String,
    danger: bool,
    at: f64,
}

pub struct App {
    pub page: Page,

    // 重命名
    pub items: Vec<FileItem>,
    pub selected: Option<usize>,
    pub sort_choice: usize,
    pub rule: Rule,
    pub out: OutSettings,
    pub dir_text: String,
    pub previews: Vec<String>,

    // 批量替换
    pub old_items: Vec<FileItem>,
    pub new_items: Vec<FileItem>,
    pub old_sort: usize,
    pub new_sort: usize,
    pub sel_old: Option<usize>,
    pub sel_new: Option<usize>,
    pub backup: bool,
    pub backup_dir: String,

    // 环境
    pub cameras: Vec<CameraInfo>,
    pub scanning: bool,
    pub daemon: Option<ccr_service::Running>,
    pub settings: Settings,

    // 交互
    pub toast: Option<Toast>,
    pub dialog: Option<Dialog>,
    pub busy: bool,
    pub progress: Option<(usize, usize)>,
    pub quick: Option<QuickPlan>,
    pub ppt_path: Option<PathBuf>,
    pub ppt_engine: Option<String>,
    pub addin_note: Option<String>,

    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, preload: Option<Vec<PathBuf>>) -> Self {
        theme::install(&cc.egui_ctx);
        let settings = load_settings();
        let (tx, rx) = channel();
        let mut app = Self {
            page: Page::Home,
            items: Vec::new(),
            selected: None,
            sort_choice: 0,
            rule: settings.rename.clone(),
            out: settings.rename_out.clone(),
            dir_text: settings.rename_out.dir.clone(),
            previews: Vec::new(),
            old_items: Vec::new(),
            new_items: Vec::new(),
            old_sort: 0,
            new_sort: 0,
            sel_old: None,
            sel_new: None,
            backup: settings.replace.backup,
            backup_dir: settings.replace.backup_dir.clone(),
            cameras: Vec::new(),
            scanning: true,
            daemon: None,
            settings,
            toast: None,
            dialog: None,
            busy: false,
            progress: None,
            quick: None,
            ppt_path: None,
            ppt_engine: None,
            addin_note: None,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
        };

        app.scan_cameras();
        if app.settings.addin.enabled {
            app.start_daemon();
        }
        if let Some(paths) = preload {
            if !paths.is_empty() {
                app.preload(paths);
            }
        }
        app.recompute();
        app
    }

    // ------------------------------------------------------------------
    // 后台任务
    // ------------------------------------------------------------------

    pub fn scan_cameras(&mut self) {
        self.scanning = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let cams = scan_cameras(None);
            let _ = tx.send(Msg::Scanned(cams));
            ctx.request_repaint();
        });
    }

    pub fn start_daemon(&mut self) {
        if self.daemon.is_some() {
            return;
        }
        let cfg = ccr_service::Config {
            https_port: self.settings.addin.https_port,
            http_port: self.settings.addin.http_port,
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let running = ccr_service::start(cfg);
            let _ = tx.send(Msg::Daemon(running));
            ctx.request_repaint();
        });
    }

    fn preload(&mut self, paths: Vec<PathBuf>) {
        match plan_quick(&paths) {
            Ok(plan) => {
                let body = quick_message(&plan);
                self.dialog = Some(Dialog {
                    title: format!("导入到相机 · {}", plan.camera.root.display()),
                    body,
                    yes: format!("确认导入 {} 个", plan.items.len()),
                    cancel: Some("取消".into()),
                    action: Action::QuickImport,
                    danger: false,
                });
                self.quick = Some(plan);
            }
            Err(e) => {
                let (files, skipped) = collect_images(&paths);
                if files.is_empty() {
                    self.info("没有找到图片", e.message().to_string());
                    return;
                }
                let mut items: Vec<FileItem> = files.into_iter().map(FileItem::new).collect();
                sort_items(&mut items, SortKey::Name, true);
                self.items = items;
                self.page = Page::Files;
                self.recompute();
                let mut msg = e.message().to_string();
                msg.push_str(&format!(
                    "\n\n已把 {} 个文件加进列表{}，可以手工调规则再导入。",
                    self.items.len(),
                    if skipped > 0 {
                        format!("（跳过 {skipped} 个非图片）")
                    } else {
                        String::new()
                    }
                ));
                self.info("未检测到相机", msg);
            }
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, danger: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            danger,
            at: self.now(),
        });
    }

    pub fn info(&mut self, title: impl Into<String>, body: impl Into<String>) {
        self.dialog = Some(Dialog {
            title: title.into(),
            body: body.into(),
            yes: "知道了".into(),
            cancel: None,
            action: Action::None,
            danger: false,
        });
    }

    fn now(&self) -> f64 {
        self.ctx.input(|i| i.time)
    }

    pub fn recompute(&mut self) {
        self.previews = plan_names(&self.items, &self.rule);
    }

    fn handle_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Progress(done, total) => self.progress = Some((done, total)),
                Msg::CopyDone(rep, label, was_camera) => {
                    self.busy = false;
                    self.progress = None;
                    let danger = rep.failed > 0 || rep.aborted.is_some();
                    self.toast(format!("{} → {}", rep.summary(), label), danger);
                    if was_camera {
                        self.scan_cameras();
                    }
                }
                Msg::RenameDone(rep) => {
                    self.busy = false;
                    self.progress = None;
                    let danger = rep.failed > 0 || rep.aborted.is_some();
                    self.toast(rep.summary(), danger);
                    if rep.ok > 0 && self.out.mode() == OutMode::InPlace {
                        // 名字变了，列表跟着换
                        self.items = self
                            .items
                            .iter()
                            .enumerate()
                            .map(|(i, it)| {
                                let name = self.rule.name_at(i, &it.ext());
                                FileItem::new(it.parent().join(name))
                            })
                            .collect();
                        self.recompute();
                    }
                }
                Msg::ReplaceDone(rep) => {
                    self.busy = false;
                    self.progress = None;
                    let mut text = format!("替换成功 {} 个，失败 {} 个", rep.ok, rep.failed);
                    if let Some(b) = &rep.backup_dir {
                        text.push_str(&format!("，备份在 {}", b.display()));
                    }
                    self.toast(text, rep.failed > 0);
                }
                Msg::Scanned(cams) => {
                    self.cameras = cams;
                    self.scanning = false;
                }
                Msg::Daemon(running) => {
                    self.daemon = Some(running);
                }
                Msg::PptDone(Ok(n)) => {
                    self.busy = false;
                    self.progress = None;
                    self.toast(format!("已导入 {n} 页到相机"), false);
                    self.scan_cameras();
                }
                Msg::PptDone(Err(e)) => {
                    self.busy = false;
                    self.progress = None;
                    self.info("PPT 导入失败", e);
                }
                Msg::Toast(text, danger) => self.toast(text, danger),
            }
        }
        // 提示条 4 秒后自己消失
        if let Some(t) = &self.toast {
            let age = self.now() - t.at;
            if age > 4.0 {
                self.toast = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
        }
        if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }

    // ------------------------------------------------------------------
    // 动作
    // ------------------------------------------------------------------

    pub fn run_quick(&mut self) {
        let Some(plan) = self.quick.take() else {
            return;
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let label = plan.camera.target();
        self.busy = true;
        self.progress = Some((0, plan.items.len()));
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx2 = ctx.clone();
            let rep = ccr_core::importer::copy_into(
                &plan.items,
                &plan.names,
                &plan.camera.root,
                Conflict::Skip,
                &mut |d, t| {
                    let _ = tx2.send(Msg::Progress(d, t));
                    ctx2.request_repaint();
                },
            );
            let _ = tx.send(Msg::CopyDone(rep, label, true));
            ctx.request_repaint();
        });
    }

    pub fn run_rename(&mut self) {
        if self.items.is_empty() {
            self.toast("请先添加照片", true);
            return;
        }
        if let Err(e) = self.rule.check(self.items.len()) {
            self.toast(e, true);
            return;
        }
        match self.out.mode() {
            OutMode::Copy => {
                if self.dir_text.trim().is_empty() {
                    self.toast("请先选择输出目录", true);
                    return;
                }
                self.start_copy(
                    self.items.clone(),
                    PathBuf::from(self.dir_text.trim()),
                    false,
                );
            }
            OutMode::Camera => {
                let Some(cam) = self.cameras.first().cloned() else {
                    self.toast("未检测到相机：插卡后点「重新检测」", true);
                    return;
                };
                let names = plan_names(&self.items, &self.rule);
                let last = self.rule.last_number(self.items.len());
                let mut body = format!(
                    "将把 {} 个文件导入相机：\n{}\n\n首个：{}\n末个：{}\n同名处理：{}\n\n原文件不会被修改，只往相机里复制。",
                    self.items.len(),
                    cam.target(),
                    names.first().cloned().unwrap_or_default(),
                    names.last().cloned().unwrap_or_default(),
                    self.out.conflict_policy().label()
                );
                if self.rule.overflows(self.items.len()) {
                    body.push_str(&format!(
                        "\n\n⚠ 末尾编号 {last} 超出 {} 位，相机可能不认。",
                        self.rule.digits
                    ));
                }
                if ccr_core::importer::has_duplicates(&names) {
                    body.push_str("\n\n⚠ 生成的文件名有重复，请检查位数 / 起始号设置！");
                }
                self.dialog = Some(Dialog {
                    title: "导入到相机".into(),
                    body,
                    yes: "确认导入".into(),
                    cancel: Some("取消".into()),
                    action: Action::RenameCamera,
                    danger: false,
                });
            }
            OutMode::InPlace => {
                self.dialog = Some(Dialog {
                    title: "原地重命名".into(),
                    body: format!(
                        "将直接修改 {} 个文件的原文件名，不可撤销。\n\n继续？",
                        self.items.len()
                    ),
                    yes: "继续".into(),
                    cancel: Some("取消".into()),
                    action: Action::RenameInPlace,
                    danger: true,
                });
            }
        }
    }

    pub fn start_copy(&mut self, items: Vec<FileItem>, dest: PathBuf, to_camera: bool) {
        let names = plan_names(&items, &self.rule);
        let conflict = self.out.conflict_policy();
        let label = dest.to_string_lossy().to_string();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.busy = true;
        self.progress = Some((0, items.len()));
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx2 = ctx.clone();
            let rep =
                ccr_core::importer::copy_into(&items, &names, &dest, conflict, &mut |d, t| {
                    let _ = tx2.send(Msg::Progress(d, t));
                    ctx2.request_repaint();
                });
            let _ = tx.send(Msg::CopyDone(rep, label, to_camera));
            ctx.request_repaint();
        });
    }

    fn start_rename_in_place(&mut self) {
        let items = self.items.clone();
        let names = plan_names(&items, &self.rule);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.busy = true;
        self.progress = Some((0, items.len()));
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx2 = ctx.clone();
            let rep = ccr_core::importer::rename_in_place(&items, &names, &mut |d, t| {
                let _ = tx2.send(Msg::Progress(d, t));
                ctx2.request_repaint();
            });
            let _ = tx.send(Msg::RenameDone(rep));
            ctx.request_repaint();
        });
    }

    pub fn confirm_replace(&mut self) {
        if self.old_items.is_empty() {
            self.toast("请先添加旧文件", true);
            return;
        }
        if self.new_items.is_empty() {
            self.toast("请先添加新文件", true);
            return;
        }
        let pairs = self.old_items.len().min(self.new_items.len());
        let eo = self.old_items.len() - pairs;
        let en = self.new_items.len() - pairs;
        let mut body = format!("将替换 {pairs} 个文件。");
        if eo > 0 {
            body.push_str(&format!("\n{eo} 个旧文件没有对应新文件，保留不动。"));
        }
        if en > 0 {
            body.push_str(&format!("\n{en} 个新文件没有对应旧文件，会被忽略。"));
        }
        if !self.backup {
            body.push_str("\n\n⚠ 未开启备份，旧文件将被直接覆盖！");
        }
        self.dialog = Some(Dialog {
            title: "确认替换".into(),
            body,
            yes: "开始替换".into(),
            cancel: Some("取消".into()),
            action: Action::Replace,
            danger: !self.backup,
        });
    }

    fn run_replace(&mut self) {
        let old = self.old_items.clone();
        let new = self.new_items.clone();
        let backup = if self.backup {
            let custom = self.backup_dir.trim();
            Some(if custom.is_empty() {
                ccr_core::importer::default_backup_dir(&old[0].path)
            } else {
                PathBuf::from(custom)
            })
        } else {
            None
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.busy = true;
        self.progress = Some((0, old.len().min(new.len())));
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let ctx2 = ctx.clone();
            let rep =
                ccr_core::importer::replace_contents(&old, &new, backup.as_deref(), &mut |d, t| {
                    let _ = tx2.send(Msg::Progress(d, t));
                    ctx2.request_repaint();
                });
            let _ = tx.send(Msg::ReplaceDone(rep));
            ctx.request_repaint();
        });
    }

    pub fn import_ppt(&mut self, path: PathBuf) {
        let Some(cam) = self.cameras.first().cloned() else {
            self.toast("未检测到相机：插卡后点「重新检测」", true);
            return;
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.busy = true;
        self.progress = None;
        let work = std::env::temp_dir().join(format!("ccr_ppt_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::thread::spawn(move || {
            match ccr_ppt::convert(&path, &work, 1920) {
                Ok(conv) => {
                    let mut items: Vec<FileItem> =
                        conv.files.iter().map(|p| FileItem::new(p)).collect();
                    sort_items(&mut items, SortKey::Name, true);
                    let rule = Rule {
                        prefix: cam.prefix.clone(),
                        start: cam.next_num(),
                        end: 0,
                        zfill: true,
                        digits: cam.digits,
                        fsuffix: String::new(),
                        forcext: ".jpg".into(),
                    };
                    let names = plan_names(&items, &rule);
                    let rep = ccr_core::importer::copy_into(
                        &items,
                        &names,
                        &cam.root,
                        Conflict::Skip,
                        &mut |_, _| {},
                    );
                    let _ = std::fs::remove_dir_all(&conv.dir);
                    if rep.failed > 0 || rep.aborted.is_some() {
                        let _ = tx.send(Msg::PptDone(Err(format!(
                            "{}\n{}",
                            rep.summary(),
                            rep.errors.join("\n")
                        ))));
                    } else {
                        let _ = tx.send(Msg::PptDone(Ok(rep.ok)));
                    }
                }
                Err(e) => {
                    let _ = tx.send(Msg::PptDone(Err(format!(
                        "无法把 PPT 转成图片：\n{e}\n\nWindows 上需要安装 PowerPoint 或 LibreOffice。"
                    ))));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn split_settings(&mut self) {
        self.settings.rename = self.rule.clone();
        self.settings.rename_out = self.out.clone();
        self.settings.rename_out.dir = self.dir_text.clone();
        self.settings.replace.backup = self.backup;
        self.settings.replace.backup_dir = self.backup_dir.clone();
    }

    fn save_settings(&mut self) {
        self.split_settings();
        let size = self.ctx.screen_rect().size();
        self.settings.window.w = size.x as u32;
        self.settings.window.h = size.y as u32;
        let _ = self.settings.save();
    }

    // ------------------------------------------------------------------
    // 绘制
    // ------------------------------------------------------------------

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("nav")
            .exact_width(208.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(NAV_BG)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin {
                        left: 12.0,
                        right: 12.0,
                        top: 16.0,
                        bottom: 12.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    ui.painter().rect_filled(rect, Rounding::same(7.0), ACCENT);
                    ui.painter()
                        .circle_filled(rect.center(), 6.0, Color32::WHITE);
                    ui.painter().circle_filled(rect.center(), 2.6, ACCENT);
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("相机照片工具").size(13.5).strong());
                        ui.label(RichText::new("v2.0 · Rust").size(10.5).color(FAINT));
                    });
                });
                ui.add_space(14.0);

                for page in [
                    Page::Home,
                    Page::Files,
                    Page::Rules,
                    Page::Output,
                    Page::Replace,
                    Page::Ppt,
                ] {
                    if theme::nav_item(ui, page.nav(), self.page == page).clicked() {
                        self.page = page;
                    }
                }

                let bottom = ui.available_height() - 74.0;
                if bottom > 0.0 {
                    ui.add_space(bottom);
                }
                if theme::nav_item(ui, Page::Settings.nav(), self.page == Page::Settings).clicked()
                {
                    self.page = Page::Settings;
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if theme::link(ui, "GitHub").clicked() {
                        let _ = open_url(ccr_core::GITHUB_URL);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let daemon_ok = self.daemon.as_ref().map(|d| d.ok()).unwrap_or(false);
                        ui.label(
                            RichText::new(if daemon_ok {
                                "插件服务 开"
                            } else {
                                "插件服务 关"
                            })
                            .size(10.5)
                            .color(if daemon_ok { OK } else { FAINT }),
                        );
                    });
                });
            });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(theme::title(self.page.nav()));
                ui.label(theme::dim(self.page.subtitle()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some((done, total)) = self.progress {
                    ui.add(
                        egui::ProgressBar::new(if total > 0 {
                            done as f32 / total as f32
                        } else {
                            0.0
                        })
                        .desired_width(140.0)
                        .text(format!("{done}/{total}")),
                    );
                }
                if self.busy {
                    ui.spinner();
                }
            });
        });
        ui.add_space(10.0);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() || self.dialog.is_some() {
            return;
        }
        let map = [
            (egui::Key::Num1, Page::Home),
            (egui::Key::Num2, Page::Files),
            (egui::Key::Num3, Page::Rules),
            (egui::Key::Num4, Page::Output),
            (egui::Key::Num5, Page::Replace),
            (egui::Key::Num6, Page::Ppt),
            (egui::Key::Num7, Page::Settings),
        ];
        for (key, page) in map {
            if ctx.input(|i| i.key_pressed(key)) {
                self.page = page;
            }
        }
    }

    fn dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(dlg) = &self.dialog else { return };

        let mut clicked: Option<bool> = None;
        let screen = ctx.screen_rect();
        let width = 460.0_f32;

        // 铺满整屏的透明窗口：压暗背景 + 居中卡片，同一个层里不会盖错顺序
        egui::Window::new("ccr-dialog")
            .id(egui::Id::new("ccr-dialog"))
            .title_bar(false)
            .resizable(false)
            .movable(false)
            .collapsible(false)
            .fixed_rect(screen)
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_black_alpha(72));
                ui.vertical_centered(|ui| {
                    let top = ((screen.height() - 300.0) * 0.45).max(24.0);
                    ui.add_space(top);
                    egui::Frame::none()
                        .fill(CARD)
                        .rounding(Rounding::same(12.0))
                        .stroke(egui::Stroke::new(1.0_f32, BORDER))
                        .shadow(egui::epaint::Shadow {
                            offset: egui::vec2(0.0, 8.0),
                            blur: 32.0,
                            spread: 0.0,
                            color: Color32::from_black_alpha(46),
                        })
                        .inner_margin(egui::Margin::same(22.0))
                        .show(ui, |ui| {
                            ui.set_width(width - 44.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&dlg.title).size(16.0).strong());
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(&dlg.body).size(12.8).color(if dlg.danger {
                                        DANGER
                                    } else {
                                        TEXT
                                    }),
                                );
                                ui.add_space(16.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(ui.available_width(), 36.0),
                                    Layout::right_to_left(Align::Center),
                                    |ui| {
                                        if theme::primary(ui, &dlg.yes).clicked() {
                                            clicked = Some(true);
                                        }
                                        if let Some(cancel) = &dlg.cancel {
                                            if theme::secondary(ui, cancel).clicked() {
                                                clicked = Some(false);
                                            }
                                        }
                                    },
                                );
                            });
                        });
                });
            });

        if let Some(yes) = clicked {
            let action = self
                .dialog
                .as_ref()
                .map(|d| d.action)
                .unwrap_or(Action::None);
            self.dialog = None;
            if yes {
                match action {
                    Action::QuickImport => self.run_quick(),
                    Action::RenameCamera => {
                        if let Some(cam) = self.cameras.first().cloned() {
                            let items = self.items.clone();
                            self.start_copy(items, cam.root.clone(), true);
                        }
                    }
                    Action::RenameCopy => {
                        let dest = PathBuf::from(self.dir_text.trim());
                        let items = self.items.clone();
                        self.start_copy(items, dest, false);
                    }
                    Action::RenameInPlace => self.start_rename_in_place(),
                    Action::Replace => self.run_replace(),
                    Action::None => {}
                }
            } else if action == Action::QuickImport {
                // 取消 → 回主界面，文件已经加好
                if let Some(plan) = self.quick.take() {
                    self.items = plan.items;
                    self.page = Page::Files;
                    self.recompute();
                }
            }
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let age = self.now() - t.at;
        let alpha = if age > 3.4 {
            (1.0 - (age - 3.4) / 0.6).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let text = t.text.clone();
        let danger = t.danger;
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -26.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(
                        if danger { 0x3A } else { 0x24 },
                        if danger { 0x12 } else { 0x24 },
                        if danger { 0x10 } else { 0x24 },
                        (235.0 * alpha) as u8,
                    ))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(egui::Margin {
                        left: 16.0,
                        right: 16.0,
                        top: 10.0,
                        bottom: 10.0,
                    })
                    .show(ui, |ui| {
                        ui.label(RichText::new(text).size(12.5).color(
                            Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
                        ));
                    });
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if std::env::var("CCR_DEBUG_INPUT").is_ok() {
            let ppp = ctx.pixels_per_point();
            let sr = ctx.screen_rect();
            if ctx.input(|i| i.key_pressed(egui::Key::F9)) {
                eprintln!("ppp={ppp} screen={sr:?}");
            }
        }
        self.handle_messages(ctx);
        self.handle_shortcuts(ctx);

        // 拖进来的文件 / 文件夹
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.on_drop(dropped);
        }

        self.sidebar(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin {
                left: 24.0,
                right: 24.0,
                top: 20.0,
                bottom: 16.0,
            }))
            .show(ctx, |ui| {
                self.top_bar(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Home => self.home_page(ui),
                        Page::Files => self.files_page(ui),
                        Page::Rules => self.rules_page(ui),
                        Page::Output => self.output_page(ui),
                        Page::Replace => self.replace_page(ui),
                        Page::Ppt => self.ppt_page(ui),
                        Page::Settings => self.settings_page(ui),
                    });
            });

        self.dialog_ui(ctx);
        self.toast_ui(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings();
    }
}

fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/c", "start", "", url])
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn()?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn()?;
    }
    Ok(())
}
