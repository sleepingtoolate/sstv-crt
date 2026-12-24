use egui::{pos2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

pub const GREY: Color32 = Color32::from_rgb(0xC0, 0xC0, 0xC0);
pub const PUTTY: Color32 = Color32::from_rgb(0xB7, 0xB7, 0xAE);
pub const WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
pub const HILIGHT: Color32 = Color32::from_rgb(0xDF, 0xDF, 0xDF);
pub const SHADOW: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
pub const DKSHADOW: Color32 = Color32::from_rgb(0x40, 0x40, 0x40);
pub const BLACK: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const NAVY: Color32 = Color32::from_rgb(0x00, 0x00, 0x80);
pub const TEXT: Color32 = Color32::from_rgb(0x00, 0x00, 0x00);
pub const LED_OFF: Color32 = Color32::from_rgb(0x40, 0x40, 0x40);
pub const LED_GREEN: Color32 = Color32::from_rgb(0x00, 0xC0, 0x00);
pub const LED_AMBER: Color32 = Color32::from_rgb(0xC0, 0xA0, 0x00);
pub const LED_RED: Color32 = Color32::from_rgb(0xC0, 0x00, 0x00);

pub fn face(putty: bool) -> Color32 {
    if putty {
        PUTTY
    } else {
        GREY
    }
}

pub fn draw_raised_bevel(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, GREY);
    stroke_pair(painter, rect, WHITE, DKSHADOW);
    stroke_pair(painter, rect.shrink(1.0), HILIGHT, SHADOW);
}

pub fn draw_sunken_bevel(painter: &Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, BLACK);
    stroke_pair(painter, rect, SHADOW, WHITE);
    stroke_pair(painter, rect.shrink(1.0), DKSHADOW, HILIGHT);
}

pub fn draw_sunken_grey(painter: &Painter, rect: Rect, fill: Color32) {
    painter.rect_filled(rect, 0.0, fill);
    stroke_pair(painter, rect, SHADOW, WHITE);
    stroke_pair(painter, rect.shrink(1.0), DKSHADOW, HILIGHT);
}

fn stroke_pair(painter: &Painter, rect: Rect, tl: Color32, br: Color32) {
    painter.line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, tl),
    );
    painter.line_segment(
        [rect.left_top(), rect.left_bottom()],
        Stroke::new(1.0_f32, tl),
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, br),
    );
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0_f32, br),
    );
}

pub fn draw_group_box(painter: &Painter, rect: Rect, title: &str, fill: Color32) {
    painter.rect_filled(rect, 0.0, fill);
    let y = rect.top() + 7.0;
    painter.line_segment(
        [pos2(rect.left(), y), pos2(rect.left() + 8.0, y)],
        Stroke::new(1.0_f32, SHADOW),
    );
    painter.line_segment(
        [
            pos2(rect.left() + 1.0, y + 1.0),
            pos2(rect.left() + 8.0, y + 1.0),
        ],
        Stroke::new(1.0_f32, WHITE),
    );
    let title_w = title.len() as f32 * 7.0 + 8.0;
    painter.line_segment(
        [pos2(rect.left() + 8.0 + title_w, y), pos2(rect.right(), y)],
        Stroke::new(1.0_f32, SHADOW),
    );
    painter.line_segment(
        [
            pos2(rect.left() + 8.0 + title_w, y + 1.0),
            pos2(rect.right() - 1.0, y + 1.0),
        ],
        Stroke::new(1.0_f32, WHITE),
    );
    painter.line_segment(
        [pos2(rect.left(), y), pos2(rect.left(), rect.bottom())],
        Stroke::new(1.0_f32, SHADOW),
    );
    painter.line_segment(
        [
            pos2(rect.left() + 1.0, y),
            pos2(rect.left() + 1.0, rect.bottom() - 1.0),
        ],
        Stroke::new(1.0_f32, WHITE),
    );
    painter.line_segment(
        [pos2(rect.right(), y), pos2(rect.right(), rect.bottom())],
        Stroke::new(1.0_f32, WHITE),
    );
    painter.line_segment(
        [
            pos2(rect.right() - 1.0, y + 1.0),
            pos2(rect.right() - 1.0, rect.bottom() - 1.0),
        ],
        Stroke::new(1.0_f32, SHADOW),
    );
    painter.line_segment(
        [
            pos2(rect.left(), rect.bottom()),
            pos2(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, WHITE),
    );
    painter.line_segment(
        [
            pos2(rect.left() + 1.0, rect.bottom() - 1.0),
            pos2(rect.right() - 1.0, rect.bottom() - 1.0),
        ],
        Stroke::new(1.0_f32, SHADOW),
    );
    painter.text(
        pos2(rect.left() + 10.0, rect.top() + 1.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(12.0),
        TEXT,
    );
}

pub fn draw_bevel_button(ui: &mut Ui, rect: Rect, label: &str, fill: Color32) -> Response {
    let response = ui.interact(
        rect,
        ui.id().with(label).with(rect.min.x as i32),
        Sense::click(),
    );
    let pressed = response.is_pointer_button_down_on();
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, fill);
    if pressed {
        stroke_pair(painter, rect, DKSHADOW, WHITE);
        stroke_pair(painter, rect.shrink(1.0), SHADOW, HILIGHT);
    } else {
        stroke_pair(painter, rect, WHITE, DKSHADOW);
        stroke_pair(painter, rect.shrink(1.0), HILIGHT, SHADOW);
    }
    let offset = if pressed {
        Vec2::new(1.0, 1.0)
    } else {
        Vec2::ZERO
    };
    painter.text(
        rect.center() + offset,
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        TEXT,
    );
    response
}

pub fn draw_checkbox(ui: &mut Ui, rect: Rect, label: &str, checked: &mut bool) -> Response {
    let box_rect = Rect::from_min_size(rect.min, Vec2::splat(13.0));
    let response = ui.interact(
        Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 14.0)),
        ui.id().with(label),
        Sense::click(),
    );
    if response.clicked() {
        *checked = !*checked;
    }
    let painter = ui.painter();
    draw_sunken_grey(painter, box_rect, WHITE);
    if *checked {
        painter.line_segment(
            [
                pos2(box_rect.left() + 3.0, box_rect.center().y),
                pos2(box_rect.left() + 5.5, box_rect.bottom() - 3.0),
            ],
            Stroke::new(1.6_f32, BLACK),
        );
        painter.line_segment(
            [
                pos2(box_rect.left() + 5.5, box_rect.bottom() - 3.0),
                pos2(box_rect.right() - 2.5, box_rect.top() + 3.0),
            ],
            Stroke::new(1.6_f32, BLACK),
        );
    }
    painter.text(
        pos2(box_rect.right() + 5.0, box_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        TEXT,
    );
    response
}

pub fn draw_trackbar(ui: &mut Ui, rect: Rect, value: &mut f32, min: f32, max: f32) -> Response {
    let response = ui.interact(
        rect,
        ui.id()
            .with(("track", rect.min.x as i32, rect.min.y as i32)),
        Sense::click_and_drag(),
    );
    if response.dragged() || response.clicked() {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            *value = min + t * (max - min);
        }
    }
    let painter = ui.painter();
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 4.0));
    draw_sunken_grey(painter, track, HILIGHT);
    let span = (max - min).abs().max(0.0001);
    let t = ((*value - min) / span).clamp(0.0, 1.0);
    let thumb_x = rect.left() + t * (rect.width() - 10.0);
    let thumb = Rect::from_min_size(pos2(thumb_x, rect.top()), Vec2::new(10.0, rect.height()));
    draw_raised_bevel(painter, thumb);
    painter.line_segment(
        [
            pos2(thumb.center().x, thumb.top() + 3.0),
            pos2(thumb.center().x, thumb.bottom() - 3.0),
        ],
        Stroke::new(1.0_f32, SHADOW),
    );
    response
}

pub fn draw_led_lamp(painter: &Painter, rect: Rect, on: bool, color: Color32) {
    draw_sunken_grey(painter, rect, BLACK);
    let inner = rect.shrink(3.0);
    painter.rect_filled(inner, 0.0, if on { color } else { LED_OFF });
}

pub fn draw_status_cell(painter: &Painter, rect: Rect, text: &str, fill: Color32) {
    draw_sunken_grey(painter, rect, fill);
    painter.text(
        pos2(rect.left() + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(11.0),
        TEXT,
    );
}

pub fn draw_menu_item(ui: &mut Ui, rect: Rect, label: &str, open: bool, fill: Color32) -> Response {
    let response = ui.interact(rect, ui.id().with(("menu", label)), Sense::click());
    let painter = ui.painter();
    if open || response.hovered() {
        painter.rect_filled(rect, 0.0, NAVY);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            WHITE,
        );
    } else {
        painter.rect_filled(rect, 0.0, fill);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            TEXT,
        );
    }
    response
}

pub fn lcd_text(painter: &Painter, pos: Pos2, text: &str) {
    painter.text(
        pos,
        Align2::LEFT_CENTER,
        text,
        FontId::monospace(13.0),
        Color32::from_rgb(0x30, 0xFF, 0x60),
    );
}
