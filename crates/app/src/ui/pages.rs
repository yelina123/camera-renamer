//! 七个页面。全部是「读 self、画 ui」的纯渲染代码，动作都回投给 mod.rs。

use std::path::PathBuf;

use egui::{Align, Color32, Layout, RichText, Rounding};
use egui_extras::{Column, TableBuilder};

use ccr_core::camera::{drive_roots, scan_cameras, CameraInfo};
use ccr_core::fsutil::human_size;
use ccr_core::importer::{collect_images, plan_names};
use ccr_core::naming::{add_paths, detect_from_filename, is_ppt, sort_items, Rule, SortKey};
use ccr_core::settings::{OutMode, Settings};

use super::theme::*;
use super::{Action, App, Dialog, Page};

const SORT_LABELS: [&str; 6] = ["名称 ↑", "名称 ↓", "时间 ↑", "时间 ↓", "大小 ↑", "大小 ↓"];

fn sort_of(idx: usize) -> (SortKey, bool) {
    match idx {
        1 => (SortKey::Name, false),
        2 => (SortKey::Mtime, true),
        3 => (SortKey::Mtime, false),
        4 => (SortKey::Size, true),
        5 => (SortKey::Size, false),
        _ => (SortKey::Name, true),
    }
}

/// 通用表格：斑马纹、可选中、点行回调
fn table(
    ui: &mut egui::Ui,
    id: &str,
    headers: &[&str],
    columns: &[Column],
    rows: usize,
    selected: Option<usize>,
    mut cell: impl FnMut(&mut egui::Ui, usize, usize),
) -> Option<usize> {
    let mut clicked = None;
    let mut builder = TableBuilder::new(ui)
        .id_salt(id)
        .striped(true)
        .cell_layout(Layout::left_to_right(Align::Center))
        .max_scroll_height(330.0);
    for c in columns {
        builder = builder.column(c.clone());
    }
    builder
        .header(24.0, |mut h| {
            for t in headers {
                h.col(|ui| {
                    ui.label(RichText::new(*t).size(11.5).color(DIM));
                });
            }
        })
        .body(|body| {
            body.rows(26.0, rows, |mut row| {
                let i = row.index();
                row.set_selected(selected == Some(i));
                for c in 0..headers.len() {
                    row.col(|ui| cell(ui, i, c));
                }
                if row.response().clicked() {
                    clicked = Some(i);
                }
            });
        });
    clicked
}

fn sort_combo(ui: &mut egui::Ui, id: &str, choice: &mut usize) {
    egui::ComboBox::from_id_salt(id)
        .width(96.0)
        .selected_text(SORT_LABELS[*choice])
        .show_ui(ui, |ui| {
            for (i, label) in SORT_LABELS.iter().enumerate() {
                ui.selectable_value(choice, i, *label);
            }
        });
}

/// 导入相机时沿用卡里最后一张的前缀、位数和扩展名
fn camera_rule(c: &CameraInfo) -> Rule {
    Rule {
        prefix: c.prefix.clone(),
        start: c.next_num(),
        end: 0,
        zfill: true,
        digits: c.digits,
        fsuffix: String::new(),
        forcext: c.ext.clone(),
    }
}

fn pick_images() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(
            "图片",
            &[
                "jpg", "jpeg", "jpe", "png", "heic", "heif", "tif", "tiff", "bmp", "gif", "webp",
                "cr2", "cr3", "nef", "arw", "dng", "raf", "orf", "rw2", "pef", "srw",
            ],
        )
        .pick_files()
        .unwrap_or_default()
}

fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}

fn walk_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn rec(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    rec(&p, out);
                } else {
                    out.push(p);
                }
            }
        }
    }
    rec(dir, &mut out);
    out
}

impl App {
    /// 重命名的三个子页签：文件 / 规则 / 输出
    fn rename_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (p, label) in [
                (Page::Files, "文件"),
                (Page::Rules, "规则"),
                (Page::Output, "输出"),
            ] {
                if top_nav(ui, label, self.page == p).clicked() {
                    self.page = p;
                }
            }
        });
        ui.add_space(8.0);
    }

    // ==================================================================
    // 主页
    // ==================================================================
    pub fn home_page(&mut self, ui: &mut egui::Ui) {
        if self.items.is_empty() {
            let w = super::theme::card_width(ui);
            egui::Frame::none()
                .fill(Color32::from_rgb(0xF7, 0xFA, 0xFE))
                .stroke(egui::Stroke::new(
                    1.2_f32,
                    Color32::from_rgb(0xC9, 0xD9, 0xF0),
                ))
                .rounding(Rounding::same(14.0))
                .inner_margin(egui::Margin::symmetric(24.0, 34.0))
                .show(ui, |ui| {
                    ui.set_width(w - 48.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("把照片拖到这里").size(21.0).strong());
                        ui.add_space(5.0);
                        ui.label(dim("整个文件夹也行，会递归收集、按名称自然排序"));
                        ui.add_space(18.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(276.0, 36.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                if primary(ui, "选择照片").clicked() {
                                    let files = pick_images();
                                    if !files.is_empty() {
                                        self.add_files(files);
                                    }
                                }
                                ui.add_space(8.0);
                                if secondary(ui, "选择文件夹").clicked() {
                                    if let Some(dir) = pick_folder() {
                                        self.add_files(walk_files(&dir));
                                    }
                                }
                            },
                        );
                    });
                });
            ui.add_space(6.0);
            ui.label(caption(
                "也可以在资源管理器里把文件夹拖到 camera-renamer.exe 图标上，双击即导入",
            ));
            ui.add_space(12.0);
            self.camera_card(ui);
        } else {
            self.picked_card(ui);
            ui.add_space(10.0);
            self.camera_card(ui);
            ui.add_space(12.0);
            self.import_bar(ui);
        }
    }

    /// 已选照片：数量、前几行新旧名字、添加 / 清空
    fn picked_card(&mut self, ui: &mut egui::Ui) {
        let names = self
            .cameras
            .first()
            .map(|c| plan_names(&self.items, &camera_rule(c)));
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(section(format!("已选 {} 张照片", self.items.len())));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if link(ui, "清空").clicked() {
                        self.items.clear();
                        self.selected = None;
                        self.recompute();
                    }
                    ui.add_space(8.0);
                    if link(ui, "添加文件夹").clicked() {
                        if let Some(dir) = pick_folder() {
                            self.add_files(walk_files(&dir));
                        }
                    }
                    ui.add_space(8.0);
                    if link(ui, "添加照片").clicked() {
                        let files = pick_images();
                        if !files.is_empty() {
                            self.add_files(files);
                        }
                    }
                });
            });
            ui.add_space(6.0);

            let shown = self.items.len().min(5);
            egui::Grid::new("home_preview")
                .num_columns(3)
                .spacing([14.0, 5.0])
                .show(ui, |ui| {
                    for i in 0..shown {
                        ui.label(RichText::new(self.items[i].name()).size(12.5).color(DIM));
                        ui.label(RichText::new("→").size(12.0).color(FAINT));
                        let n = names
                            .as_ref()
                            .and_then(|v| v.get(i).cloned())
                            .unwrap_or_else(|| "（未识别到相机）".into());
                        ui.label(RichText::new(n).size(12.5).color(ACCENT));
                        ui.end_row();
                    }
                });
            if self.items.len() > shown {
                ui.label(caption(format!("还有 {} 张…", self.items.len() - shown)));
            }
            if let (Some(v), Some(c)) = (&names, self.cameras.first()) {
                if let (Some(a), Some(b)) = (v.first(), v.last()) {
                    ui.add_space(4.0);
                    ui.label(caption(format!("将写成 {} – {} · 共 {} 个", a, b, v.len())));
                    if c.overflow() {
                        ui.label(
                            RichText::new("编号会超过相机位数，建议换一个 10x 目录")
                                .size(11.5)
                                .color(DANGER),
                        );
                    }
                }
            }
        });
    }

    /// 大按钮：导入到相机 / 没有相机时提示
    fn import_bar(&mut self, ui: &mut egui::Ui) {
        let has_cam = self.cameras.first().is_some();
        let can = has_cam && !self.items.is_empty() && !self.busy;
        let (fill, fg) = if can {
            (ACCENT, Color32::WHITE)
        } else {
            (Color32::from_rgb(0xE6, 0xE6, 0xE6), FAINT)
        };
        let w = ui.available_width().min(420.0);
        let label = if has_cam {
            format!("导入到相机（{} 张）", self.items.len())
        } else {
            "先插卡或连相机".to_string()
        };
        if ui
            .add_sized(
                [w, 42.0],
                egui::Button::new(RichText::new(label).size(15.0).color(fg))
                    .fill(fill)
                    .rounding(Rounding::same(9.0)),
            )
            .clicked()
            && can
        {
            self.prepare_home_import();
        }
        if !has_cam {
            ui.add_space(4.0);
            ui.label(
                RichText::new("卡里要有 DCIM\\100MEDIA 这类目录；空卡先用相机拍两张")
                    .size(11.5)
                    .color(WARN),
            );
        }
    }

    // ==================================================================
    // 更多功能
    // ==================================================================
    pub fn more_page(&mut self, ui: &mut egui::Ui) {
        let mut go: Option<Page> = None;
        ui.columns(2, |cols| {
            if card_action(
                &mut cols[0],
                "重命名到目录",
                "按自己的规则改好名字，复制到新目录或原地改名。\n也可以直接写进相机。",
                "打开重命名",
            ) {
                go = Some(Page::Files);
            }
            if card_action(
                &mut cols[1],
                "批量替换内容",
                "保留旧文件名，只把内容换成新文件。\n左右两栏各自排序后一一对应。",
                "打开替换",
            ) {
                go = Some(Page::Replace);
            }
        });
        if let Some(p) = go {
            self.page = p;
        }

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(section("PPT 文件"));
                    ui.label(dim(
                        "选一个 pptx，调用本机 PowerPoint 导成 JPG，再接续相机编号写卡。",
                    ));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, "打开").clicked() {
                        self.page = Page::Ppt;
                    }
                });
            });
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(section("PowerPoint 插件"));
                    ui.label(dim(
                        "在 PowerPoint 里点「导入到相机」直接写卡。安装和修复都在设置里。",
                    ));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, "去设置").clicked() {
                        self.settings_tab = 1;
                        self.page = Page::Settings;
                    }
                });
            });
        });
    }

    pub fn camera_card(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(section("相机"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, "重新检测").clicked() {
                        self.scan_cameras();
                    }
                });
            });
            if self.scanning {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(dim("正在扫描盘符…"));
                });
                return;
            }
            match self.cameras.first() {
                Some(c) => {
                    ui.label(body(c.target()));
                    ui.add_space(2.0);
                    ui.label(dim(format!(
                        "已有 {} 张，最后一张 {}",
                        c.count, c.last_file
                    )));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        pill(
                            ui,
                            &format!("下一张 {}", c.next_name()),
                            ACCENT,
                            ACCENT_WEAK,
                        );
                        pill(
                            ui,
                            &format!("{} 位编号", c.digits),
                            DIM,
                            Color32::from_gray(240),
                        );
                        if c.overflow() {
                            pill(
                                ui,
                                "编号将溢出",
                                DANGER,
                                Color32::from_rgb(0xFD, 0xEC, 0xEB),
                            );
                        }
                    });
                }
                None => {
                    ui.label(body("未检测到相机存储卡"));
                    ui.label(dim(
                        "插上相机或读卡器后点「重新检测」。卡里需要有 DCIM\\100MEDIA 这类目录 —— 空卡先用相机拍两张。",
                    ));
                }
            }
        });
    }

    // ==================================================================
    // 重命名 · 文件
    // ==================================================================
    pub fn files_page(&mut self, ui: &mut egui::Ui) {
        self.rename_tabs(ui);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                if secondary(ui, "添加文件").clicked() {
                    let files = pick_images();
                    self.add_files(files);
                }
                if secondary(ui, "添加文件夹").clicked() {
                    if let Some(dir) = pick_folder() {
                        self.add_files(walk_files(&dir));
                    }
                }
                if secondary(ui, "移除选中").clicked() {
                    if let Some(i) = self.selected {
                        if i < self.items.len() {
                            self.items.remove(i);
                        }
                        self.selected = None;
                        self.recompute();
                    }
                }
                if secondary(ui, "清空").clicked() {
                    self.items.clear();
                    self.selected = None;
                    self.recompute();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    sort_combo(ui, "sort_files", &mut self.sort_choice);
                    ui.label(dim("排序"));
                });
            });

            ui.add_space(6.0);

            if self.items.is_empty() {
                empty_state(ui, "把照片或文件夹拖进来，或者点左上角「添加文件」");
            } else {
                let items = self.items.clone();
                let previews = self.previews.clone();
                let clicked = table(
                    ui,
                    "files_table",
                    &["#", "原文件名", "新文件名（预览）", "大小"],
                    &[
                        Column::exact(44.0),
                        Column::remainder().at_least(160.0),
                        Column::remainder().at_least(160.0),
                        Column::exact(88.0),
                    ],
                    items.len(),
                    self.selected,
                    |ui, i, c| {
                        let it = &items[i];
                        match c {
                            0 => {
                                ui.label(dim(format!("{}", i + 1)));
                            }
                            1 => {
                                ui.label(body(it.name()));
                            }
                            2 => {
                                ui.label(
                                    RichText::new(previews.get(i).cloned().unwrap_or_default())
                                        .size(13.0)
                                        .color(ACCENT),
                                );
                            }
                            _ => {
                                ui.label(dim(human_size(it.size())));
                            }
                        }
                    },
                );
                if let Some(i) = clicked {
                    self.selected = Some(i);
                }
            }
            ui.add_space(4.0);
            ui.label(caption(format!(
                "共 {} 个文件 · 拖拽文件或文件夹到窗口也能加",
                self.items.len()
            )));
        });

        // 排序变了就重排
        if !self.items.is_empty() {
            let (key, asc) = sort_of(self.sort_choice);
            let before: Vec<String> = self.items.iter().map(|i| i.name()).collect();
            let mut after = self.items.clone();
            sort_items(&mut after, key, asc);
            let after_names: Vec<String> = after.iter().map(|i| i.name()).collect();
            if before != after_names {
                self.items = after;
                self.recompute();
            }
        }
    }

    pub fn add_files(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let before = self.items.len();
        add_paths(&mut self.items, &paths);
        if self.items.len() != before {
            let (key, asc) = sort_of(self.sort_choice);
            sort_items(&mut self.items, key, asc);
            self.selected = None;
            self.recompute();
        }
    }

    // ==================================================================
    // 重命名 · 规则
    // ==================================================================
    pub fn rules_page(&mut self, ui: &mut egui::Ui) {
        self.rename_tabs(ui);
        let mut changed = false;
        card(ui, |ui| {
            ui.label(section("命名格式"));
            ui.add_space(4.0);

            egui::Grid::new("rule_grid")
                .num_columns(2)
                .spacing([12.0, 10.0])
                .show(ui, |ui| {
                    ui.label(body("前缀"));
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.rule.prefix)
                                    .desired_width(300.0)
                                    .hint_text("例如 DSC_ 或 IMG-"),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                        if secondary(ui, "从示例文件识别").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter(
                                    "图片",
                                    &[
                                        "jpg", "jpeg", "png", "cr2", "nef", "arw", "dng", "tif",
                                        "tiff",
                                    ],
                                )
                                .pick_file()
                            {
                                let name = path
                                    .file_name()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                match detect_from_filename(&name) {
                                    Some((prefix, digits)) => {
                                        self.rule.prefix = prefix;
                                        self.rule.digits = digits.len().clamp(1, 10);
                                        self.rule.zfill = true;
                                        if let Ok(n) = digits.parse::<u32>() {
                                            self.rule.start = n;
                                        }
                                        self.toast("已从示例文件反解出前缀 / 位数 / 起始号", false);
                                        changed = true;
                                    }
                                    None => self.toast("文件名末尾没有数字，识别不出来", true),
                                }
                            }
                        }
                    });
                    ui.end_row();

                    ui.label(body("起始号"));
                    ui.horizontal(|ui| {
                        if num_field(ui, &mut self.rule.start, 1..=999_999).changed() {
                            changed = true;
                        }
                        ui.add_space(10.0);
                        ui.label(body("终止号"));
                        if num_field_auto(ui, &mut self.rule.end, "自动").changed() {
                            changed = true;
                        }
                        ui.label(caption("0 = 不限制"));
                    });
                    ui.end_row();

                    ui.label(body("补零"));
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut self.rule.zfill, "补零到").changed() {
                            changed = true;
                        }
                        if self.rule.zfill {
                            let mut digits = self.rule.digits as u32;
                            if num_field(ui, &mut digits, 1..=10).changed() {
                                self.rule.digits = digits as usize;
                                changed = true;
                            }
                        } else {
                            ui.label(body(self.rule.digits.to_string()));
                        }
                        ui.label(body("位"));
                    });
                    ui.end_row();

                    ui.label(body("固定后缀"));
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.rule.fsuffix)
                                .desired_width(260.0)
                                .hint_text("例如 _v2，可留空"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    ui.end_row();

                    ui.label(body("扩展名"));
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.rule.forcext)
                                .desired_width(260.0)
                                .hint_text("留空＝沿用原扩展名"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                    ui.end_row();
                });

            ui.add_space(8.0);
            let ext = self
                .items
                .first()
                .map(|i| i.ext())
                .unwrap_or_else(|| ".jpg".into());
            ui.horizontal(|ui| {
                ui.label(dim("实时预览"));
                ui.label(
                    RichText::new(self.rule.preview(&ext))
                        .size(14.0)
                        .color(ACCENT)
                        .strong(),
                );
            });

            if let Err(e) = self.rule.check(self.items.len().max(1)) {
                ui.label(RichText::new(format!("⚠ {e}")).size(12.0).color(DANGER));
            }
            if self.rule.overflows(self.items.len().max(1)) {
                ui.label(
                    RichText::new(format!(
                        "⚠ 末尾编号 {} 会撑破 {} 位，相机可能不认",
                        self.rule.last_number(self.items.len().max(1)),
                        self.rule.digits
                    ))
                    .size(12.0)
                    .color(WARN),
                );
            }
        });

        if changed {
            self.recompute();
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if primary(ui, "下一步：输出").clicked() {
                self.page = Page::Output;
            }
            if secondary(ui, "回到文件列表").clicked() {
                self.page = Page::Files;
            }
        });
    }

    // ==================================================================
    // 重命名 · 输出
    // ==================================================================
    pub fn output_page(&mut self, ui: &mut egui::Ui) {
        self.rename_tabs(ui);
        let mut mode = self.out.mode();
        card(ui, |ui| {
            ui.label(section("输出位置"));
            ui.add_space(4.0);
            if radio(
                ui,
                mode == OutMode::Copy,
                "复制到新目录（推荐，原文件不动）",
            )
            .clicked()
            {
                mode = OutMode::Copy;
            }
            ui.horizontal(|ui| {
                let enabled = mode == OutMode::Copy;
                if ui
                    .add_enabled(
                        enabled,
                        egui::TextEdit::singleline(&mut self.dir_text)
                            .desired_width(360.0)
                            .hint_text("选择输出目录"),
                    )
                    .changed()
                {}
                if ui
                    .add_enabled(
                        enabled,
                        egui::Button::new("浏览…").min_size(egui::vec2(72.0, 26.0)),
                    )
                    .clicked()
                {
                    if let Some(dir) = pick_folder() {
                        self.dir_text = dir.to_string_lossy().to_string();
                    }
                }
            });

            ui.add_space(4.0);
            if radio(
                ui,
                mode == OutMode::InPlace,
                "原地重命名（直接改原文件名，不可撤销）",
            )
            .clicked()
            {
                mode = OutMode::InPlace;
            }
            if radio(
                ui,
                mode == OutMode::Camera,
                "直接导入相机（自动接续相机里已有的编号）",
            )
            .clicked()
            {
                mode = OutMode::Camera;
            }

            // 相机状态
            let cam = self.cameras.first().cloned();
            egui::Frame::none()
                .fill(Color32::from_rgb(0xFA, 0xFC, 0xFF))
                .rounding(Rounding::same(8.0))
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    Color32::from_rgb(0xDD, 0xE7, 0xF3),
                ))
                .inner_margin(egui::Margin::same(10.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        match &cam {
                            Some(c) => {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(c.target()).size(12.5).color(TEXT).strong(),
                                    );
                                    ui.label(dim(format!(
                                        "已有 {} 张，最后一张 {} → 下一张 {}",
                                        c.count,
                                        c.last_file,
                                        c.next_name()
                                    )));
                                });
                            }
                            None => {
                                ui.label(dim("未检测到相机：连接相机或插入存储卡后点「重新检测」"));
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if secondary(ui, "重新检测").clicked() {
                                self.scan_cameras();
                            }
                        });
                    });
                });

            ui.add_space(6.0);
            ui.label(section("目标已存在同名文件时"));
            ui.horizontal(|ui| {
                for (v, label) in [(0u8, "跳过"), (1, "覆盖"), (2, "中止并报错")] {
                    let sel = self.out.conflict == v;
                    if radio_inline(ui, sel, label).clicked() {
                        self.out.conflict = v;
                    }
                    ui.add_space(10.0);
                }
            });
            ui.add_space(4.0);
            ui.label(caption(format!(
                "当前：{} · {} 个文件 · 从 {} 开始编号",
                self.out.conflict_policy().label(),
                self.items.len(),
                self.rule
                    .preview(&self.items.first().map(|i| i.ext()).unwrap_or_default())
            )));
        });

        self.out.mode = mode.as_str().to_string();

        // 相机模式下的接续编号提示
        if mode == OutMode::Camera {
            if let Some(c) = self.cameras.first() {
                ui.add_space(6.0);
                let pre = c.next_name();
                ui.label(caption(format!("导入后会从 {pre} 开始接续")));
            }
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let label = if mode == OutMode::Camera {
                "导入到相机"
            } else if mode == OutMode::InPlace {
                "执行重命名"
            } else {
                "执行复制"
            };
            if primary(ui, label).clicked() {
                self.run_rename();
            }
            if secondary(ui, "查看文件列表").clicked() {
                self.page = Page::Files;
            }
        });
    }

    // ==================================================================
    // 批量替换
    // ==================================================================
    pub fn replace_page(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            // 左：旧文件
            card(&mut cols[0], |ui| {
                ui.label(section("旧文件（保留文件名）"));
                ui.horizontal(|ui| {
                    if secondary(ui, "添加").clicked() {
                        let f = pick_images();
                        if add_paths(&mut self.old_items, &f) > 0 {
                            let (k, a) = sort_of(self.old_sort);
                            sort_items(&mut self.old_items, k, a);
                        }
                    }
                    if secondary(ui, "文件夹").clicked() {
                        if let Some(d) = pick_folder() {
                            if add_paths(&mut self.old_items, &walk_files(&d)) > 0 {
                                let (k, a) = sort_of(self.old_sort);
                                sort_items(&mut self.old_items, k, a);
                            }
                        }
                    }
                    if secondary(ui, "清空").clicked() {
                        self.old_items.clear();
                        self.sel_old = None;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        sort_combo(ui, "sort_old", &mut self.old_sort);
                    });
                });
                ui.add_space(4.0);
                let items = self.old_items.clone();
                if items.is_empty() {
                    empty_state(ui, "拖到这里也行");
                } else {
                    let clicked = table(
                        ui,
                        "old_table",
                        &["#", "文件名", "大小"],
                        &[
                            Column::exact(36.0),
                            Column::remainder().at_least(120.0),
                            Column::exact(74.0),
                        ],
                        items.len(),
                        self.sel_old,
                        |ui, i, c| match c {
                            0 => {
                                ui.label(dim(format!("{}", i + 1)));
                            }
                            1 => {
                                ui.label(body(items[i].name()));
                            }
                            _ => {
                                ui.label(dim(human_size(items[i].size())));
                            }
                        },
                    );
                    if let Some(i) = clicked {
                        self.sel_old = Some(i);
                    }
                }
            });

            // 右：新文件
            card(&mut cols[1], |ui| {
                ui.label(section("新文件（提供内容）"));
                ui.horizontal(|ui| {
                    if secondary(ui, "添加").clicked() {
                        let f = pick_images();
                        if add_paths(&mut self.new_items, &f) > 0 {
                            let (k, a) = sort_of(self.new_sort);
                            sort_items(&mut self.new_items, k, a);
                        }
                    }
                    if secondary(ui, "文件夹").clicked() {
                        if let Some(d) = pick_folder() {
                            if add_paths(&mut self.new_items, &walk_files(&d)) > 0 {
                                let (k, a) = sort_of(self.new_sort);
                                sort_items(&mut self.new_items, k, a);
                            }
                        }
                    }
                    if secondary(ui, "清空").clicked() {
                        self.new_items.clear();
                        self.sel_new = None;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        sort_combo(ui, "sort_new", &mut self.new_sort);
                    });
                });
                ui.add_space(4.0);
                let items = self.new_items.clone();
                if items.is_empty() {
                    empty_state(ui, "拖到这里也行");
                } else {
                    let clicked = table(
                        ui,
                        "new_table",
                        &["#", "文件名", "大小"],
                        &[
                            Column::exact(36.0),
                            Column::remainder().at_least(120.0),
                            Column::exact(74.0),
                        ],
                        items.len(),
                        self.sel_new,
                        |ui, i, c| match c {
                            0 => {
                                ui.label(dim(format!("{}", i + 1)));
                            }
                            1 => {
                                ui.label(body(items[i].name()));
                            }
                            _ => {
                                ui.label(dim(human_size(items[i].size())));
                            }
                        },
                    );
                    if let Some(i) = clicked {
                        self.sel_new = Some(i);
                    }
                }
            });
        });

        ui.add_space(8.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(section("对应关系"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(caption(format!(
                        "{} 对 · 多出的旧文件保留不动，多出的新文件忽略",
                        self.old_items.len().min(self.new_items.len())
                    )));
                });
            });
            let n = self.old_items.len().max(self.new_items.len());
            if n == 0 {
                empty_state(ui, "左右两边各加一批文件，序号一一对应");
            } else {
                let old = self.old_items.clone();
                let new = self.new_items.clone();
                table(
                    ui,
                    "map_table",
                    &["#", "旧文件（保留名）", "←", "新文件（内容来源）"],
                    &[
                        Column::exact(36.0),
                        Column::remainder().at_least(120.0),
                        Column::exact(28.0),
                        Column::remainder().at_least(120.0),
                    ],
                    n,
                    None,
                    |ui, i, c| {
                        let o = old.get(i).map(|x| x.name()).unwrap_or_else(|| "—".into());
                        let nw = new.get(i).map(|x| x.name()).unwrap_or_else(|| "—".into());
                        match c {
                            0 => {
                                ui.label(dim(format!("{}", i + 1)));
                            }
                            1 => {
                                ui.label(body(o));
                            }
                            2 => {
                                if i < old.len() && i < new.len() {
                                    ui.label(RichText::new("←").color(ACCENT));
                                }
                            }
                            _ => {
                                ui.label(body(nw));
                            }
                        }
                    },
                );
            }
        });

        ui.add_space(8.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.backup, "替换前备份旧文件");
                ui.add_space(8.0);
                ui.add_enabled(
                    self.backup,
                    egui::TextEdit::singleline(&mut self.backup_dir)
                        .desired_width(340.0)
                        .hint_text("留空＝自动建 _backup_时间戳"),
                );
                if ui
                    .add_enabled(
                        self.backup,
                        egui::Button::new("浏览…").min_size(egui::vec2(72.0, 26.0)),
                    )
                    .clicked()
                {
                    if let Some(d) = pick_folder() {
                        self.backup_dir = d.to_string_lossy().to_string();
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if primary(ui, "执行替换").clicked() {
                    self.confirm_replace();
                }
                if !self.backup {
                    ui.label(
                        RichText::new("⚠ 未开启备份，旧内容会被直接覆盖")
                            .size(12.0)
                            .color(WARN),
                    );
                }
            });
        });
    }

    // ==================================================================
    // PPT 导入
    // ==================================================================
    pub fn ppt_page(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(section("在 PowerPoint 里直接导入"));
                    ui.label(dim(
                        "插件安装、服务状态、证书都在「设置 → PowerPoint 插件」里。",
                    ));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary(ui, "打开插件设置").clicked() {
                        self.settings_tab = 1;
                        self.page = Page::Settings;
                    }
                });
            });
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("单独导一个 pptx"));
            ui.label(dim(
                "不想装插件也行：选一个 pptx，程序会调用本机 PowerPoint（或 LibreOffice）把幻灯片转成 JPG，再接续编号写卡。也可以直接把 pptx 拖到程序或桌面快捷方式上，自动开始导入。",
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if secondary(ui, "选择 pptx").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("PowerPoint", &["pptx", "ppt"])
                        .pick_file()
                    {
                        self.ppt_path = Some(p);
                    }
                }
                let label = self
                    .ppt_path
                    .as_ref()
                    .map(|p| {
                        p.file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default()
                    })
                    .unwrap_or_else(|| "未选择文件".into());
                ui.label(dim(label));
            });
            ui.add_space(6.0);
            let can = self.ppt_path.is_some() && self.cameras.first().is_some() && !self.busy;
            let (fill, fg) = if can {
                (ACCENT, Color32::WHITE)
            } else {
                (Color32::from_rgb(0xE6, 0xE6, 0xE6), FAINT)
            };
            if ui
                .add(
                    egui::Button::new(RichText::new("转换并导入相机").color(fg))
                        .fill(fill)
                        .min_size(egui::vec2(140.0, 32.0)),
                )
                .clicked()
                && can
            {
                if let Some(p) = self.ppt_path.clone() {
                    if let Some(c) = self.cameras.first() {
                        self.toast(format!("正在导入到 {}…", c.folder), false);
                    }
                    self.import_ppt(p);
                }
            }
            if self.cameras.first().is_none() {
                ui.label(
                    RichText::new("先插卡 / 连相机，识别到 DCIM 目录才能导入")
                        .size(11.5)
                        .color(WARN),
                );
            }
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("插件怎么装（一次就好）"));
            ui.add_space(4.0);
            for step in [
                "1. 点上面的「安装插件到 PowerPoint」：清单写到 %LOCALAPPDATA%\\camera-renamer\\addin，并在 Office 侧载表登记；证书装进当前用户信任区。不需要管理员权限。",
                "2. 完全退出 PowerPoint（任务管理器里确认 POWERPNT.EXE 没了），再重新打开。",
                "3. 「开始」选项卡右侧出现「相机照片工具」组，点「导入到相机」。",
                "4. 没出现：先点「诊断」；再试 文件 → 选项 → 信任中心 → 信任中心设置 → 受信任的加载项目录，勾上「下次启动 Office 时清除所有已启动的 Web 加载项缓存」，然后重启 Office。",
            ] {
                ui.label(dim(step));
                ui.add_space(3.0);
            }
        });
    }

    // ==================================================================
    // 设置
    // ==================================================================
    pub fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (i, label) in ["常规", "PowerPoint 插件", "关于"].iter().enumerate() {
                if top_nav(ui, label, self.settings_tab == i).clicked() {
                    self.settings_tab = i;
                }
            }
        });
        ui.add_space(8.0);
        match self.settings_tab {
            1 => self.settings_addin(ui),
            2 => self.settings_about(ui),
            _ => self.settings_general(ui),
        }
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.label(section("数据"));
            ui.label(dim(
                "前缀、后缀、起始号、输出目录、备份开关、窗口大小都会自动保存到用户目录，下次打开自动恢复。",
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if secondary(ui, "一键恢复默认设置").clicked() {
                    let defaults = Settings::default();
                    self.rule = defaults.rename.clone();
                    self.out = defaults.rename_out.clone();
                    self.dir_text = defaults.rename_out.dir.clone();
                    self.backup = defaults.replace.backup;
                    self.backup_dir = defaults.replace.backup_dir.clone();
                    self.settings = defaults;
                    let _ = self.settings.save();
                    self.recompute();
                    self.toast("已恢复默认设置", false);
                }
                if secondary(ui, "打开设置文件位置").clicked() {
                    let p = ccr_core::settings::settings_path();
                    self.info(
                        "设置文件",
                        format!("{}\n\n（删除它等于恢复默认）", p.display()),
                    );
                }
            });
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("扫描范围"));
            ui.label(dim("当前平台会扫描这些根目录找 DCIM："));
            let roots = drive_roots(None);
            if roots.is_empty() {
                ui.label(caption("（没有可扫描的根目录）"));
            } else {
                for r in roots.iter().take(12) {
                    ui.label(caption(format!("· {}", r.display())));
                }
            }
            ui.add_space(4.0);
            let n = scan_cameras(None).len();
            ui.label(caption(format!("识别到 {n} 个相机媒体目录")));
        });
    }

    fn settings_addin(&mut self, ui: &mut egui::Ui) {
        let daemon = self.daemon.clone();
        let attached = self.daemon_attached;
        let up = daemon.as_ref().map(|d| d.ok()).unwrap_or(false);
        let com = crate::addin::com_installed();

        // 主方案：COM 加载项，功能区里常驻的独立选项卡
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(section("PowerPoint 独立选项卡"));
                ui.add_space(8.0);
                if com {
                    status_dot(ui, OK, "已安装");
                } else {
                    status_dot(ui, DIM, "未安装");
                }
            });
            ui.add_space(4.0);
            ui.label(dim(
                "装好后，PowerPoint 功能区顶部会多出一个常驻的「相机照片工具」选项卡，不用再进「开始 → 加载项」里找。Office 2016 / 2019 / 2021 / 365 都支持，完全离线。",
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let label = if com {
                    "更新 / 修复插件"
                } else {
                    "安装插件到 PowerPoint"
                };
                if primary(ui, label).clicked() {
                    self.install_addin();
                }
                if com && secondary(ui, "卸载插件").clicked() {
                    self.dialog = Some(Dialog {
                        title: "卸载 PowerPoint 插件？".into(),
                        body: "会删掉功能区里的「相机照片工具」选项卡（只动当前用户的注册表登记与插件 DLL，不影响主程序和相机导入）。\n\n重启 PowerPoint 后生效。".into(),
                        yes: "卸载".into(),
                        cancel: Some("取消".into()),
                        action: Action::UninstallAddin,
                        danger: true,
                    });
                }
                if secondary(ui, "诊断").clicked() {
                    let port = self.settings.addin.https_port;
                    self.addin_note = Some(crate::addin::diagnose(port));
                }
            });
            if let Some(note) = &self.addin_note {
                ui.add_space(6.0);
                ui.label(RichText::new(note).size(12.0).color(DIM));
            }
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("怎么用"));
            ui.add_space(4.0);
            for step in [
                "1. 点上面的「安装插件到 PowerPoint」，然后完全退出 PowerPoint 再打开（任务管理器里确认 POWERPNT.EXE 没了）。",
                "2. 功能区顶部出现「相机照片工具」选项卡，点「导入当前演示文稿」。",
                "3. 主程序会自动把当前文稿（含未保存的修改）转成 JPG，接续相机编号写卡；也可以继续用桌面快捷方式拖 pptx。",
                "4. 没出现就点「诊断」：里面会列出 COM 插件是否登记、DLL 是否存在、LoadBehavior 是否为 3。",
            ] {
                ui.label(dim(step));
                ui.add_space(3.0);
            }
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("旧版网页面板 · 本地服务（备用）"));
            ui.add_space(4.0);
            match &daemon {
                Some(d) if d.ok() => {
                    ui.horizontal(|ui| {
                        status_dot(
                            ui,
                            OK,
                            if attached {
                                "后台服务运行中"
                            } else {
                                "运行中"
                            },
                        );
                        if let Some(p) = d.https_port {
                            pill(
                                ui,
                                &format!("https://127.0.0.1:{p}"),
                                DIM,
                                Color32::from_gray(240),
                            );
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(dim(
                        "后台进程托管：关掉这个窗口它也不会停。独立选项卡插件直接调主程序，不依赖这个服务；只有旧版网页面板还需要它。",
                    ));
                    ui.add_space(6.0);
                    if link(ui, "在浏览器里打开面板自检").clicked() {
                        if let Some(url) = d.addin_url() {
                            let _ = super::open_url(&url);
                        }
                    }
                }
                Some(d) => {
                    ui.horizontal(|ui| {
                        status_dot(ui, DANGER, "没起来");
                    });
                    for e in &d.errors {
                        ui.label(RichText::new(format!("· {e}")).size(11.5).color(DANGER));
                    }
                }
                None => {
                    ui.horizontal(|ui| {
                        status_dot(ui, DIM, "未运行");
                    });
                    ui.label(dim(
                        "后台服务没在跑。装一次插件就会自动置为开机启动，也可以先点下面的「启动本地服务」。",
                    ));
                }
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if up {
                    if secondary(ui, "停止后台服务").clicked() {
                        self.dialog = Some(Dialog {
                            title: "停止后台服务？".into(),
                            body: "停止后旧版网页面板会连不上，直到你下次启动程序。\n已经导入到卡里的文件不受影响。"
                                .into(),
                            yes: "停止".into(),
                            cancel: Some("取消".into()),
                            action: Action::StopBackground,
                            danger: true,
                        });
                    }
                    ui.add_space(6.0);
                    if secondary(ui, "重启后台服务").clicked() {
                        self.restart_background();
                        self.toast("正在重启后台服务…", false);
                    }
                    ui.add_space(6.0);
                } else if secondary(ui, "启动后台服务").clicked() {
                    self.start_daemon();
                }
                if link(ui, "安装旧版网页面板（备用）").clicked() {
                    self.install_legacy_addin();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(dim("旧版网页面板装完没出现？"));
                if link(ui, "清缓存并重装").clicked() {
                    self.dialog = Some(Dialog {
                        title: "清空 Office 加载项缓存？".into(),
                        body: "Office 会把「这个加载项加载过 / 加载失败」记在缓存里。缓存一旦记错，改清单、重启多少次都不生效。\n\n这一步删掉 %LOCALAPPDATA%\\Microsoft\\Office\\16.0\\Wef（纯缓存，Office 下次启动会自动重建），然后重写清单并重新登记。\n\n点之前请完全退出 PowerPoint（任务管理器里确认 POWERPNT.EXE 没了）。其他 Office 加载项下次打开时会自行重新加载。"
                            .into(),
                        yes: "清理并重装".into(),
                        cancel: Some("取消".into()),
                        action: Action::ReinstallAddin,
                        danger: false,
                    });
                }
            });
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("开机启动"));
            ui.add_space(4.0);
            let mut on = self.settings.addin.autostart;
            if ui
                .checkbox(&mut on, "随 Windows 启动后台服务（推荐）")
                .changed()
            {
                match crate::daemon::set_autostart(on) {
                    Ok(()) => {
                        self.settings.addin.autostart = on;
                        let _ = self.settings.save();
                        if on {
                            self.start_daemon();
                        }
                        self.toast(
                            if on {
                                "已加入开机启动，登录后后台待命"
                            } else {
                                "已取消开机启动"
                            },
                            false,
                        );
                    }
                    Err(e) => {
                        self.settings.addin.autostart = !on;
                        self.toast(format!("设置失败：{e}"), true);
                    }
                }
            }
            ui.add_space(4.0);
            ui.label(dim(
                "旧版网页面板需要它；独立选项卡插件不需要常驻服务。勾上后登录 Windows 就在后台待命，不占 CPU。",
            ));
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("端口（旧版网页面板用）"));
            ui.label(dim(
                "一般不用改。改完要重启服务，并重新安装一次旧版网页面板清单（清单里写死了地址）。",
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(body("HTTPS"));
                ui.add(
                    egui::DragValue::new(&mut self.settings.addin.https_port).range(1024..=65535),
                );
                ui.add_space(12.0);
                ui.label(body("HTTP"));
                ui.add(
                    egui::DragValue::new(&mut self.settings.addin.http_port).range(1024..=65535),
                );
            });
            ui.add_space(6.0);
            if secondary(ui, "保存并重启服务").clicked() {
                self.split_settings();
                let _ = self.settings.save();
                self.restart_background();
                self.toast("服务已重启，端口变更后请重装旧版网页面板清单", false);
            }
        });
    }

    fn settings_about(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            ui.label(section("关于"));
            ui.add_space(4.0);
            ui.label(body(format!(
                "{} v{}",
                ccr_core::APP_NAME,
                ccr_core::APP_VERSION
            )));
            ui.label(dim(
                "相机照片批量重命名 + 批量替换 + 直接导入相机 · Rust / egui 重写版",
            ));
            ui.label(dim("字体：OPPO Sans（免费商用）"));
            ui.label(dim("作者：yelina123"));
            ui.add_space(4.0);
            if link(ui, "GitHub 仓库").clicked() {
                let _ = super::open_url(ccr_core::GITHUB_URL);
            }
        });
    }

    // ==================================================================
    // 拖拽
    // ==================================================================
    pub fn on_drop(&mut self, paths: Vec<PathBuf>) {
        let ppts: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.is_file() && is_ppt(p))
            .cloned()
            .collect();
        if !ppts.is_empty() {
            self.import_ppt_drop(ppts);
            return;
        }
        let (files, _skipped) = collect_images(&paths);
        if files.is_empty() {
            self.toast("拖进来的内容里没有图片", true);
            return;
        }
        if self.page == Page::Replace {
            if add_paths(&mut self.old_items, &files) > 0 {
                let (k, a) = sort_of(self.old_sort);
                sort_items(&mut self.old_items, k, a);
                self.toast(format!("已加入 {} 个旧文件", files.len()), false);
            }
        } else {
            let before = self.items.len();
            add_paths(&mut self.items, &files);
            if self.items.len() > before {
                let (k, a) = sort_of(self.sort_choice);
                sort_items(&mut self.items, k, a);
                self.recompute();
                self.page = Page::Files;
                self.toast(
                    format!("已加入 {} 个文件", self.items.len() - before),
                    false,
                );
            }
        }
    }
}

// ----------------------------------------------------------------------
// 小组件
// ----------------------------------------------------------------------

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let w = super::theme::card_width(ui);
    super::theme::card().show(ui, |ui| {
        ui.set_width(w - 32.0);
        add(ui);
    });
    ui.add_space(2.0);
}

fn card_action(ui: &mut egui::Ui, title: &str, desc: &str, button: &str) -> bool {
    let mut clicked = false;
    super::theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(15.0).strong());
            ui.add_space(2.0);
            ui.label(dim(desc));
            ui.add_space(30.0);
            if super::theme::primary(ui, button).clicked() {
                clicked = true;
            }
        });
    });
    clicked
}

fn empty_state(ui: &mut egui::Ui, text: &str) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 92.0), egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        Rounding::same(8.0),
        Color32::from_rgb(0xFA, 0xFA, 0xFA),
    );
    ui.painter().rect_stroke(
        rect,
        Rounding::same(8.0),
        egui::Stroke::new(1.0_f32, Color32::from_rgb(0xEA, 0xEA, 0xEA)),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(12.5),
        FAINT,
    );
}

impl App {
    /// 安装 / 更新独立选项卡 COM 加载项：只写当前用户注册表和 DLL，不需要后台服务或证书。
    pub fn install_addin(&mut self) {
        match crate::addin::install_com() {
            Ok(msg) => {
                self.addin_note = Some(msg);
                self.toast("插件已安装，重启 PowerPoint 生效", false);
            }
            Err(e) => {
                self.addin_note = Some(e.clone());
                self.toast(format!("安装失败：{e}"), true);
            }
        }
    }

    /// 旧版网页面板（备用）：把清单塞进 Office 侧载目录，并把本地证书装进当前用户信任区
    pub fn install_legacy_addin(&mut self) {
        let Some(daemon) = self.daemon.clone() else {
            self.toast("本地服务还没起来", true);
            return;
        };
        let Some(https) = daemon.https_port else {
            self.toast("HTTPS 端口没起来，装不了插件", true);
            return;
        };
        match crate::addin::install(https, daemon.cert_path.as_deref()) {
            Ok(msg) => {
                // 安装时已经写好开机启动；把实际状态记下来，并立刻把后台拉起来，
                // 这样用户装完就能在 PowerPoint 里用，不用等重启。
                self.settings.addin.autostart = crate::daemon::autostart_enabled();
                let _ = self.settings.save();
                self.addin_note = Some(msg);
                self.toast("插件已安装，重启 PowerPoint 生效", false);
                self.start_daemon();
            }
            Err(e) => {
                self.addin_note = Some(e.clone());
                self.toast(format!("安装失败：{e}"), true);
            }
        }
    }
}
