//! 配色与全局样式。取的是旧版 PySide6 的那套颜色（#0067C0 + 近白底），
//! 保留 Windows 11 的观感，不另起炉灶。

use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, Frame, Margin, Response, RichText,
    Rounding, Stroke, Ui,
};

pub const BG: Color32 = Color32::from_rgb(0xF3, 0xF3, 0xF3);
pub const CARD: Color32 = Color32::WHITE;
pub const BORDER: Color32 = Color32::from_rgb(0xE2, 0xE2, 0xE2);
pub const TEXT: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1B);
pub const DIM: Color32 = Color32::from_rgb(0x6B, 0x6B, 0x6B);
pub const FAINT: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
pub const ACCENT: Color32 = Color32::from_rgb(0x00, 0x67, 0xC0);
pub const ACCENT_WEAK: Color32 = Color32::from_rgb(0xE8, 0xF1, 0xFB);
pub const DANGER: Color32 = Color32::from_rgb(0xC4, 0x2B, 0x1C);
pub const OK: Color32 = Color32::from_rgb(0x0F, 0x7B, 0x3F);
pub const WARN: Color32 = Color32::from_rgb(0x9A, 0x5B, 0x00);
pub const NAV_BG: Color32 = Color32::from_rgb(0xFA, 0xFA, 0xFA);

/// 内嵌 OPPO Sans（免费商用），不依赖系统里有没有中文字体
const FONT: &[u8] = include_bytes!("../../../../assets/fonts/OPPOSans-Regular.ttf");

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert("oppo".to_owned(), FontData::from_static(FONT));
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, "oppo".to_owned());
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        list.push("oppo".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.override_text_color = Some(TEXT);
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = CARD;
    style.visuals.extreme_bg_color = Color32::from_rgb(0xF7, 0xF7, 0xF7);
    style.visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.selection.bg_fill = ACCENT_WEAK;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.widgets.inactive.rounding = Rounding::same(8.0);
    style.visuals.widgets.hovered.rounding = Rounding::same(8.0);
    style.visuals.widgets.active.rounding = Rounding::same(8.0);
    style.visuals.widgets.inactive.bg_fill = CARD;
    style.visuals.widgets.inactive.weak_bg_fill = CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    style.visuals.widgets.inactive.bg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(0xD5, 0xD5, 0xD5));
    style.visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.hovered.bg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(0xB0, 0xC8, 0xE4));
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xF0, 0xF0, 0xF0);
    style.visuals.widgets.hovered.bg_stroke =
        Stroke::new(1.0_f32, Color32::from_rgb(0xC8, 0xC8, 0xC8));
    style.visuals.window_rounding = Rounding::same(12.0);
    style.visuals.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(40),
    };
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 24.0;
    style.spacing.icon_width = 14.0;
    style.spacing.icon_width_inner = 9.0;
    ctx.set_style(style);
}

pub fn card_width(ui: &Ui) -> f32 {
    (ui.available_width() - 12.0).max(200.0)
}

pub fn card() -> Frame {
    Frame::none()
        .fill(CARD)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(Margin::same(16.0))
}

pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text).size(20.0).color(TEXT).strong()
}

pub fn section(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5).color(TEXT).strong()
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(TEXT)
}

pub fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.0).color(DIM)
}

pub fn caption(text: impl Into<String>) -> RichText {
    RichText::new(text).size(11.5).color(FAINT)
}

/// 主按钮：实心蓝底白字
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).size(13.5).color(Color32::WHITE))
        .fill(ACCENT)
        .min_size(egui::vec2(112.0, 34.0));
    let resp = ui.add(btn);
    if resp.hovered() {
        ui.painter().rect_filled(
            resp.rect,
            Rounding::same(8.0),
            Color32::from_rgba_unmultiplied(0, 0, 0, 12),
        );
    }
    resp
}

/// 次按钮：白底灰边
pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).size(13.0).color(TEXT))
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xD0, 0xD0, 0xD0)))
        .min_size(egui::vec2(0.0, 30.0));
    ui.add(btn)
}

/// 文字按钮（蓝色链接感）
pub fn link(ui: &mut Ui, text: &str) -> Response {
    let btn = egui::Button::new(RichText::new(text).size(12.5).color(ACCENT)).frame(false);
    ui.add(btn)
}

/// 左侧导航项
pub fn nav_item(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 38.0), egui::Sense::click());
    let hovered = resp.hovered();

    if selected {
        ui.painter()
            .rect_filled(rect, Rounding::same(8.0), ACCENT_WEAK);
        let bar = egui::Rect::from_min_size(
            rect.left_top() + egui::vec2(0.0, 10.0),
            egui::vec2(3.0, 18.0),
        );
        ui.painter().rect_filled(bar, Rounding::same(2.0), ACCENT);
    } else if hovered {
        ui.painter().rect_filled(
            rect,
            Rounding::same(8.0),
            Color32::from_rgb(0xEE, 0xEE, 0xEE),
        );
    }

    let color = if selected { ACCENT } else { TEXT };
    ui.painter().text(
        rect.left_center() + egui::vec2(18.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        color,
    );
    resp
}

/// 圆点 + 文字的状态行
pub fn status_dot(ui: &mut Ui, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 9.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 4.5, color);
        ui.label(RichText::new(text).size(12.0).color(DIM));
    });
}

pub fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), egui::FontId::proportional(11.5), fg);
    let size = galley.size() + egui::vec2(16.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(9.0), bg);
    ui.painter()
        .galley(rect.min + egui::vec2(8.0, 3.0), galley, fg);
}

/// 自定义单选：圆形指示器 + 整行可点，比默认的 14px 小圆点好点得多
pub fn radio(ui: &mut Ui, selected: bool, text: &str) -> Response {
    radio_sized(ui, ui.available_width(), selected, text)
}

/// 横排用的紧凑单选：宽度按文字算
pub fn radio_inline(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), egui::FontId::proportional(13.0), TEXT);
    let w = 26.0 + galley.size().x + 10.0;
    radio_sized(ui, w, selected, text)
}

fn radio_sized(ui: &mut Ui, width: f32, selected: bool, text: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::click());
    let center = egui::pos2(rect.left() + 9.0, rect.center().y);
    if selected {
        ui.painter().circle_filled(center, 7.0, ACCENT);
        ui.painter().circle_filled(center, 2.8, Color32::WHITE);
    } else if resp.hovered() {
        ui.painter()
            .circle_stroke(center, 7.0, Stroke::new(1.4_f32, ACCENT));
    } else {
        ui.painter().circle_stroke(
            center,
            7.0,
            Stroke::new(1.4_f32, Color32::from_rgb(0x8A, 0x8A, 0x8A)),
        );
    }
    let color = if selected { ACCENT } else { TEXT };
    ui.painter().text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(13.0),
        color,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// 带边框的数字输入，和文本框视觉统一
pub fn num_field(ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<u32>) -> Response {
    let inner = egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xD5, 0xD5, 0xD5)))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin {
            left: 8.0,
            right: 4.0,
            top: 3.0,
            bottom: 3.0,
        })
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.x = 34.0;
            ui.add(egui::DragValue::new(value).range(range).speed(1))
        });
    inner.inner
}

/// 「自动」的那种数字框：0 显示成文字
pub fn num_field_auto(ui: &mut Ui, value: &mut u32, label: &str) -> Response {
    let inner = egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xD5, 0xD5, 0xD5)))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin {
            left: 8.0,
            right: 4.0,
            top: 3.0,
            bottom: 3.0,
        })
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.x = 46.0;
            ui.add(
                egui::DragValue::new(value)
                    .range(0..=999_999)
                    .speed(1)
                    .custom_formatter(|v, _| {
                        if v == 0.0 {
                            label.to_string()
                        } else {
                            format!("{}", v as i64)
                        }
                    }),
            )
        });
    inner.inner
}
