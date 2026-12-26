use super::*;
use pdfcraft_engine::{AddedContent, BlockStyle, Edit, ObjectKind, ObjectTarget};

fn added(doc: &pdfcraft_engine::Document, page: usize, index: usize) -> Option<&AddedText> {
    match &doc.added().iter().filter(|a| a.page == page).nth(index)?.content {
        AddedContent::Text(t) => Some(t),
        _ => None,
    }
}

fn merge(summary: &mut Option<SelectionFormatting>, look: &AddedText, name: String) {
    if let Some(f) = summary {
        if f.font_shown != name {
            f.font_shown = tl!("Mixed").into();
        }
        f.size = f.size.filter(|s| (*s - look.size).abs() < 0.01);
        f.family = f.family.filter(|s| *s == look.family);
        f.bold = f.bold.filter(|s| *s == look.bold);
        f.italic = f.italic.filter(|s| *s == look.italic);
        f.color = f.color.filter(|s| *s == look.color);
    } else {
        *summary = Some(SelectionFormatting {
            font_shown: name,
            size: Some(look.size),
            family: Some(look.family),
            bold: Some(look.bold),
            italic: Some(look.italic),
            color: Some(look.color),
        });
    }
}

pub(crate) fn objects_panel(app: &mut PdfCraftApp, ui: &mut egui::Ui, i: usize) {
    let view = &app.views[i];
    let Some((page, targets)) = view.session.objects.selection() else { return };
    let Some(doc) = app.session.get(view.id) else { return };
    let blocks = doc.text_blocks(page);
    let lines = doc.text_lines(page);
    let mut summary = None;
    let mut first = None;
    let mut extras = Some(Extras::default());
    let mut count = 0;
    let sources: Vec<_> = doc.text_editor_fonts(page).into_iter().map(|f| (f.resource, f.face)).collect();
    for t in &targets {
        if t.kind == ObjectKind::Text
            && let Some(b) = blocks.get(t.index)
        {
            first.get_or_insert_with(|| crate::edit_text_ui::look_of(b));
            for line in b.lines.iter().filter_map(|&j| lines.get(j)) {
                let name = pdfcraft_engine::strip_subset_tag(&line.base_font);
                merge(&mut summary, &crate::edit_text_ui::look_of_line(line), display_family(name));
            }
            count += 1;
        } else if t.kind == ObjectKind::Added
            && let Some(look) = added(doc, page, t.index)
        {
            extras = None;
            let name = look
                .font_resource
                .as_ref()
                .and_then(|r| sources.iter().find(|(k, _)| k == r))
                .map_or_else(|| look.family.label().to_owned(), |(_, s)| display_family(s));
            merge(&mut summary, look, name);
            first.get_or_insert_with(|| look.clone());
            count += 1;
        }
    }
    let Some(look) = first else { return };
    if count < targets.len() {
        ui.small(if crate::i18n::current().code().starts_with("zh") {
            format!("仅修改其中 {count} 个文本对象")
        } else {
            format!("Formatting {count} text objects only")
        });
    }
    panel(app, ui, i, Target::Objects(look, extras), summary.as_ref(), &sources);
}

pub(crate) fn use_object_font(app: &mut PdfCraftApp, ctx: &egui::Context, i: usize, resource: String) {
    let change = FormatTextChange::HostFont(FontPick::Resource(resource).key());
    apply_objects(app, ctx, i, &[&change], None);
}

fn block_change(mut look: AddedText, changes: &[&FormatTextChange], color: Option<[f64; 3]>, actions: &mut AddedFontAction) -> BlockStyle {
    let mut style = BlockStyle { color, ..Default::default() };
    let mut extras = Extras::default();
    for change in changes {
        if let Some(special) = step(&mut look, Some(&mut extras), None, change) {
            match &special {
                Special::Size(v) => style.size = Some(*v),
                Special::Font(FontPick::Resource(r)) => style.resource = Some(r.clone()),
                Special::Font(FontPick::Family(f)) => style.family = Some((*f, look.bold, look.italic)),
                _ => {}
            }
            actions.take(&mut look, special);
        }
        match change {
            FormatTextChange::Character(CharacterChange::FauxBold(_) | CharacterChange::FauxItalic(_)) => {
                style.family = Some((look.family, look.bold, look.italic))
            }
            FormatTextChange::Character(CharacterChange::Underline(_)) => style.underline = Some(extras.underline),
            FormatTextChange::Character(CharacterChange::CharSpacing(_)) => style.char_spacing = Some(extras.char_spacing),
            FormatTextChange::Character(CharacterChange::HorizontalScale(_)) => style.scale = Some(extras.scale),
            FormatTextChange::Paragraph(ParagraphChange::Align(_)) => {
                style.align = Some(look.align);
                style.anchor_rows = true;
            }
            FormatTextChange::Paragraph(ParagraphChange::SpaceAfter(_)) => style.paragraph_spacing = Some(extras.paragraph_spacing),
            FormatTextChange::LineSpacing(_) if extras.line_spacing > 0. => style.line_spacing = Some(extras.line_spacing),
            _ => {}
        }
    }
    style
}

pub(super) fn apply_objects(app: &mut PdfCraftApp, ctx: &egui::Context, i: usize, changes: &[&FormatTextChange], color: Option<[f64; 3]>) {
    if app.active_ids().map(|(v, _)| v) != Some(i) {
        return;
    }
    let view = &app.views[i];
    let Some((page, targets)) = view.session.objects.selection() else { return };
    let Some(doc) = app.session.get(view.id) else { return };
    let blocks = doc.text_blocks(page);
    let mut edits = Vec::new();
    let mut actions = AddedFontAction::default();
    for ObjectTarget { kind, index } in targets {
        if kind == ObjectKind::Text
            && let Some(b) = blocks.get(index)
        {
            let mut style = block_change(crate::edit_text_ui::look_of(b), changes, color, &mut actions);
            // Growing a single label inside its old width wraps it into the next
            // selected row, which can merge the two before that row is edited.
            if let Some(size) = style.size
                && size > b.size && b.size > 0.0 && b.rows.len() == 1 && b.rotation.abs() < 0.01
            {
                style.width = Some((b.rect[2] - b.rect[0]) * size / b.size);
            }
            if style != BlockStyle::default() {
                edits.push(Edit::EditTextBlock { page, block: index, text: b.editor_text.clone(), style });
            }
        } else if kind == ObjectKind::Added
            && let Some(old) = added(doc, page, index)
        {
            let mut look = old.clone();
            for change in changes {
                if let Some(special) = step(&mut look, None, None, change) {
                    actions.take(&mut look, special);
                }
            }
            if let Some(rgb) = color {
                look.set_color(rgb);
                look.drop_stale_ink();
            }
            if &look != old {
                edits.push(Edit::UpdateContent { page, index, content: AddedContent::Text(look) });
            }
        }
    }
    if !edits.is_empty() {
        app.views[i].session.objects.retain_formatted();
        app.apply_edit(ctx, Edit::EditObjects { page, label: tl!("Format text").into(), edits });
    }
    actions.finish(ctx, app, Some(page));
}
