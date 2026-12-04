//! Window controls for the combined menu and title bar on Windows and Linux.

use bevy::{math::CompassOctant, prelude::Window};
use egui::{pos2, vec2, CursorIcon, Pos2, Rect, Sense, Ui};

pub const BUTTON_WIDTH: f32 = 44.0;

enum WindowButton {
    Close,
    Maximize,
    Minimize,
}

pub fn buttons(ui: &mut Ui, window: &mut Window, maximized: bool) -> bool {
    let mut close = false;
    ui.spacing_mut().item_spacing.x = 0.0;
    for (action, label) in [
        (WindowButton::Close, "Close"),
        (
            WindowButton::Maximize,
            if maximized { "Restore" } else { "Maximize" },
        ),
        (WindowButton::Minimize, "Minimize"),
    ] {
        let (rect, response) = ui.allocate_exact_size(vec2(BUTTON_WIDTH, 25.0), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        let hot = response.hovered() || response.is_pointer_button_down_on();
        let painter = ui.painter();
        if hot {
            let fill = match action {
                WindowButton::Close => egui::Color32::from_rgb(196, 43, 28),
                _ => ui.visuals().widgets.hovered.weak_bg_fill,
            };
            painter.rect_filled(rect, 0.0, fill);
        }
        let stroke = egui::Stroke::new(1.0, ui.visuals().text_color());
        let c = rect.center();
        match action {
            WindowButton::Close => {
                painter.line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], stroke);
                painter.line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], stroke);
            }
            WindowButton::Maximize => {
                let box_size = vec2(9.0, 9.0);
                if maximized {
                    let back = Rect::from_center_size(c + vec2(2.0, -2.0), box_size);
                    painter.line_segment([back.left_top(), back.right_top()], stroke);
                    painter.line_segment([back.right_top(), back.right_bottom()], stroke);
                }
                painter.rect_stroke(
                    Rect::from_center_size(c, box_size),
                    0.0,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
            WindowButton::Minimize => {
                painter.line_segment([c - egui::Vec2::X * 5.0, c + egui::Vec2::X * 5.0], stroke);
            }
        }
        let response = response.on_hover_text(label);
        if response.clicked() {
            match action {
                WindowButton::Close => close = true,
                WindowButton::Minimize => window.set_minimized(true),
                WindowButton::Maximize => window.set_maximized(!maximized),
            }
        }
    }
    close
}

pub fn title(ui: &mut Ui, space: Rect, title: &str, window: &mut Window, maximized: bool) {
    if space.width() < 24.0 {
        return;
    }
    let drag = ui.interact(space, ui.id().with("move_window"), Sense::click_and_drag());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley =
        ui.painter()
            .layout_no_wrap(title.to_owned(), font, ui.visuals().weak_text_color());
    let width = galley.size().x;
    if width + 24.0 <= space.width() {
        let x = (ui.ctx().content_rect().center().x - width / 2.0)
            .clamp(space.left() + 12.0, space.right() - 12.0 - width);
        ui.painter().galley(
            pos2(x, space.center().y - galley.size().y / 2.0),
            galley,
            ui.visuals().weak_text_color(),
        );
    }
    if drag.double_clicked() {
        window.set_maximized(!maximized);
    } else if drag.drag_started_by(egui::PointerButton::Primary) {
        window.start_drag_move();
    }
}

const BORDER: f32 = 5.0;
const CORNER: f32 = 14.0;

fn resize_at(rect: Rect, p: Pos2) -> Option<(CompassOctant, CursorIcon)> {
    if !rect.contains(p) {
        return None;
    }
    let left = p.x - rect.left();
    let right = rect.right() - p.x;
    let top = p.y - rect.top();
    let bottom = rect.bottom() - p.y;
    if left.min(right).min(top).min(bottom) >= BORDER {
        return None;
    }
    use CompassOctant as D;
    Some(
        match (top < CORNER, bottom < CORNER, left < CORNER, right < CORNER) {
            (true, _, true, _) => (D::NorthWest, CursorIcon::ResizeNorthWest),
            (true, _, _, true) => (D::NorthEast, CursorIcon::ResizeNorthEast),
            (_, true, true, _) => (D::SouthWest, CursorIcon::ResizeSouthWest),
            (_, true, _, true) => (D::SouthEast, CursorIcon::ResizeSouthEast),
            _ if top < BORDER => (D::North, CursorIcon::ResizeNorth),
            _ if bottom < BORDER => (D::South, CursorIcon::ResizeSouth),
            _ if left < BORDER => (D::West, CursorIcon::ResizeWest),
            _ => (D::East, CursorIcon::ResizeEast),
        },
    )
}

pub fn resize_edges(ctx: &egui::Context, window: &mut Window, maximized: bool) {
    if maximized {
        return;
    }
    let screen = ctx.content_rect();
    let strips = [
        Rect::from_min_size(screen.min, vec2(screen.width(), BORDER)),
        Rect::from_min_size(
            pos2(screen.left(), screen.bottom() - BORDER),
            vec2(screen.width(), BORDER),
        ),
        Rect::from_min_size(screen.min, vec2(BORDER, screen.height())),
        Rect::from_min_size(
            pos2(screen.right() - BORDER, screen.top()),
            vec2(BORDER, screen.height()),
        ),
    ];
    for (i, rect) in strips.into_iter().enumerate() {
        egui::Area::new(egui::Id::new(("window_resize", i)))
            .fixed_pos(rect.min)
            .order(egui::Order::Foreground)
            .constrain(false)
            .show(ctx, |ui| {
                let (_, target) = ui.allocate_exact_size(rect.size(), Sense::drag());
                if let Some((edge, cursor)) = target
                    .hover_pos()
                    .or_else(|| target.interact_pointer_pos())
                    .and_then(|p| resize_at(screen, p))
                {
                    ctx.set_cursor_icon(cursor);
                    if target.is_pointer_button_down_on()
                        && ctx.input(|input| input.pointer.primary_pressed())
                    {
                        window.start_drag_resize(edge);
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_grips_cover_edges_and_corners_only() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        assert_eq!(resize_at(screen, pos2(400.0, 300.0)), None);
        assert_eq!(resize_at(screen, pos2(-1.0, 1.0)), None);
        assert_eq!(
            resize_at(screen, pos2(400.0, 1.0)).unwrap().0,
            CompassOctant::North
        );
        assert_eq!(
            resize_at(screen, pos2(797.0, 590.0)).unwrap().0,
            CompassOctant::SouthEast
        );
    }
}
