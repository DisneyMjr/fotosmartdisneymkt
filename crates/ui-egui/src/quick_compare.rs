use egui::{Color32, Pos2, Rect, TextureHandle, Vec2};
use photocraft_doc::{DocId, Document};

use crate::PhotocraftApp;

pub(crate) struct Comparison {
    doc: DocId,
    original: TextureHandle,
    edited: TextureHandle,
    split: bool,
    show_original: bool,
    divider: f32,
}

pub(crate) fn open(app: &mut PhotocraftApp, ctx: &egui::Context) -> Result<(), String> {
    let state = app.session.active().ok_or_else(|| tl!("No document is open").to_string())?;
    let output = crate::monitor_status::view_display(app, ctx);
    let preview = |name, source: &Document| {
        let converted = photocraft_engine::mode_cmds::display_document(source);
        let doc = converted.as_ref().unwrap_or(source);
        let profile = app.session.color.canvas_display_for(doc, output).ok();
        let buffer = photocraft_compose::thumbnail_buffer(doc, 1024);
        let image = crate::canvas::display_image(profile.as_deref(), &buffer);
        ctx.load_texture(name, image, egui::TextureOptions::LINEAR)
    };
    let original = preview("quick-compare-original", &state.original);
    let edited = if std::sync::Arc::ptr_eq(&state.original, &state.doc) { original.clone() } else { preview("quick-compare-edited", &state.doc) };
    app.quick_compare = Some(Comparison { doc: state.doc.id, original, edited, split: true, show_original: false, divider: 0.5 });
    Ok(())
}

pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(mut compare) = app.quick_compare.take() else { return };
    if !app.session.active().is_some_and(|state| state.doc.id == compare.doc) {
        return;
    }
    let checker = crate::canvas::checker(app, ctx);
    let modal = egui::Modal::new(egui::Id::new("quick-compare")).show(ctx, |ui| {
        ui.heading(tl!("Quick Compare"));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut compare.split, true, tl!("Split View"));
            ui.selectable_value(&mut compare.split, false, tl!("Single View"));
        });
        if compare.split {
            ui.add(egui::Slider::new(&mut compare.divider, 0.0..=1.0).text(tl!("Divider")));
            ui.horizontal(|ui| {
                ui.label(tl!("Original on left"));
                ui.label(tl!("Edited on right"));
            });
        } else {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut compare.show_original, true, tl!("Original"));
                ui.selectable_value(&mut compare.show_original, false, tl!("Edited"));
            });
        }

        let size = ctx.content_rect().size();
        let sense = if compare.split { egui::Sense::click_and_drag() } else { egui::Sense::hover() };
        let (frame, pointer) = ui.allocate_exact_size(Vec2::new((size.x * 0.8).min(1024.0), (size.y * 0.6).min(680.0)), sense);
        let painter = ui.painter_at(frame);
        painter.rect_filled(frame, 0.0, ui.visuals().extreme_bg_color);
        let original_rect = fit(frame, compare.original.size_vec2());
        let edited_rect = fit(frame, compare.edited.size_vec2());

        if compare.split {
            let bounds = original_rect.union(edited_rect);
            if (pointer.dragged() || pointer.clicked())
                && let Some(pos) = pointer.interact_pointer_pos()
            {
                compare.divider = ((pos.x - bounds.min.x) / bounds.width().max(1.0)).clamp(0.0, 1.0);
            }
            let x = egui::lerp(bounds.x_range(), compare.divider);
            let left = Rect::from_min_max(frame.min, Pos2::new(x, frame.max.y));
            let right = Rect::from_min_max(Pos2::new(x, frame.min.y), frame.max);
            paint(&painter.with_clip_rect(left), original_rect, checker, &compare.original);
            paint(&painter.with_clip_rect(right), edited_rect, checker, &compare.edited);
            painter.vline(x, bounds.y_range(), ui.visuals().widgets.active.fg_stroke);
        } else if compare.show_original {
            paint(&painter, original_rect, checker, &compare.original);
        } else {
            paint(&painter, edited_rect, checker, &compare.edited);
        }
        ui.button(tl!("Close")).clicked()
    });
    if !modal.inner && !modal.should_close() {
        app.quick_compare = Some(compare);
    }
}

fn fit(frame: Rect, image: Vec2) -> Rect {
    let scale = (frame.width() / image.x).min(frame.height() / image.y);
    Rect::from_center_size(frame.center(), image * scale)
}

fn paint(painter: &egui::Painter, rect: Rect, checker: egui::TextureId, image: &TextureHandle) {
    painter.image(checker, rect, Rect::from_min_size(Pos2::ZERO, rect.size() / 16.0), Color32::WHITE);
    painter.image(image.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;

    #[test]
    fn comparison_keeps_opening_state_without_changing_history() {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        let ctx = egui::Context::default();
        assert!(open(&mut app, &ctx).is_err());
        app.run("file.new", json!({"width": 16, "height": 16})).unwrap();
        let original = app.session.active().unwrap().doc.clone();
        app.run("layer.new.layer", json!({})).unwrap();
        app.run("edit.fill", json!({"color": "#bf2050"})).unwrap();
        app.run("edit.purge.histories", json!({})).unwrap();
        let state = app.session.active().unwrap();
        let current = state.doc.clone();
        let steps = state.history.entries();
        crate::menus::invoke(&mut app, &ctx, "view.quickCompare", json!({})).unwrap();
        let comparison = app.quick_compare.as_ref().unwrap();
        assert_ne!(comparison.original.id(), comparison.edited.id());
        assert!(!crate::menus::modal_allows(&app, "edit.undo"));
        let mut drawn = ctx.run_ui(egui::RawInput::default(), |ui| show(&mut app, ui.ctx()));
        drawn.textures_delta.clear();
        assert!(!drawn.shapes.is_empty());
        let state = app.session.active().unwrap();
        assert!(Arc::ptr_eq(&original, &state.original));
        assert!(Arc::ptr_eq(&current, &state.doc));
        assert_eq!(steps, state.history.entries());
    }
}
