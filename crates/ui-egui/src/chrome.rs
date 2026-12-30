//! Window composition: the shell's title bar, mode bar, view rail, dock and page area.

use craft::behavior::{Cursor, CursorIcon, CursorPriority, IconId};
use craft::theme::ModeChoice;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Bind, Entry, Outcome as _, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::menu::Menu;
use craft::ui::popover::DropVeil;
use craft::ui::runtime::env::WindowKey;
use craft::ui::runtime::windows::{WindowHit, WindowHost};
use craft::ui::runtime::{cursor, pointer};
use craft::ui::shell::{AppShell, Slot, TitleBar};
use craft::ui::style::Variant;
use craft::ui::style::SurfaceKind;

use crate::panes::Place;
use crate::{PdfCraftApp, side_panels};

pub(crate) mod doc_tabs;
#[cfg(not(target_arch = "wasm32"))]
mod export;
mod mode_bar;
pub(crate) mod view_rail;

pub(crate) const HOME_ICON: &str = "home";

/// Compose the window: title bar, mode bar, view rail and the dock, whose document panel holds the
/// pages.
///
/// The shell carries out every screen-mode change; the mode it ends the pass with goes back to the
/// app, which does the presentation work in one place.
pub(crate) fn shell(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    // Production's dialogs end with their buttons: no close x in the title row.
    craft::ui::dialog::set_close_button(ui.ctx(), false);
    let hidden = app.hidden_interface();
    let hub = !cfg!(target_arch = "wasm32") && app.active.is_none() && !app.combine_showing();
    let modes_visible = (!hub || app.native_menu.is_none()) && !hidden.mode_bar(app.native_menu.is_some());
    let window_ui = !hidden.window_ui;
    let fallback_rail = !hub && window_ui && !app.rail_controls_top && side_panels::rail_anchor(app).is_none();
    // The view controls in a bar above the document (#5240): the bar is its own row, so it never covers the page.
    let controls_bar = window_ui && app.rail_controls_top && app.active_ids().is_some() && !app.full_screen_document();
    let out = AppShell::new(WindowKey::main())
        .toast_alignment(egui::Align2::CENTER_BOTTOM)
        .screen_mode(Bind::given(app.screen_mode))
        // A presentation shows the page and nothing else, so no reveal brings the bars back.
        .allow_reveal(false)
        // macOS with a right-to-left system language puts the traffic lights at the right: the title bar mirrors
        // with them, Home beside the lights and the tabs reading from the right (production 4448ee940).
        .title_follows_lights(true)
        .title_bar(|_| None, |ui, _, app: &mut PdfCraftApp| title_bar(app, ui))
        .top(Slot::new("modes").visible(modes_visible), |_| None, |ui, _, app: &mut PdfCraftApp| mode_bar::show(app, ui))
        .top(
            Slot::new("view-rail-top").visible(controls_bar),
            |_| None,
            |ui, _, app: &mut PdfCraftApp| {
                // A narrow window scrolls the row sideways, so every control stays reachable.
                egui::ScrollArea::horizontal().id_salt("view-rail-top").auto_shrink([false, true]).show(ui, |ui| {
                    ui.horizontal(|ui| view_rail::show_top(app, ui));
                });
            },
        )
        .start(
            Slot::new("view-rail-start").visible(fallback_rail && app.rail_side == craft::behavior::DockSide::Start),
            |_| None,
            |ui, _, app: &mut PdfCraftApp| view_rail::show(app, ui, ui.available_height()),
        )
        .end(
            Slot::new("view-rail").visible(fallback_rail && app.rail_side == craft::behavior::DockSide::End),
            |_| None,
            |ui, _, app: &mut PdfCraftApp| view_rail::show(app, ui, ui.available_height()),
        )
        .body(|ui, _, app: &mut PdfCraftApp| window_body(app, ui))
        .show(ui, app);
    // PLAN: assumed `set_screen_mode(&mut self, ScreenMode)` (pdf-shell-w8)
    app.set_screen_mode(out.screen_mode);
    #[cfg(not(target_arch = "wasm32"))]
    app.release_modal(ui.ctx());
}

/// The dock, under the veil that shows files held over the window. Files dropped on the window open as
/// documents; the Combine files tab takes its own through its veil.
fn window_body(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let mut dropped = None;
    let pages = app.dock.layout().panel_state(&side_panels::PanelId::Pages) == craft::behavior::dock::PanelState::Front
        && !app.modal_open()
        && !app.palette_open
        && !app.full_screen_document()
        && !app.hidden_interface().window_ui
        && !(app.mode == crate::Mode::AllTools && app.all_tools_full);
    let positional = app.active_ids().is_some_and(|(index, id)| {
        app.session.get(id).is_some_and(|doc| {
            doc.allows_assembly() && app.views.get(index).is_some_and(|view| view.organize || (pages && doc.read_only_reason.is_none()))
        })
    });
    let veil = DropVeil::new(tl!("Drop to open the files"));
    // Pages thumbnails need a position too, before the window fallback can open the files.
    let veil = if positional { veil.positional() } else { veil };
    let _ = veil.show_with_files(ui, |ui, files| {
        if let Some(files) = files {
            dropped = Some(files.files.clone());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(files) = files {
            ui.ctx().data_mut(|m| m.insert_temp(crate::panels::seal::drop_id(), files.clone()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if app.active.is_none() && !app.combine_showing() {
            crate::home::desk::show(app, ui);
            if app.native_menu.is_some() {
                mode_bar::palette(app, ui);
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        crate::panels::seal::follow_selection(app, ui.ctx());
        side_panels::dock(app, ui);
        #[cfg(not(target_arch = "wasm32"))]
        if files.is_some() && ui.ctx().data_mut(|m| m.remove_temp::<craft::ui::runtime::drag::OsFiles>(crate::panels::seal::drop_id())).is_none() {
            dropped = None;
        }
        #[cfg(not(target_arch = "wasm32"))]
        crate::panels::seal::overlay(app, ui);
    });
    if let Some(files) = dropped
        && !app.combine_showing()
    {
        // While the page grid shows, it takes files dropped anywhere in the window: one let go off the grid goes
        // in after the last page, as there is no gap under the pointer to say where.
        let grid = app.active_ids().filter(|(_, id)| app.session.get(*id).is_some_and(|doc| doc.allows_assembly())).map(|(index, _)| index);
        match grid.and_then(|index| app.views.get_mut(index)).filter(|view| view.organize) {
            Some(view) => view.dropped_files = Some((usize::MAX, files)),
            None => {
                let ctx = ui.ctx().clone();
                app.open_dropped(&ctx, files);
            }
        }
    }
}

/// Title controls share the preferences used by the settings dialog.
#[derive(Clone, Copy)]
enum QuickChoice {
    Language(&'static str),
    Theme(ModeChoice),
    Scale(Option<f32>),
}

fn quick_settings(ui: &mut egui::Ui, zh: bool, theme: ModeChoice, scale: Option<f32>) -> Option<QuickChoice> {
    let mut choice = None;
    use crate::{i18n, ui_scale};
    let target = if zh { "en" } else { "zh-hans" };
    if i18n::Lang::from_code(target).is_some()
        && Button::new(if zh { "English" } else { "简体中文" })
            .icon(IconId::new("languages"))
            .variant(Variant::GHOST)
            .tooltip(if zh { "界面语言 · 切换到英文" } else { "Switch to Simplified Chinese" })
            .show(ui)
            .clicked()
    {
        choice = Some(QuickChoice::Language(target));
    }
    let dark = match theme {
        ModeChoice::System => ui.visuals().dark_mode,
        ModeChoice::Dark => true,
        ModeChoice::Light => false,
    };
    let label = match (zh, dark) {
        (true, true) => "浅色",
        (true, false) => "深色",
        (false, true) => "Light",
        (false, false) => "Dark",
    };
    if Button::new(label)
        .icon(IconId::new(if dark { "sun" } else { "moon" }))
        .variant(Variant::GHOST)
        .tooltip(tl!("Display theme"))
        .show(ui)
        .clicked()
    {
        choice = Some(QuickChoice::Theme(if dark { ModeChoice::Light } else { ModeChoice::Dark }));
    }
    let system = craft::ui::runtime::env::system_text_scale(ui.ctx()).unwrap_or(1.0);
    let native = ui.ctx().native_pixels_per_point().unwrap_or(1.0);
    let current = ui_scale::percent(ui_scale::zoom(scale, system, native));
    let title = if zh { "界面缩放" } else { "Interface size" };
    let shown = Button::new(format!("{current}%")).icon(IconId::new("zoom_in")).variant(Variant::GHOST).tooltip(title).show(ui);
    let auto = ui_scale::percent(ui_scale::zoom(None, system, native));
    let mut sizes = vec![Entry::new(0u16, format!("{} ({auto}%)", tl!("Automatic")))];
    for p in ui_scale::PRESETS {
        let mark = if scale.is_some() && current == u32::from(p) { "✓ " } else { "" };
        sizes.push(Entry::new(p, format!("{mark}{p}%")));
    }
    if let Some(p) = Menu::new(title).opened_by(shown.response(), Trigger::Click).pick(ui, &sizes).picked {
        choice = Some(QuickChoice::Scale((p != 0).then_some(f32::from(p) / 100.0)));
    }
    choice
}

fn title_bar(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let zh = crate::i18n::Lang::from_pref(&app.language).code() == "zh-hans";
    let (theme, scale) = (app.theme_preference, app.ui_scale);
    let mut choice = None;
    let mut copy_ai = false;
    let has_doc = app.active_ids().is_some();
    let out = TitleBar::new()
        .surface(SurfaceKind::Background)
        .trailing(|ui, _| {
            #[cfg(not(target_arch="wasm32"))]
            {
                copy_ai |= Button::new("MCP")
                    .icon(IconId::new("mcp-prompt"))
                    .variant(Variant::GHOST)
                    .enabled(has_doc)
                    .tooltip(if has_doc { "复制当前文档的 MCP 指令" } else { "请先打开文档" })
                    .show(ui)
                    .clicked();
            }
            if let Some(value) = quick_settings(ui, zh, theme, scale) {
                choice = Some(value);
            }
        })
        .show(ui, |ui, _| {

            // AppKit traffic lights keep their native size even when UI zoom is below 100%.
            #[cfg(target_os = "macos")]
            {
                let native = ui.ctx().native_pixels_per_point().unwrap_or(1.);
                let safe_edge = 68. * native / ui.ctx().pixels_per_point();
                let gap = safe_edge - ui.cursor().left();
                if gap > 0. { ui.add_space(gap); }
            }
            let home_button = IconButton::new(IconId::new(HOME_ICON)).label(tl!("Home")).show(ui);
            if home_button.clicked() {
                #[cfg(not(target_arch = "wasm32"))]
                crate::home::desk::reset(ui.ctx());
                app.active = None;
                app.combine_tab.focused = false;
            }
            doc_tabs::strip(app, ui, Place::Main);
        })
        .output;
    #[cfg(not(target_arch="wasm32"))]
    if copy_ai { crate::handoff::copy(app); }
    if let Some(change) = choice {
        match change {
            QuickChoice::Language(code) => {
                app.language = code.to_owned();
                crate::i18n::set_current(crate::i18n::Lang::from_pref(code));
            }
            QuickChoice::Theme(mode) => app.set_theme_preference(mode),
            QuickChoice::Scale(size) => app.ui_scale = size,
        }
        app.save_settings();
        ctx.request_repaint();
    }
    // The current pin can report the move cursor under controls. Reuse the platform hit regions,
    // which already exclude controls from the move band and identify the resize edges.
    if let Some(at) = pointer::with_pass_pointer(&ctx, |pass| pass.hover)
        && out.response.rect.contains(at)
        && let Some(regions) = WindowHost::of(&ctx).caption_regions(ctx.viewport_id())
        && !matches!(regions.hit(at), Some(WindowHit::Move | WindowHit::Resize(_)))
    {
        cursor::request(&ctx, Cursor::System(CursorIcon::Default), CursorPriority::Part);
    }
    if out.close_requested {
        app.request_quit(&ctx);
    }
}

/// What the rail shows under the page box: the page count, or, when the current page's label is
/// not its physical number (front matter numbered i, ii, …), its position as "3/180" (#2834).
fn page_position(current: usize, count: usize, label: &str) -> String {
    let number = current.saturating_add(1).to_string();
    if label.is_empty() || label == number || current >= count { count.to_string() } else { format!("{number}/{count}") }
}

#[cfg(test)]
mod page_position_tests {
    use super::page_position;

    #[test]
    fn position_shows_only_when_the_label_is_not_the_page_number() {
        assert_eq!(page_position(0, 180, "i"), "1/180");
        assert_eq!(page_position(2, 180, "1"), "3/180");
        assert_eq!(page_position(2, 180, "3"), "180");
        assert_eq!(page_position(2, 180, ""), "180");
        assert_eq!(page_position(0, 0, "i"), "0");
        assert_eq!(page_position(usize::MAX, 3, "x"), "3");
    }
}
