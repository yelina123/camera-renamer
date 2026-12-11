//! 七个页面。全部是「读 self、画 ui」的纯渲染代码，动作都回投给 mod.rs。

use std::path::PathBuf;

use egui::{Align, Color32, Layout, RichText, Rounding};
use egui_extras::{Column, TableBuilder};

use ccr_core::camera::{drive_roots, scan_cameras};
use ccr_core::fsutil::human_size;
use ccr_core::importer::collect_images;
use ccr_core::naming::{add_paths, detect_from_filename, sort_items, SortKey};
use ccr_core::settings::{OutMode, Settings};

use super::theme::*;
use super::{App, Page};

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
    // ==================================================================
    // 主页
    // ==================================================================
    pub fn home_page(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let mut go: Option<Page> = None;
        ui.columns(2, |cols| {
            if card_action(
                &mut cols[0],
                "批量重命名",
                "给文件加前缀和编号，可直接导入相机。\n例如 DSC001.jpg、DSC002.jpg",
                "进入重命名",
            ) {
                go = Some(Page::Files);
            }
            if card_action(
                &mut cols[1],
                "批量替换内容",
                "保留旧文件名，用新文件内容覆盖。\n例如把 a.jpg 的内容换成新拍的那张",
                "进入替换",
            ) {
                go = Some(Page::Replace);
            }
        });
        if let Some(p) = go {
            self.page = p;
        }

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("一键导入"));
            ui.label(dim(
                "把装照片的整个文件夹拖到 camera-renamer.exe 图标上松手，程序会自己读卡、排序、接编号，只弹一个确认框。",
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if secondary(ui, "添加照片").clicked() {
                    let files = pick_images();
                    if !files.is_empty() {
                        self.add_files(files);
                        self.page = Page::Files;
                    }
                }
                if secondary(ui, "添加文件夹").clicked() {
                    if let Some(dir) = pick_folder() {
                        self.add_files(walk_files(&dir));
                        self.page = Page::Files;
                    }
                }
                if secondary(ui, "导入 PPT").clicked() {
                    self.page = Page::Ppt;
                }
            });
        });

        ui.add_space(10.0);
        self.camera_card(ui);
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
            ui.label(section("在 PowerPoint 里直接导入"));
            ui.add_space(4.0);
            ui.label(body(
                "装好插件后，PowerPoint 的「开始」选项卡里会多出一个「相机照片工具 → 导入到相机」按钮。\
                 点它，当前幻灯片会逐页导出成 JPG，接续相机编号写进存储卡。",
            ));
            ui.add_space(8.0);

            let daemon = self.daemon.clone();
            match &daemon {
                Some(d) if d.ok() => {
                    ui.horizontal(|ui| {
                        status_dot(ui, OK, "本地服务运行中");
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
                    if let Some(p) = d.https_port {
                        ui.label(dim(format!(
                            "插件页面：https://127.0.0.1:{p}/taskpane.html　·　插件清单：https://127.0.0.1:{p}/manifest.xml"
                        )));
                    }
                }
                Some(d) => {
                    ui.horizontal(|ui| {
                        status_dot(ui, DANGER, "本地服务没起来");
                    });
                    for e in &d.errors {
                        ui.label(RichText::new(format!("· {e}")).size(11.5).color(DANGER));
                    }
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(dim("正在启动本地服务…"));
                    });
                }
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let can_open = daemon.as_ref().and_then(|d| d.addin_url()).is_some();
                if ui
                    .add_enabled(
                        can_open,
                        egui::Button::new("打开插件页面").min_size(egui::vec2(110.0, 30.0)),
                    )
                    .clicked()
                {
                    if let Some(url) = daemon.as_ref().and_then(|d| d.addin_url()) {
                        let _ = super::open_url(&url);
                    }
                }
                if secondary(ui, "安装插件到 PowerPoint").clicked() {
                    self.install_addin();
                }
                if secondary(ui, "重启本地服务").clicked() {
                    self.settings.addin.enabled = true;
                    self.daemon = None;
                    self.start_daemon();
                }
            });

            if let Some(note) = &self.addin_note {
                ui.add_space(6.0);
                ui.label(RichText::new(note).size(12.0).color(DIM));
            }
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("单独导一个 pptx"));
            ui.label(dim(
                "不想装插件也行：选一个 pptx，程序会调用本机 PowerPoint（或 LibreOffice）把幻灯片转成 JPG，再接续编号写卡。",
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
                "1. 点上面的「安装插件到 PowerPoint」：插件清单会放进 Office 侧载目录，本地证书装进当前用户信任区，不需要管理员权限。",
                "2. 完全退出 PowerPoint，再重新打开一份演示文稿。",
                "3. 「开始」选项卡右侧会出现「相机照片工具」组，点「导入到相机」。",
                "4. 没出现的话：文件 → 选项 → 信任中心 → 信任中心设置 → 受信任的加载项目录，确认已信任该目录，再重启 Office。",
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
            ui.label(dim(
                "插件：PowerPoint 开始选项卡 → 相机照片工具 → 导入到相机",
            ));
            ui.label(dim("字体：OPPO Sans（免费商用）"));
            ui.label(dim("作者：yelina123"));
            ui.add_space(4.0);
            if link(ui, "GitHub 仓库").clicked() {
                let _ = super::open_url(ccr_core::GITHUB_URL);
            }
        });

        ui.add_space(10.0);
        card(ui, |ui| {
            ui.label(section("数据管理"));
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
            ui.label(section("PPT 插件服务"));
            ui.label(dim(
                "插件与主程序通过 127.0.0.1 上的本地服务通信；端口可以改，改完要重启服务并重装一次插件清单。",
            ));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(body("HTTPS 端口"));
                ui.add(
                    egui::DragValue::new(&mut self.settings.addin.https_port).range(1024..=65535),
                );
                ui.add_space(12.0);
                ui.label(body("HTTP 端口"));
                ui.add(
                    egui::DragValue::new(&mut self.settings.addin.http_port).range(1024..=65535),
                );
                ui.add_space(12.0);
                ui.checkbox(&mut self.settings.addin.enabled, "启动时自动开服务");
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if secondary(ui, "保存并重启服务").clicked() {
                    self.split_settings();
                    let _ = self.settings.save();
                    self.daemon = None;
                    self.start_daemon();
                    self.toast("服务已重启，端口变更后请重装插件清单", false);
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

    // ==================================================================
    // 拖拽
    // ==================================================================
    pub fn on_drop(&mut self, paths: Vec<PathBuf>) {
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
    /// 把插件清单塞进 Office 的侧载目录，并把本地证书装进当前用户信任区
    pub fn install_addin(&mut self) {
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
                self.addin_note = Some(msg);
                self.toast("插件已安装，重启 PowerPoint 生效", false);
            }
            Err(e) => {
                self.addin_note = Some(e.clone());
                self.toast(format!("安装失败：{e}"), true);
            }
        }
    }
}
