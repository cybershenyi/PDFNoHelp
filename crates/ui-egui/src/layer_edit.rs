//! Canvas-local layer locks and a horizontal editing surface for turned text.
use crate::{
    PdfCraftApp, QuickTool,
    canvas::{PageSession, PageXform, page_parts::Owner},
};
use egui::{Color32, Pos2, Rect, Stroke, vec2};
use pdfcraft_engine::{Document, Edit, EditableObject, ObjectKind as Kind, ObjectTarget as Target};

fn tr(zh: &'static str, en: &'static str) -> &'static str {
    if crate::i18n::current().code().starts_with("zh") { zh } else { en }
}

#[derive(Default)]
pub(crate) struct Layers {
    locks: Vec<(usize, EditableObject)>,
    generation: Option<u64>,
    isolated: Option<Isolation>,
}
struct Isolation {
    page: usize,
    block: usize,
    angle: f64,
    font: String,
    size: f64,
    lines: Vec<(usize, String)>,
    draft: String,
    focus: bool,
    generation: u64,
}
fn target(owner: Owner) -> Option<Target> {
    Some(match owner {
        Owner::Picture { index } => Target { kind: Kind::Image, index },
        Owner::Added { index } => Target { kind: Kind::Added, index },
        Owner::Paragraph { block } | Owner::Frame { block, .. } => Target { kind: Kind::Text, index: block },
        _ => return None,
    })
}
impl Layers {
    pub(crate) fn locked_owner(&self, page: usize, owner: Owner) -> bool {
        target(owner).is_some_and(|t| self.locked(page, t))
    }
    pub(crate) fn isolating(&self) -> bool {
        self.isolated.is_some()
    }
    pub(crate) fn locked(&self, page: usize, t: Target) -> bool {
        self.locks.iter().any(|(p, o)| *p == page && o.target == t)
    }
    pub(crate) fn refresh(&mut self, doc: &Document) {
        if self.generation == Some(doc.edit_generation()) {
            return;
        }
        self.generation = Some(doc.edit_generation());
        let mut by_page = std::collections::HashMap::new();
        self.locks.retain_mut(|(p, o)| {
            let items = by_page.entry(*p).or_insert_with(|| doc.editable_objects(*p).unwrap_or_default());
            let same = |b: &&EditableObject| {
                b.target.kind == o.target.kind
                    && b.text == o.text
                    && b.content_type == o.content_type
                    && b.rect.iter().zip(o.rect).all(|(a, b)| (a - b).abs() < 0.05)
            };
            let mut hits = items.iter().filter(same);
            let Some(hit) = hits.next() else { return false };
            o.target = hits.find(|b| b.target == o.target).unwrap_or(hit).target;
            true
        });
    }
    pub(crate) fn blocks(&self, edit: &Edit) -> bool {
        if self.locks.is_empty() {
            return false;
        }
        match edit {
            Edit::MoveObjects { page, objects, .. } | Edit::DeleteObjects { page, objects } => objects.iter().any(|t| self.locked(*page, *t)),
            Edit::EditTextBlock { page, block, .. } => self.locked(*page, Target { kind: Kind::Text, index: *block }),
            Edit::EditPageImage { page, index, .. } => self.locked(*page, Target { kind: Kind::Image, index: *index }),
            Edit::UpdateContent { page, index, .. } | Edit::DeleteContent { page, index } | Edit::ReplaceImage { page, index, .. } => {
                self.locked(*page, Target { kind: Kind::Added, index: *index })
            }
            Edit::EditObjects { edits, .. } | Edit::Batch { edits, .. } => edits.iter().any(|e| self.blocks(e)),
            _ => false,
        }
    }
    pub(crate) fn start(&mut self, doc: &Document, page: usize, block: usize, b: &pdfcraft_engine::TextBlock) {
        let all = doc.text_lines(page);
        let lines: Vec<_> = b.lines.iter().filter_map(|&i| all.get(i).map(|l| (i, l.text.clone()))).collect();
        if lines.is_empty() || lines.len() != b.lines.len() {
            return;
        }
        let draft = lines.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>().join("\n");
        self.isolated = Some(Isolation {
            page,
            block,
            angle: b.rotation,
            font: b.base_font.clone(),
            size: b.size,
            lines,
            draft,
            focus: true,
            generation: doc.edit_generation(),
        });
    }
}
fn selected(s: &PageSession) -> Option<(usize, Vec<Target>)> {
    if let Some(sel) = s.objects.selection() {
        return Some(sel);
    }
    if let Some((p, index)) = s.content.selected {
        return Some((p, vec![Target { kind: Kind::Added, index }]));
    }
    if let Some(i) = &s.image_selection {
        return Some((i.page, vec![Target { kind: Kind::Image, index: i.index }]));
    }
    s.line_editor.as_ref().map(|e| (e.page, vec![Target { kind: Kind::Text, index: e.block }]))
}
fn change(s: &mut PageSession, doc: &Document, page: usize, targets: &[Target], unlock: bool) -> usize {
    if s.content.draft.is_some() || s.line_editor.as_ref().is_some_and(|e| e.has_changes()) {
        return 0;
    }
    let Ok(items) = doc.editable_objects(page) else { return 0 };
    let mut changed = 0;
    for item in items.into_iter().filter(|o| targets.contains(&o.target)) {
        if unlock != s.layers.locked(page, item.target) {
            continue;
        }
        if unlock {
            s.layers.locks.retain(|(p, o)| *p != page || o.target != item.target)
        } else {
            s.layers.locks.push((page, item))
        }
        changed += 1;
    }
    if changed > 0 {
        s.objects.clear();
        s.line_editor = None;
        s.pending_text_open = None;
        s.image_selection = None;
        s.content.selected = None;
        s.content.select_added = None;
    }
    changed
}
pub(crate) fn menu(ui: &mut egui::Ui, view: &mut crate::canvas::DocView, doc: &Document) {
    use craft::ui::{contract::Show as _, menu::MenuItem};
    let s = &mut view.session;
    let hit = s.menu_for.and_then(|(p, o)| target(o).map(|t| (p, t)));
    let sel = selected(s);
    let choice = match (sel, hit) {
        (Some((p, ts)), Some((q, t))) if p == q && ts.contains(&t) => Some((p, ts)),
        (_, Some((p, t))) => Some((p, vec![t])),
        (sel, _) => sel,
    };
    if let Some((p, ts)) = choice {
        for unlock in [false, true] {
            if !ts.iter().any(|&t| s.layers.locked(p, t) == unlock) {
                continue;
            }
            let (label, key) = if unlock { (tr("解锁", "Unlock"), "⇧⌘2") } else { (tr("锁定", "Lock"), "⌘2") };
            if MenuItem::new(label.to_string()).shortcut(key.to_string()).show(ui).ran {
                change(s, doc, p, &ts, unlock);
            }
        }
    }
}
pub(crate) fn frame(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let Some((i, id)) = app.active_ids() else { return };
    let ctx = ui.ctx().clone();
    let Some(doc) = app.session.get(id) else { return };
    let view = &mut app.views[i];
    if let Some(mut ed) = view.session.layers.isolated.take() {
        let mut apply = false;
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut rows = Vec::new();
        egui::Modal::new(egui::Id::unique("solo-rotated-text")).show(&ctx, |ui| {
            ui.set_width(480f32.min(ctx.content_rect().width() - 64.).max(150.));
            ui.heading(tr("单独编辑斜文字", "Edit rotated text"));
            ui.label(format!("{}   ·   {:.1} pt   ·   {:.1}°", ed.font, ed.size, ed.angle));
            ui.separator();
            let input = ui.add(
                egui::TextEdit::multiline(&mut ed.draft)
                    .font(egui::FontId::proportional(17.))
                    .desired_width(f32::INFINITY)
                    .desired_rows(ed.lines.len().clamp(3, 10)),
            );
            if ed.focus {
                input.request_focus();
                ed.focus = false;
            }
            rows = ed.draft.split('\n').map(str::to_owned).collect();
            let ok = rows.len() == ed.lines.len();
            if ok {
                ui.small(tr("仅修改所选文字，保留原角度和行位置。", "Only this text changes. Original line positions and angle are kept."));
            } else {
                ui.colored_label(Color32::from_rgb(220, 115, 40), format!("{} {}", tr("请保留原行数", "Keep original line count"), ed.lines.len()));
            }
            ui.horizontal(|ui| {
                apply = ui.add_enabled(ok, egui::Button::new(tr("完成", "Done"))).clicked();
                cancel |= ui.button(tr("取消", "Cancel")).clicked();
            });
        });
        if cancel {
            return;
        }
        if apply {
            if doc.edit_generation() != ed.generation || view.session.layers.locked(ed.page, Target { kind: Kind::Text, index: ed.block }) {
                app.notify_error(tr("文字已变化或被锁定，请重新选择", "Text changed or locked. Select again."));
                return;
            }
            // Preserve each original graphics state, including transforms inside BT/ET.
            let mut changes: Vec<_> = ed.lines.iter().zip(rows).filter(|((_, s), t)| s != t).map(|((n, _), t)| (*n, t)).collect();
            changes.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
            let edits: Vec<_> = changes.into_iter().map(|(line, text)| Edit::EditTextLine { page: ed.page, line, text }).collect();
            if edits.is_empty() || app.apply_edit(&ctx, Edit::Batch { label: "Edit rotated text".into(), edits }) {
                return;
            }
        }
        app.views[i].session.layers.isolated = Some(ed);
        return;
    }
    if app.quick_tool != QuickTool::EditText {
        return;
    }
    let mut toggle = None;
    for (page, o) in &view.session.layers.locks {
        let Some(xf) = view.page_xform(*page) else { continue };
        let r = xf.user_rect_f64(&doc.info, *page, o.rect);
        let clip = view.viewport_rect();
        if !clip.intersects(r) {
            continue;
        }
        let painter = ui.painter().with_clip_rect(clip);
        let blue = Color32::from_rgb(47, 113, 210);
        painter.rect_stroke(r, 2., Stroke::new(1., blue), egui::StrokeKind::Inside);
        let c = r.right_top() + vec2(-8., 8.);
        let badge = Rect::from_center_size(c, vec2(17., 17.));
        painter.rect_filled(badge, 4., blue);
        painter.circle_stroke(c - vec2(0., 2.), 3., Stroke::new(1.3, Color32::WHITE));
        painter.rect_filled(Rect::from_center_size(c + vec2(0., 2.), vec2(9., 6.)), 1., Color32::WHITE);
        if clip.contains(c)
            && ui.interact(badge, egui::Id::unique(("unlock", page, o.target)), egui::Sense::click()).on_hover_text(tr("解锁", "Unlock")).clicked()
        {
            toggle = Some((*page, vec![o.target], true));
        }
    }
    let current = view.current();
    let s = &mut view.session;
    let key = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key { key: egui::Key::Num2, pressed: true, repeat: false, modifiers: m, .. } if (m.command || m.mac_cmd) && !m.alt => {
                Some(m.shift)
            }
            _ => None,
        })
    });
    if let Some(unlock) = key
        && (!ctx.text_edit_focused() || s.line_editor.as_ref().is_some_and(|e| !e.has_changes()))
        && s.content.draft.is_none()
    {
        if let Some((p, ts)) = selected(s) {
            toggle = Some((p, ts, unlock))
        } else if unlock && let Some((p, _)) = s.layers.locks.iter().find(|(p, _)| *p == current) {
            toggle = Some((*p, s.layers.locks.iter().filter(|(q, _)| q == p).map(|(_, b)| b.target).collect(), true))
        }
    }
    if let Some((page, ts, unlock)) = toggle {
        let n = change(s, doc, page, &ts, unlock);
        if n > 0 {
            app.notify(format!("{} {n}", if unlock { tr("已解锁", "Unlocked") } else { tr("已锁定", "Locked") }));
            ctx.request_repaint();
        }
    }
}
// Derive the sloping hit polygon from the baseline and the height of the original rows.
pub(crate) fn quad(xf: &PageXform, info: &pdfcraft_render::DocInfo, page: usize, b: &pdfcraft_engine::TextBlock) -> Vec<Pos2> {
    let [x, y, r, t] = b.rect;
    let (s, c) = b.rotation.to_radians().sin_cos();
    let h = (b.size * (1.05 + 1.2 * b.rows.len().saturating_sub(1) as f64)).min((r - x).hypot(t - y));
    let w = (((r - x) - h * s.abs()) * c.abs() + ((t - y) - h * c.abs()) * s.abs()).max(b.size * 0.5);
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
        .into_iter()
        .map(|(a, z)| {
            crate::edit_text_ui::user_to_screen(xf, info, page, (x + r + a * w * c - z * h * s) * 0.5, (y + t + a * w * s + z * h * c) * 0.5)
        })
        .collect()
}
