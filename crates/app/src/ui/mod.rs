//! 主窗口：左侧导航 + 七个页面 + 弹框 / 提示条。

mod pages;
mod theme;

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{Align, Color32, Layout, RichText, Rounding};

use ccr_core::camera::{scan_cameras, CameraInfo};
use ccr_core::importer::{collect_images, plan_names, Conflict, ReplaceReport, Report};
use ccr_core::naming::{is_ppt, sort_items, FileItem, Rule, SortKey};
use ccr_core::quick::{plan_quick, quick_message, QuickPlan};
use ccr_core::settings::{load as load_settings, OutMode, OutSettings, Settings};

use theme::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    More,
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
            Page::Home => "导入照片",
            Page::More => "更多功能",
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
            Page::Home => "拖进来，确认编号，写进相机",
            Page::More => "重命名到目录、原地改名、批量替换、PPT 导图",
            Page::Files => "拖文件或文件夹进来，自动排序、实时预览新名字",
            Page::Rules => "前缀、起止号、补零位数、固定后缀、强制扩展名",
            Page::Output => "复制到新目录 / 原地重命名 / 直接写进相机",
            Page::Replace => "保留旧文件名，只把内容换成新文件",
            Page::Ppt => "把 pptx 拖进来，整窗看进度，完成会明确提示",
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
    /// PPT 转换完成，接下来往相机写文件（总数已知）
    PptWriting(usize),
    /// PPT 写卡阶段进度
    PptProgress(usize, usize),
    PptDone(Result<usize, String>),
    Toast(String, bool),
}

/// PPT 导入覆盖层的阶段。用 enum 而不是散落的 bool，避免「失败态又显示进度」这类错乱。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PptPhase {
    Converting,
    Writing,
    Done,
    Failed,
}

/// 整窗导入态需要展示的全部信息。
#[derive(Clone)]
pub struct PptImportView {
    pub name: String,
    pub target: String,
    pub phase: PptPhase,
    pub done: usize,
    pub total: usize,
    pub started: f64,
    pub message: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    QuickImport,
    RenameCopy,
    RenameCamera,
    RenameInPlace,
    Replace,
    StopBackground,
    PptImportAgain,
    ReinstallAddin,
    UninstallAddin,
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
    /// 服务是「别处（后台常驻进程）在跑，本窗口只是连上去」，不是本进程起的
    pub daemon_attached: bool,
    pub settings: Settings,

    // 交互
    pub toast: Option<Toast>,
    pub dialog: Option<Dialog>,
    pub busy: bool,
    pub progress: Option<(usize, usize)>,
    pub quick: Option<QuickPlan>,
    pub ppt_path: Option<PathBuf>,
    pub ppt_engine: Option<String>,
    /// 当前正在展示的整窗导入态（转换 / 写卡 / 完成 / 失败），None 表示没有导入在进行
    pub ppt_import: Option<PptImportView>,
    /// 最近一次成功的结果，留在 PPT 页提醒「已经导过了」
    pub ppt_last: Option<(String, usize, f64)>,
    pub addin_note: Option<String>,
    pub settings_tab: usize,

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
            daemon_attached: false,
            settings,
            toast: None,
            dialog: None,
            busy: false,
            progress: None,
            quick: None,
            ppt_path: None,
            ppt_engine: None,
            ppt_import: None,
            ppt_last: None,
            addin_note: None,
            settings_tab: 0,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
        };

        #[cfg(windows)]
        {
            let _ = crate::addin::sync_com_exe_path();
            if let Some(note) = crate::addin::refresh_com_if_installed() {
                app.addin_note = Some(note);
            }
        }

        #[cfg(windows)]
        if app.settings.addin.enabled {
            let _ = crate::addin::register_protocol();
        }

        // 升级自愈：旧版网页面板装过插件（开机启动开着）但侧载登记丢了，补一次。
        // 已切到 COM 独立选项卡时不再自动补旧登记，避免「加载项」菜单里又冒出来。
        #[cfg(windows)]
        if app.settings.addin.autostart && !crate::addin::com_installed() {
            let port = app.settings.addin.https_port;
            if let Some(note) = crate::addin::repair_if_needed(port) {
                app.addin_note = Some(note);
            }
        }

        let from_addin = std::env::args_os().any(|a| a.to_string_lossy().starts_with("ccr://"));

        app.scan_cameras();
        // 后台常驻服务已经在跑就直接连过去：不要再抢一遍端口，
        // 也让「安装插件」「打开自检页」这些操作拿到正确的地址。
        if let Some(running) = crate::daemon::attach() {
            app.daemon = Some(running);
            app.daemon_attached = true;
        } else if app.settings.addin.enabled && app.settings.addin.autostart {
            // 只有「装过插件、而且开机启动开着」才静默拉起后台；
            // 单纯打开程序改照片不该在系统里留进程。
            app.start_daemon();
        }
        if from_addin {
            app.toast("已从 PowerPoint 启动，回到面板点「开始导入」即可", false);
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

    /// 确保有一个后台服务在跑：已经在跑就连上去，否则拉起守护进程再连。
    pub fn start_daemon(&mut self) {
        if self.daemon.is_some() {
            return;
        }
        if let Some(running) = crate::daemon::attach() {
            self.daemon = Some(running);
            self.daemon_attached = true;
            return;
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            crate::daemon::spawn_background();
            // 守护进程冷启动要几十毫秒，最多等 6 秒
            for _ in 0..24 {
                std::thread::sleep(std::time::Duration::from_millis(250));
                if let Some(running) = crate::daemon::attach() {
                    let _ = tx.send(Msg::Daemon(running));
                    ctx.request_repaint();
                    return;
                }
            }
        });
    }

    /// 停掉再拉一个：改端口之后用
    pub fn restart_background(&mut self) {
        let port = self.settings.addin.http_port;
        let _ = crate::daemon::request_shutdown(port);
        self.daemon = None;
        self.daemon_attached = false;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            crate::daemon::spawn_background();
            for _ in 0..24 {
                std::thread::sleep(std::time::Duration::from_millis(250));
                if let Some(running) = crate::daemon::attach() {
                    let _ = tx.send(Msg::Daemon(running));
                    ctx.request_repaint();
                    return;
                }
            }
        });
    }

    /// 停掉开机启动那个后台进程（只停服务，不碰文件）
    pub fn stop_background(&mut self) {
        let port = self.settings.addin.http_port;
        if crate::daemon::request_shutdown(port) {
            self.daemon = None;
            self.daemon_attached = false;
            self.toast("后台服务已停止，下次双击程序会重新起来", false);
        } else {
            self.toast("没连上后台服务，可能已经停了", true);
        }
    }

    fn preload(&mut self, paths: Vec<PathBuf>) {
        // 拖进来的 PPT：不当作图片处理，直接切到 PPT 导入页并开始转换写卡
        let ppts: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.is_file() && is_ppt(p))
            .cloned()
            .collect();
        if !ppts.is_empty() {
            self.import_ppt_drop(ppts);
            return;
        }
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
                    self.daemon_attached = true;
                }
                Msg::PptWriting(total) => {
                    if let Some(st) = &mut self.ppt_import {
                        st.phase = PptPhase::Writing;
                        st.total = total;
                        st.done = 0;
                    }
                }
                Msg::PptProgress(done, total) => {
                    if let Some(st) = &mut self.ppt_import {
                        st.phase = PptPhase::Writing;
                        st.done = done;
                        st.total = total;
                    }
                }
                Msg::PptDone(Ok(n)) => {
                    self.busy = false;
                    self.progress = None;
                    let name = self
                        .ppt_import
                        .as_ref()
                        .map(|s| s.name.clone())
                        .unwrap_or_default();
                    let target = self
                        .ppt_import
                        .as_ref()
                        .map(|s| s.target.clone())
                        .unwrap_or_default();
                    if let Some(st) = &mut self.ppt_import {
                        st.phase = PptPhase::Done;
                        st.done = n;
                        st.total = n;
                        st.message = format!("{n} 页已写入 {target}");
                    }
                    self.ppt_last = Some((name, n, self.now()));
                    self.scan_cameras();
                }
                Msg::PptDone(Err(e)) => {
                    self.busy = false;
                    self.progress = None;
                    if let Some(st) = &mut self.ppt_import {
                        st.phase = PptPhase::Failed;
                        st.message = e.clone();
                    } else {
                        self.info("PPT 导入失败", e);
                    }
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
        if self.ppt_import.is_some() {
            // 覆盖层里有动画，保持较高帧率；完成后也继续重绘直到用户点「完成」
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }

    // ------------------------------------------------------------------
    // 动作
    // ------------------------------------------------------------------

    /// 主页「导入到相机」：按卡里最后一张的前缀 / 位数生成名字，弹确认框
    pub fn prepare_home_import(&mut self) {
        if self.items.is_empty() {
            self.toast("先选几张照片", true);
            return;
        }
        let Some(cam) = self.cameras.first().cloned() else {
            self.toast("未检测到相机：插卡后点「重新检测」", true);
            return;
        };
        let rule = Rule {
            prefix: cam.prefix.clone(),
            start: cam.next_num(),
            end: 0,
            zfill: true,
            digits: cam.digits,
            fsuffix: String::new(),
            forcext: cam.ext.clone(),
        };
        let names = plan_names(&self.items, &rule);
        let first = names.first().cloned().unwrap_or_default();
        let last = names.last().cloned().unwrap_or_default();
        self.dialog = Some(Dialog {
            title: format!("导入到相机 · {}", cam.folder),
            body: format!(
                "目标：{}\n将写入 {} 个文件：{} … {}\n同名文件跳过，原文件不动。",
                cam.root.display(),
                names.len(),
                first,
                last
            ),
            yes: format!("确认导入 {} 个", names.len()),
            cancel: Some("取消".into()),
            action: Action::QuickImport,
            danger: false,
        });
        self.quick = Some(QuickPlan {
            items: self.items.clone(),
            names,
            camera: cam,
            skipped: 0,
        });
    }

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

    /// 拖入 PPT（快捷方式参数或窗口内拖放）时：切到 PPT 页，能识别到相机就直接开始导入。
    pub fn import_ppt_drop(&mut self, ppts: Vec<PathBuf>) {
        let Some(first) = ppts.first().cloned() else {
            return;
        };
        self.page = Page::Ppt;
        self.ppt_path = Some(first.clone());

        // 启动时的异步扫描可能还没回来，这里同步扫一次，避免误报「未检测到相机」
        if self.cameras.is_empty() {
            self.cameras = scan_cameras(None);
            self.scanning = false;
        }
        if self.cameras.is_empty() {
            let extra = if ppts.len() > 1 {
                "（一次只导一个 PPT，已选第一个）"
            } else {
                ""
            };
            self.toast(
                format!("未检测到相机：插卡后点「转换并导入相机」{extra}"),
                true,
            );
            return;
        }
        if ppts.len() > 1 {
            // 不打断导入，只在结果页下方补一句说明
            self.toast("一次只导一个 PPT，已选第一个", false);
        }
        self.import_ppt(first);
    }

    pub fn import_ppt(&mut self, path: PathBuf) {
        let Some(cam) = self.cameras.first().cloned() else {
            self.toast("未检测到相机：插卡后点「重新检测」", true);
            return;
        };
        // 已经在导入（或结果页还没关）时直接忽略，避免重复点 / 重复拖造成写卡两次
        if self.ppt_import.is_some() {
            self.toast("这次导入还没结束，请勿重复操作", true);
            return;
        }
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        self.ppt_import = Some(PptImportView {
            name: name.clone(),
            target: cam.folder.clone(),
            phase: PptPhase::Converting,
            done: 0,
            total: 0,
            started: self.now(),
            message: String::new(),
        });
        self.ppt_path = Some(path.clone());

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
                    let total = items.len();
                    let _ = tx.send(Msg::PptWriting(total));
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
                        &mut |d, t| {
                            let _ = tx.send(Msg::PptProgress(d, t));
                            ctx.request_repaint();
                        },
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

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let sub = matches!(
                self.page,
                Page::Files | Page::Rules | Page::Output | Page::Replace | Page::Ppt
            );
            if sub && theme::top_nav(ui, "← 更多", false).clicked() {
                self.page = Page::More;
            }
            if sub {
                ui.add_space(4.0);
            }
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
                        .desired_width(120.0)
                        .text(format!("{done}/{total}")),
                    );
                }
                if self.busy {
                    ui.spinner();
                }
                ui.add_space(10.0);
                if theme::top_nav(ui, "设置", self.page == Page::Settings).clicked() {
                    self.page = Page::Settings;
                }
                if theme::top_nav(ui, "更多功能", self.page == Page::More).clicked() {
                    self.page = Page::More;
                }
                if theme::top_nav(ui, "导入照片", self.page == Page::Home).clicked() {
                    self.page = Page::Home;
                }
            });
        });
        ui.add_space(12.0);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() || self.dialog.is_some() {
            return;
        }
        let map = [
            (egui::Key::Num1, Page::Home),
            (egui::Key::Num2, Page::More),
            (egui::Key::Num3, Page::Settings),
        ];
        for (key, page) in map {
            if ctx.input(|i| i.key_pressed(key)) {
                self.page = page;
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.page = match self.page {
                Page::Home | Page::More | Page::Settings => Page::Home,
                _ => Page::More,
            };
        }
    }

    /// 转换/写卡阶段的动画圆盘与进度条。
    fn ppt_progress_visual(&self, ui: &mut egui::Ui, st: &PptImportView, now: f64) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 120.0), egui::Sense::hover());
        let c = rect.center();
        let p = ui.painter();

        // 外圈 12 个点，头尾 4 个点亮，像一圈光在绕
        for i in 0..12 {
            let a = (i as f32 / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let pos = egui::pos2(c.x + a.cos() * 42.0, c.y + a.sin() * 42.0);
            p.circle_filled(pos, 5.0, ACCENT_WEAK);
        }
        let head = (((now - st.started) * 9.0) as usize) % 12;
        for k in 0..4 {
            let i = (head + 12 - k) % 12;
            let a = (i as f32 / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let pos = egui::pos2(c.x + a.cos() * 42.0, c.y + a.sin() * 42.0);
            let alpha = 255u8.saturating_sub((k * 55) as u8);
            p.circle_filled(
                pos,
                5.5,
                Color32::from_rgba_unmultiplied(0, 0x67, 0xC0, alpha),
            );
        }
        // 中间的幻灯片图标
        let icon = egui::Rect::from_center_size(c, egui::vec2(38.0, 25.0));
        p.rect_filled(icon, Rounding::same(3.0), ACCENT_WEAK);
        p.rect_stroke(
            icon,
            Rounding::same(3.0),
            egui::Stroke::new(1.5_f32, ACCENT),
        );
        for row in 0..3 {
            let y = icon.top() + 7.0 + row as f32 * 5.0;
            p.line_segment(
                [
                    egui::pos2(icon.left() + 6.0, y),
                    egui::pos2(icon.right() - 6.0 - row as f32 * 4.0, y),
                ],
                egui::Stroke::new(1.2_f32, ACCENT),
            );
        }

        ui.add_space(6.0);
        ui.label(RichText::new("正在导入演示文稿").size(19.0).strong());
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(&st.name).size(12.5).color(DIM)).truncate());

        ui.add_space(14.0);
        let (stage, hint) = match st.phase {
            PptPhase::Converting => (
                "正在把幻灯片转成图片…",
                "调用本机 PowerPoint / LibreOffice，请稍候",
            ),
            PptPhase::Writing => ("正在写入相机…", st.target.as_str()),
            _ => ("", ""),
        };
        ui.label(RichText::new(stage).size(14.0).strong());
        ui.label(theme::dim(hint));
        ui.add_space(10.0);

        if st.phase == PptPhase::Writing && st.total > 0 {
            let frac = (st.done as f32 / st.total as f32).clamp(0.0, 1.0);
            ui.add(
                egui::ProgressBar::new(frac)
                    .desired_width(360.0)
                    .text(format!("{}/{} 页", st.done, st.total)),
            );
        } else {
            // 转换阶段总页数未知，用一段循环滚动的蓝色进度条表示「在工作」
            let (bar, _) = ui.allocate_exact_size(egui::vec2(360.0, 8.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(bar, Rounding::same(4.0), ACCENT_WEAK);
            let seg = bar.width() * 0.3;
            let cycle = (((now - st.started) * 0.6) % 1.0) as f32;
            let x0 = bar.left() + (bar.width() + seg) * cycle - seg;
            let x1 = (x0 + seg).min(bar.right());
            let x0 = x0.max(bar.left());
            if x1 > x0 {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(x0, bar.top()),
                        egui::vec2(x1 - x0, bar.height()),
                    ),
                    Rounding::same(4.0),
                    ACCENT,
                );
            }
        }
        ui.add_space(8.0);
        ui.label(theme::caption(format!("已用时 {:.0} 秒", now - st.started)));
    }

    /// 完成/失败结果页：大图标 + 明确结论，防止用户以为没导入而重复操作。
    fn ppt_result_visual(&self, ui: &mut egui::Ui, st: &PptImportView) {
        let ok = st.phase == PptPhase::Done;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 96.0), egui::Sense::hover());
        let c = rect.center();
        let p = ui.painter();
        let fill = if ok {
            Color32::from_rgb(0xE3, 0xF4, 0xEA)
        } else {
            Color32::from_rgb(0xFB, 0xE9, 0xE7)
        };
        let stroke_col = if ok { OK } else { DANGER };
        p.circle_filled(c, 36.0, fill);
        p.circle_stroke(c, 36.0, egui::Stroke::new(2.0_f32, stroke_col));
        if ok {
            let s = egui::Stroke::new(3.5_f32, OK);
            p.line_segment(
                [
                    egui::pos2(c.x - 14.0, c.y),
                    egui::pos2(c.x - 4.0, c.y + 11.0),
                ],
                s,
            );
            p.line_segment(
                [
                    egui::pos2(c.x - 4.0, c.y + 11.0),
                    egui::pos2(c.x + 16.0, c.y - 12.0),
                ],
                s,
            );
        } else {
            let s = egui::Stroke::new(3.5_f32, DANGER);
            p.line_segment([egui::pos2(c.x, c.y - 15.0), egui::pos2(c.x, c.y + 8.0)], s);
            p.circle_filled(egui::pos2(c.x, c.y + 17.0), 2.5, DANGER);
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new(if ok { "导入完成" } else { "导入失败" })
                .size(20.0)
                .strong()
                .color(stroke_col),
        );
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(&st.name).size(12.5).color(DIM)).truncate());
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(RichText::new(&st.message).size(13.0).color(if ok {
                TEXT
            } else {
                DANGER
            }))
            .wrap(),
        );
        if ok {
            ui.add_space(10.0);
            ui.label(theme::caption("已写入相机，请勿重复导入同一份 PPT"));
        }
    }

    /// 整窗导入覆盖层：压暗背景 + 居中卡片，覆盖整个窗口内容区。
    fn ppt_import_ui(&mut self, ctx: &egui::Context) {
        let Some(st) = self.ppt_import.clone() else {
            return;
        };
        let screen = ctx.screen_rect();
        let now = self.now();
        let mut dismiss = false;

        egui::Window::new("ccr-ppt-import")
            .id(egui::Id::new("ccr-ppt-import"))
            .title_bar(false)
            .resizable(false)
            .movable(false)
            .collapsible(false)
            .fixed_rect(screen)
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_black_alpha(74));
                ui.vertical_centered(|ui| {
                    let top = ((screen.height() - 430.0) * 0.30).max(20.0);
                    ui.add_space(top);
                    egui::Frame::none()
                        .fill(CARD)
                        .rounding(Rounding::same(16.0))
                        .stroke(egui::Stroke::new(1.0_f32, BORDER))
                        .shadow(egui::epaint::Shadow {
                            offset: egui::vec2(0.0, 12.0),
                            blur: 40.0,
                            spread: 0.0,
                            color: Color32::from_black_alpha(52),
                        })
                        .inner_margin(egui::Margin::same(26.0))
                        .show(ui, |ui| {
                            ui.set_width(400.0);
                            ui.vertical_centered(|ui| {
                                match st.phase {
                                    PptPhase::Converting | PptPhase::Writing => {
                                        self.ppt_progress_visual(ui, &st, now);
                                    }
                                    PptPhase::Done | PptPhase::Failed => {
                                        self.ppt_result_visual(ui, &st);
                                    }
                                }
                                ui.add_space(18.0);
                                if st.phase == PptPhase::Done || st.phase == PptPhase::Failed {
                                    if theme::primary(ui, "完成").clicked() {
                                        dismiss = true;
                                    }
                                } else {
                                    ui.label(theme::caption("导入期间请勿重复拖入或点按钮"));
                                }
                            });
                        });
                });
            });

        if dismiss {
            self.ppt_import = None;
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
                    Action::StopBackground => self.stop_background(),
                    Action::PptImportAgain => {
                        if let Some(p) = self.ppt_path.clone() {
                            self.import_ppt(p);
                        }
                    }
                    Action::ReinstallAddin => match crate::addin::clear_cache() {
                        Ok(()) => {
                            self.install_legacy_addin();
                            self.toast(
                                "缓存已清空，旧版网页面板重新登记完成；打开 PowerPoint 看看",
                                false,
                            );
                        }
                        Err(e) => self.toast(e, true),
                    },
                    Action::UninstallAddin => match crate::addin::uninstall_com() {
                        Ok(msg) => {
                            self.addin_note = Some(msg);
                            self.toast("已卸载 PowerPoint 插件", false);
                        }
                        Err(e) => {
                            self.addin_note = Some(e.clone());
                            self.toast(format!("卸载失败：{e}"), true);
                        }
                    },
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
            match self.ppt_import.as_ref().map(|s| s.phase) {
                Some(PptPhase::Converting) | Some(PptPhase::Writing) => {
                    self.toast("正在导入，请勿重复拖入", true);
                }
                Some(PptPhase::Done) | Some(PptPhase::Failed) => {
                    self.toast("请先点「完成」关闭导入结果", false);
                }
                None => {
                    let ppt = dropped.iter().find(|p| is_ppt(p)).cloned();
                    let same_as_last = ppt
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| {
                            let n = n.to_string_lossy().to_string();
                            self.ppt_last
                                .as_ref()
                                .map(|(last, _, _)| last == &n)
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if same_as_last {
                        self.ppt_path = ppt;
                        self.dialog = Some(Dialog {
                            title: "再次导入？".into(),
                            body: "这份 PPT 刚刚已经导入过一次。再导一次会在相机里接着往后编号，确定继续吗？"
                                .into(),
                            yes: "仍然导入".into(),
                            cancel: Some("取消".into()),
                            action: Action::PptImportAgain,
                            danger: false,
                        });
                    } else {
                        self.on_drop(dropped);
                    }
                }
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin {
                left: 28.0,
                right: 28.0,
                top: 22.0,
                bottom: 18.0,
            }))
            .show(ctx, |ui| {
                self.top_bar(ui);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Home => self.home_page(ui),
                        Page::More => self.more_page(ui),
                        Page::Files => self.files_page(ui),
                        Page::Rules => self.rules_page(ui),
                        Page::Output => self.output_page(ui),
                        Page::Replace => self.replace_page(ui),
                        Page::Ppt => self.ppt_page(ui),
                        Page::Settings => self.settings_page(ui),
                    });
            });

        self.dialog_ui(ctx);
        self.ppt_import_ui(ctx);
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
