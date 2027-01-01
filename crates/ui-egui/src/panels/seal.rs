//! Stamp position is a fraction of the usable page after subtracting the physical stamp size.
use crate::PdfCraftApp;
use pdfcraft_engine::{Edit, SignatureImage};
use std::sync::Arc;

#[derive(Clone)]
struct Draft {
    image: Option<(Arc<egui::ColorImage>, egui::TextureHandle, egui::TextureHandle)>,
    original: Option<SignatureImage>,
    target: Option<(usize, u32)>,
    blend: pdfcraft_engine::ImageBlend,
    tone: Tone,
    zoom: f32,
    pan: Vec2,
    name_stamp: bool,
    angle: f64,
    // Pointer minus stamp centre, in unrotated page points for both drag surfaces.
    offset: egui::Vec2,
    live: bool,
    preview_page: Option<usize>,
    size: f64,
    multiply: bool,
    fixed: bool,
    all: bool,
    anchor: egui::Vec2,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            angle: 0.,
            offset: egui::Vec2::ZERO,
            live: false,
            preview_page: None,
            image: None,
            original: None,
            target: None,
            blend: pdfcraft_engine::ImageBlend::Multiply,
            tone: Tone::default(),
            zoom: 1.,
            pan: Vec2::ZERO,
            name_stamp: false,
            size: 4.2,
            multiply: true,
            fixed: false,
            all: false,
            anchor: egui::vec2(0.8, 0.8),
        }
    }
}

// Measure visible ink, not transparent padding or the white margins of a scan.
fn trim(image: SignatureImage) -> Result<SignatureImage, String> {
    let [w, h] = image.size();
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for (i, pixel) in image.rgba().chunks_exact(4).enumerate() {
        if pixel[3] > 15 && pixel[..3].iter().any(|&v| v < 235) {
            left = left.min(i % w);
            right = right.max(i % w + 1);
            top = top.min(i / w);
            bottom = bottom.max(i / w + 1);
        }
    }
    if right <= left || bottom <= top {
        return Err("图片中未找到可见印章".into());
    }
    let mut rgba = Vec::with_capacity((right - left) * (bottom - top) * 4);
    for y in top..bottom {
        rgba.extend_from_slice(&image.rgba()[(y * w + left) * 4..(y * w + right) * 4]);
    }
    SignatureImage::from_rgba((right - left) as u32, (bottom - top) as u32, rgba).map_err(|e| e.to_string())
}

fn decode_stamp(bytes: &[u8]) -> Result<SignatureImage, String> {
    match SignatureImage::from_bytes(bytes) {
        Ok(img) => Ok(img),
        Err(error) => {
            #[cfg(target_os = "macos")]
            {
                use std::{
                    io::Write,
                    process::{Command, Stdio},
                };
                if bytes.len() > 128 << 20 {
                    return Err("图片超过 128 MB".into());
                }
                let helper = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("PDFSoloImages");
                let mut child =
                    Command::new(helper).arg("--normalize-stamp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(bytes);
                }
                let output = child.wait_with_output().map_err(|e| e.to_string())?;
                if output.status.success() {
                    return SignatureImage::from_bytes(&output.stdout).map_err(|e| e.to_string());
                }
            }
            Err(error.to_string())
        }
    }
}

use craft::behavior::DropOperation;
use craft::ui::primitives::textures::TextureState;
use craft::ui::runtime::drag::{self, DropMark, DropTarget, DropZone, OsFiles};
use egui::{Color32, Id, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};

struct StampTarget(Rect);
impl DropTarget<OsFiles> for StampTarget {
    type Drop = OsFiles;
    fn accept(&self, files: &OsFiles, at: Pos2, _: DropOperation) -> Option<OsFiles> {
        (self.0.contains(at) && !files.files.is_empty()).then(|| files.clone())
    }
    fn mark(&self, _: &OsFiles) -> DropMark {
        DropMark::Into(self.0)
    }
}
fn tr(cn: &'static str, en: &'static str) -> &'static str {
    if crate::i18n::current().code().starts_with("zh") { cn } else { en }
}
fn load(app: &mut PdfCraftApp, ctx: &egui::Context, key: Id, mut d: Draft, bytes: &[u8]) {
    match decode_stamp(bytes).and_then(trim) {
        Ok(img) => {
            // Replace a preview in place. A committed stamp belongs to the PDF.
            if (!d.live && d.target.is_none()) || d.original.is_none() {
                d.preview_page = None;
                d.tone = Tone::default();
                d.angle = 0.;
                d.size = if d.name_stamp { 2. } else { 4.2 };
            }
            let position = d.preview_page.filter(|_| d.live || d.target.is_some()).and_then(|page| {
                let (_, id) = app.active_ids()?;
                let p = app.session.get(id)?.info.pages.get(page)?;
                let wh = vec2(p.width, p.height);
                Some((wh, d.center(wh)))
            });
            d.original = Some(img);
            if let Some((wh, center)) = position {
                d.place(wh, center);
            }
            d.refresh(ctx);
            d.live = true;
            ctx.data_mut(|m| {
                m.insert_temp(key, d);
                m.remove::<bool>(key.with("live"));
            });
            ctx.request_repaint();
        }
        Err(e) => app.notify_error(format!("导入印章失败：{e}")),
    }
}
const UV: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
#[derive(Clone, Copy, PartialEq)]
struct Tone {
    sharpen: f32,
    exposure: f32,
    saturation: f32,
    hue: f32,
    opacity: f32,
}

impl Default for Tone {
    fn default() -> Self {
        Self { sharpen: 0., exposure: 0., saturation: 0., hue: 0., opacity: 100. }
    }
}

// A small unsharp mask. Weight colour by coverage so hidden RGB in transparent
// pixels cannot create fringes. Only adjust coverage on already translucent edges.
pub(super) fn sharpen(rgba: &mut [u8], width: usize, amount: f32) {
    if amount <= 0. || width == 0 || width > rgba.len() / 4 { return }
    let stride = 4 * width;
    let height = rgba.len() / stride;
    let src = rgba.to_vec();
    let gain = amount.clamp(0., 100.) * 0.015;
    for (i, pixel) in rgba.chunks_exact_mut(4).take(width * height).enumerate() {
        let alpha = pixel[3];
        if alpha == 0 { continue }
        let (x, y) = (i % width, i / width);
        let at = i * 4;
        let mut sums = [0u32; 3];
        let mut weight = 0;
        for j in [
            if x > 0 { at - 4 } else { at },
            if x + 1 < width { at + 4 } else { at },
            if y > 0 { at - stride } else { at },
            if y + 1 < height { at + stride } else { at },
        ] {
            let a = u32::from(src[j + 3]);
            weight += a;
            for (sum, channel) in sums.iter_mut().zip(&src[j..j + 3]) {
                *sum += a * u32::from(*channel);
            }
        }
        let boost = |v: u8, mean: f32| (v as f32 + gain * (v as f32 - mean)).round() as u8;
        if weight > 0 {
            for (channel, sum) in pixel.iter_mut().zip(sums) {
                *channel = boost(*channel, sum as f32 / weight as f32);
            }
        }
        if alpha < 255 {
            pixel[3] = boost(alpha, weight as f32 * 0.25);
        }
    }
}

#[test]
fn sharpening_preserves_flat_ink_and_transparent_background() {
    let mut edge = [0, 0, 0, 0, 180, 30, 30, 160, 180, 30, 30, 255];
    let before = edge;
    sharpen(&mut edge, 3, 0.);
    assert_eq!(edge, before);
    sharpen(&mut edge, 3, 50.);
    assert_eq!(edge[..7], before[..7]);
    assert!(edge[7] > before[7]);
    assert_eq!(edge[8..], before[8..]);
    let mut photo = [80, 80, 80, 255, 160, 160, 160, 255];
    sharpen(&mut photo, 2, 40.);
    assert!(photo[0] < 80 && photo[4] > 160);
}

impl Tone {
    // Work from unpremultiplied source pixels every time. Scale the original alpha, preserving transparent edges.
    fn adjust(self, rgba: &mut [u8]) {
        if (Self { sharpen: 0., ..self }) == Self::default() {
            return;
        }
        let gain = (self.exposure / 2.2).exp2();
        let alpha = self.opacity.clamp(0., 100.) / 100.;
        for p in rgba.chunks_exact_mut(4) {
            p[3] = (f32::from(p[3]) * alpha).round() as u8;
            let [r, g, b] = [p[0] as f32, p[1] as f32, p[2] as f32];
            let max = r.max(g).max(b);
            let delta = max - r.min(g).min(b);
            let h = if delta == 0. {
                0.
            } else if max == r {
                (g - b) / delta
            } else if max == g {
                2. + (b - r) / delta
            } else {
                4. + (r - g) / delta
            };
            let hue = (h + self.hue / 60.).rem_euclid(6.);
            let chroma = (delta * (1. + self.saturation / 100.)).min(max);
            for (v, center) in p[..3].iter_mut().zip([0., 2., 4.]) {
                let dist = (hue - center).abs();
                *v = ((max - chroma * (dist.min(6. - dist) - 1.).clamp(0., 1.)) * gain).round() as u8;
            }
        }
    }
}

#[test]
fn tone_preserves_alpha_and_resets() {
    let mut sample = [255, 0, 0, 128, 255, 255, 255, 255];
    Tone::default().adjust(&mut sample);
    assert_eq!(sample[0], 255);
    Tone { hue: 120., ..Default::default() }.adjust(&mut sample);
    assert_eq!(sample, [0, 255, 0, 128, 255, 255, 255, 255]);
    Tone { saturation: -100., exposure: -1., ..Default::default() }.adjust(&mut sample);
    assert_eq!(sample[0], sample[1]);
    assert!(sample[0] < 255);
    Tone { opacity: 50., ..Default::default() }.adjust(&mut sample);
    assert_eq!((sample[3], sample[7]), (64, 128));
    Tone { opacity: 0., ..Default::default() }.adjust(&mut sample);
    assert_eq!((sample[3], sample[7]), (0, 0));
}

impl Draft {
    // Copy artwork and appearance only. Placement, view state and page scope belong to the destination.
    fn for_paste(&self) -> Self {
        Self {
            original: self.original.clone(),
            image: self.image.clone(),
            tone: self.tone,
            name_stamp: self.name_stamp,
            angle: self.angle,
            size: self.size,
            multiply: self.multiply,
            blend: self.blend,
            fixed: self.fixed,
            anchor: egui::vec2(0.5, 0.5),
            live: true,
            ..Self::default()
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let Some(img) = self.original.as_ref() else { return };
        let [w, h] = img.size();
        let stride = w.max(h).div_ceil(1024).max(1);
        let mut rgba = if stride == 1 {
            img.rgba().to_vec()
        } else {
            img.rgba().chunks_exact(w * 4).step_by(stride).flat_map(|row| row.chunks_exact(4).step_by(stride).flatten().copied()).collect()
        };
        sharpen(&mut rgba, w.div_ceil(stride), self.tone.sharpen);
        self.tone.adjust(&mut rgba);
        let pixels = egui::ColorImage::from_rgba_unmultiplied([w.div_ceil(stride), h.div_ceil(stride)], &rgba);
        let mut cutout = pixels.clone();
        for c in &mut cutout.pixels {
            *c = ink(*c, Color32::WHITE);
        }
        let source = Arc::new(pixels);
        self.image = Some((
            source.clone(),
            ctx.load_texture("seal", egui::ImageData::Color(source), egui::TextureOptions::LINEAR),
            ctx.load_texture("seal-ink", cutout, egui::TextureOptions::LINEAR),
        ));
        self.live = true;
    }

    fn geometry(&self) -> pdfcraft_engine::SealGeometry {
        let pixels = self.original.as_ref().map(SignatureImage::size).unwrap_or([1, 1]);
        pdfcraft_engine::SealGeometry::new(pixels, self.size * 72. / 2.54, self.angle)
    }
    fn dimensions(&self) -> Vec2 {
        self.geometry().size.map(|v| v as f32).into()
    }
    fn span(&self) -> Vec2 {
        self.geometry().bounds.map(|v| v as f32).into()
    }
    fn center(&self, wh: Vec2) -> Vec2 {
        let free = (wh - self.span()).max(Vec2::ZERO);
        wh * 0.5 + free * (self.anchor - Vec2::splat(0.5))
    }
    fn place(&mut self, wh: Vec2, center: Vec2) {
        let span = self.span();
        self.anchor = ((center - span * 0.5) / (wh - span).max(Vec2::splat(0.001))).clamp(Vec2::ZERO, Vec2::splat(1.));
        self.live = true;
    }
    fn drag_to(&mut self, wh: Vec2, pointer: Vec2) {
        self.place(wh, pointer - self.offset);
    }
    fn paint(&self, painter: &egui::Painter, center: Pos2, scale: f32, turn: u16, blend: Option<egui::TextureHandle>) {
        if let Some((_, plain, _)) = &self.image {
            let tex = blend.as_ref().unwrap_or(plain);
            let mut mesh = egui::Mesh::with_texture(tex.id());
            mesh.add_rect_with_uv(Rect::from_center_size(center, self.dimensions() * scale), UV, Color32::WHITE);
            mesh.rotate(egui::emath::Rot2::from_angle((self.angle as f32 + turn as f32).to_radians()), center);
            painter.add(egui::Shape::mesh(mesh));
        }
    }
}
#[test]
fn stamp_drag_preserves_grab_point_across_views_and_clamps_to_page() {
    let wh = vec2(600., 800.);
    let mut stamp = Draft { angle: 25., offset: vec2(9., -12.), ..Default::default() };
    for rot in [0, 90, 180, 270] {
        let size = if rot % 180 == 0 { wh } else { vec2(wh.y, wh.x) };
        let rect = Rect::from_min_size(pos2(17., 39.), size * 1.75);
        let xf = crate::canvas::PageXform { rect, rot, pw: wh.x, ph: wh.y };
        let pointer = xf.norm_to_screen(0.4, 0.6);
        let (u, v) = xf.screen_to_norm(pointer);
        stamp.drag_to(wh, vec2(u, v) * wh);
        let preview_scale = 0.25;
        let preview = stamp.center(wh) * preview_scale;
        assert!((preview - vec2(231., 492.) * preview_scale).length() < 0.001);
        stamp.drag_to(wh, vec2(95., 75.) / preview_scale);
        let pos = stamp.center(wh) / wh;
        assert!(xf.norm_to_screen(pos.x, pos.y).distance(xf.norm_to_screen(371. / 600., 312. / 800.)) < 0.001);
    }
    stamp.drag_to(wh, vec2(-100., 900.));
    assert_eq!(stamp.anchor, vec2(0., 1.));
}

pub(crate) fn drop_id() -> Id {
    Id::unique("solo-window-drop")
}
fn stamp_key(id: pdfcraft_engine::DocId) -> Id {
    Id::unique(("solo-stamp", format!("{id:?}")))
}

pub(crate) fn overlay(app: &PdfCraftApp, ui: &egui::Ui) {
    let Some((i, id)) = app.active_ids() else { return };
    let key = stamp_key(id);
    // Only the visible stamp panel enables the overlay. Read the same draft
    // the panel writes, including an image dropped during this pass.
    let Some(mut d) = ui.ctx().data_mut(|m| {
        m.remove_temp::<bool>(key.with("live"))?;
        m.get_temp::<Draft>(key)
    }).filter(|d| (d.live || d.target.is_some()) && d.image.is_some()) else { return };
    let Some(doc) = app.session.get(id) else { return };
    let view = &app.views[i];
    let clip = view.viewport_rect();
    for placed in &view.session.placed {
        if !d.all && placed.page != d.preview_page.unwrap_or_else(|| view.current()) {
            continue;
        }
        let Some(p) = doc.info.pages.get(placed.page) else { continue };
        let Some(xf) = view.page_xform(placed.page) else { continue };
        let wh = vec2(p.width, p.height);
        if wh.x <= 0. || wh.y <= 0. { continue }
        let to_page = |pos| {
            let (x, y) = xf.screen_to_norm(pos);
            vec2(x, y) * wh
        };
        let pos = d.center(wh);
        let corner = |v: Vec2| xf.norm_to_screen(v.x / wh.x, v.y / wh.y);
        let half = d.span() * 0.5;
        let bounds = Rect::from_two_pos(corner(pos - half), corner(pos + half)).intersect(clip).intersect(placed.rect);
        if !bounds.is_positive() { continue }
        let response = ui.interact(bounds, key.with(("canvas-move", placed.page)), Sense::click_and_drag());
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(at) = response.interact_pointer_pos()
        {
            if response.drag_started() {
                let start = ui.input(|input| input.pointer.press_origin()).unwrap_or(at);
                d.offset = to_page(start) - pos;
            }
            d.drag_to(wh, to_page(at));
            ui.ctx().data_mut(|m| m.insert_temp(key, d.clone()));
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            ui.ctx().request_repaint();
        }
        if !d.live { continue }
        if let Some((index, _)) = d.target {
            // Hide only the old placement, using a page rendered without that item.
            let Some(background) = d.background(app, ui.ctx(), placed.page) else { continue };
            let Some(item) = doc.added().iter().filter(|a| a.page == placed.page).nth(index) else { continue };
            let [x, y, r, t] = item.content.rect().map(|v| v as f32);
            let old = Rect::from_two_pos(corner(vec2(x, wh.y - t)), corner(vec2(r, wh.y - y))).expand(1.);
            let painter = ui.painter().with_clip_rect(old.intersect(clip).intersect(placed.rect));
            let mut mesh = egui::Mesh::with_texture(background.id());
            mesh.add_rect_with_uv(Rect::from_center_size(placed.rect.center(), wh * xf.zoom()), UV, Color32::WHITE);
            mesh.rotate(egui::emath::Rot2::from_angle((view.view.rotation as f32).to_radians()), placed.rect.center());
            painter.add(egui::Shape::mesh(mesh));
        }
        let center = corner(d.center(wh));
        let scale = if view.view.rotation % 180 == 0 { placed.rect.width() } else { placed.rect.height() } / p.width;
        d.paint(
            &ui.painter().with_clip_rect(clip.intersect(placed.rect)),
            center,
            scale,
            view.view.rotation,
            d.preview(app, ui.ctx(), placed.page, false),
        );
    }
}
fn header(ui: &mut egui::Ui, key: Id) -> bool {
    let mut open = ui.ctx().data_mut(|m| m.get_temp::<bool>(key)).unwrap_or(false);
    let t = crate::home::desk::skin(ui.visuals().dark_mode);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    let w = (r.width() - 4.) * 0.5;
    for (i, (s, ic)) in [(tr("文字", "Text"), 31), (tr("盖章", "Stamp"), 9)].into_iter().enumerate() {
        let part = Rect::from_min_size(r.min + vec2((w + 4.) * i as f32, 0.), vec2(w, 32.));
        if crate::home::desk::button(ui, part, ic, s, t, if open == (i == 1) { 1 } else { 3 }) {
            open = i == 1;
            ui.ctx().data_mut(|m| m.insert_temp(key, open));
        }
    }
    open
}
type Selection = (u64, Option<(usize, usize, bool)>);

/// Follow the editor's own hit testing so a shared image, another page or an
/// overlapping object cannot accidentally become the target of a stamp edit.
pub(crate) fn follow_selection(app: &mut PdfCraftApp, ctx: &egui::Context) {
    use pdfcraft_engine::ObjectKind;
    let Some((i, id)) = app.active_ids() else { return };
    let view = &app.views[i];
    let Some(doc) = app.session.get(id) else { return };
    let key = stamp_key(id);
    let selection_key = key.with("selected-seal");
    let session = &view.session;
    let selected = if let Some((page, targets)) = session.objects.selection() {
        match targets.as_slice() {
            [t] if matches!(t.kind, ObjectKind::Image | ObjectKind::Added) => Some((page, t.index, t.kind == ObjectKind::Image)),
            _ => None,
        }
    } else {
        session.content.selected.map(|(p, i)| (p, i, false)).or_else(|| session.image_selection.as_ref().map(|s| (s.page, s.index, true)))
    };
    let state = (doc.edit_generation(), selected);
    let click = ctx.input(|i| {
        i.pointer.interact_pos().filter(|&p| i.pointer.primary_clicked() && !i.modifiers.any() && view.viewport_rect().contains(p))
    });
    let last = ctx.data(|m| m.get_temp::<Selection>(selection_key));
    if click.is_none() && last == Some(state) { return }
    let draft = ctx.data(|m| m.get_temp::<Draft>(key));
    if draft.as_ref().is_some_and(|d| d.live) { return }
    ctx.data_mut(|m| m.insert_temp(selection_key, state));
    // The image tool deliberately clicks through transparent pixels. An editable
    // stamp can also be picked by its empty centre, using the displayed page basis.
    let hit = || {
        let at = click?;
        if !matches!(app.quick_tool, crate::QuickTool::EditText | crate::QuickTool::Select) || session.objects.count() > 1 {
            return None;
        }
        let page = session.placed.iter().find(|p| p.rect.contains(at))?.page;
        let (u, v) = view.page_xform(page)?.screen_to_norm(at);
        let info = doc.info.pages.get(page)?;
        let x = f64::from(u * info.width);
        let y = f64::from((1. - v) * info.height);
        doc.added().iter().filter(|a| a.page == page).enumerate().filter_map(|(index, item)| {
            let [left, bottom, right, top] = item.content.rect();
            (x >= left && x <= right && y >= bottom && y <= top).then_some((page, index, false))
        }).last()
    };
    let previous = || {
        let d = draft.as_ref()?;
        let (index, stream) = d.target?;
        let page = d.preview_page?;
        let item = doc.added().iter().filter(|a| a.page == page).nth(index)?;
        (click.is_none() && last.is_some_and(|s| s.0 != state.0) && item.obj.num == stream).then_some((page, index, false))
    };
    let load = || {
        let (page, index, bitmap) = selected.or_else(hit).or_else(previous)?;
        let index = if bitmap { doc.added_image_index(page, index)? } else { index };
        let item = doc.added().iter().filter(|a| a.page == page).nth(index)?;
        let pdfcraft_engine::AddedContent::Image(img) = &item.content else { return None };
        let settings = doc.seal_settings(page, index)?;
        let source = SignatureImage::from_bytes(&settings.source).ok()?;
        let [exposure, saturation, hue, opacity] = settings.tone;
        let [x, y, right, top] = img.rect;
        let p = doc.info.pages.get(page)?;
        let wh = vec2(p.width, p.height);
        let bounds = pdfcraft_engine::SealGeometry::new(source.size(), 1., settings.angle).bounds;
        let mut d = Draft {
            original: Some(source), target: Some((index, item.obj.num)), preview_page: Some(page),
            angle: settings.angle, tone: Tone { sharpen: settings.sharpen, exposure, saturation, hue, opacity },
            size: (right - x) / bounds[0] * 2.54 / 72., name_stamp: settings.name_stamp,
            blend: settings.blend, multiply: settings.blend == pdfcraft_engine::ImageBlend::Multiply,
            ..Draft::default()
        };
        d.place(wh, vec2(((right + x) * 0.5) as f32, wh.y - ((top + y) * 0.5) as f32));
        d.refresh(ctx);
        d.live = false;
        Some(d)
    };
    if let Some(d) = load() {
        ctx.data_mut(|m| {
            m.insert_temp(key, d);
            m.insert_temp(key.with("header"), true);
        });
        if app.mode != crate::Mode::Edit { app.switch_mode(ctx, crate::Mode::Edit, true); }
        ctx.request_repaint();
    } else if draft.is_some_and(|d| d.target.is_some()) {
        ctx.data_mut(|m| {
            m.remove::<Draft>(key);
            if selected.is_some() { m.insert_temp(key.with("header"), false); }
        });
    }
}

pub(super) fn panel(app: &mut PdfCraftApp, ui: &mut egui::Ui) -> bool {
    let Some((i, id)) = app.active_ids() else { return false };
    let key = stamp_key(id);
    let mut d = ui.ctx().data_mut(|m| m.get_temp::<Draft>(key)).unwrap_or_default();
    let dark = match app.theme_preference {
        craft::theme::ModeChoice::Dark => true,
        craft::theme::ModeChoice::Light => false,
        _ => ui.visuals().dark_mode,
    };
    let mut expanded = false;
    let mut pick = false;
    let mut apply = false;
    let mut drop = None;
    ui.scope(|ui| {
        *ui.visuals_mut() = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        ui.visuals_mut().override_text_color = Some(if dark { Color32::from_gray(238) } else { Color32::from_gray(38) });
        if !header(ui, key.with("header")) {
            return;
        }
        expanded = true;
        let theme = crate::home::desk::skin(dark);
        ui.visuals_mut().selection.bg_fill = theme.active;
        ui.visuals_mut().selection.stroke = Stroke::new(1., theme.blue);
        ui.visuals_mut().widgets.inactive.weak_bg_fill = theme.soft;
        ui.spacing_mut().item_spacing = vec2(5., 8.);
        ui.spacing_mut().interact_size.y = 25.;
        ui.spacing_mut().button_padding = vec2(8., 4.);
        let widgets = &mut ui.visuals_mut().widgets;
        for w in [&mut widgets.inactive, &mut widgets.active, &mut widgets.hovered, &mut widgets.open, &mut widgets.noninteractive] {
            w.corner_radius = egui::CornerRadius::same(5);
            w.expansion = 0.;
        }
        ui.add_space(4.);
        let (r, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 45.), Sense::click());
        let zone = DropZone::new(ui.layer_id(), r.intersect(ui.clip_rect()));
        drop = drag::zone_target(ui, hit.id, zone, &StampTarget(zone.rect()));
        // When the OS delivers a drop in a single frame, the window may take it
        // before the panel has registered its more specific drop zone.
        let host = craft::ui::runtime::windows::WindowHost::of(ui.ctx());
        let event_pos = ui.input(|i| {
            i.events.iter().rev().find_map(|e| match e {
                egui::Event::PointerMoved(p) => Some(*p),
                _ => None,
            })
        });
        let at = event_pos.or_else(|| host.pointer_in(ui.ctx().viewport_id())).or_else(|| ui.input(|i| i.pointer.latest_pos()));
        if at.is_some_and(|p| zone.rect().contains(p))
            && !app.modal_open()
            && let Some(files) = ui.ctx().data_mut(|m| m.remove_temp::<OsFiles>(drop_id()))
        {
            drop = Some(files);
        }
        let hover = hit.hovered() || drag::winning(ui.ctx(), hit.id, 0);
        let ink = if dark { Color32::from_rgb(140, 193, 255) } else { Color32::from_rgb(22, 93, 186) };
        ui.painter().rect_filled(r, 5., if hover { theme.active } else { theme.soft });
        let b = r.shrink(1.);
        ui.painter().extend(egui::Shape::dashed_line(
            &[b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()],
            Stroke::new(if hover { 2. } else { 1. }, ink),
            5.,
            3.,
        ));
        let replacing = (d.live || d.target.is_some()) && d.original.is_some();
        let prompt = if replacing {
            tr("替换印章", "Replace stamp")
        } else {
            tr("＋ 拖入印章图片，或点击添加", "+ Drop or choose image")
        };
        let text = if replacing && r.width() >= 200. {
            tr("替换印章 · 保留角度和位置", "Replace stamp · Keep placement")
        } else if !replacing && r.width() < 165. {
            tr("＋ 拖入或点击添加", "＋ Drop or add")
        } else {
            prompt
        };
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(12.), ink);
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, prompt));
        pick = hit.clicked();
        let clipboard = Id::unique("solo-stamp-clipboard");
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
            let button = |text| egui::Button::new(text).min_size(vec2(width, 28.)).corner_radius(7);
            if ui.add_enabled(d.original.is_some(), button(tr("复制印章", "Copy stamp"))).clicked() {
                ui.ctx().data_mut(|m| m.insert_temp(clipboard, d.for_paste()));
                app.notify(tr("印章和参数已复制，可在其他文档的盖章面板粘贴", "Stamp copied. Paste it in another document’s stamp panel."));
            }
            let available = ui.ctx().data(|m| m.get_temp::<Draft>(clipboard).is_some());
            if ui.add_enabled(available, button(tr("粘贴印章", "Paste stamp"))).clicked()
                && let Some(copy) = ui.ctx().data(|m| m.get_temp::<Draft>(clipboard))
            {
                d = copy;
                app.notify(tr("请拖动印章对齐位置，再确认盖章", "Position the stamp before applying it."));
            }
        });
        // A committed stamp is now page content. Keep its settings available
        // for explicit copying, but never reactivate it by dragging the preview.
        if d.original.is_some() && !d.live && d.target.is_none() {
            ui.small(if d.fixed {
                tr("印章已固定。要重新定位，请先撤销盖章。", "Stamp merged. Undo the stamp to reposition it.")
            } else {
                tr("已盖章。请在正文中拖动印章，粘贴可新增一枚。", "Drag the stamp on the page to move it. Paste to add another.")
            });
            if ui.button(tr("清除面板印章", "Clear panel")).clicked() {
                d = Draft::default();
            }
            return;
        }
        if d.target.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr("编辑已盖印章", "Edit stamp"));
                if ui.button(tr("新增印章", "New stamp")).clicked() {
                    d = Draft::default();
                }
            });
        }
        let prev = d.clone();
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 5.) / 2.;
            for (name_stamp, label) in [(false, tr("常规章", "Standard")), (true, tr("人名章", "Name stamp"))] {
                if ui.add_sized([width, 30.], egui::Button::new(label).selected(d.name_stamp == name_stamp).corner_radius(7)).clicked() && d.name_stamp != name_stamp
                {
                    d.name_stamp = name_stamp;
                    d.size = if name_stamp { 2. } else { 4.2 };
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized([68., 23.], egui::Label::new(tr("长边", "Long edge")));
            ui.add_sized([85., 23.], egui::DragValue::new(&mut d.size).speed(0.01).range(0.1..=50.).fixed_decimals(2).suffix(" cm"));
        });
        if d.original.is_some() {
            let [w, h] = d.geometry().size.map(|pt| pt * 2.54 / 72.);
            ui.small(format!("{}  {w:.2} × {h:.2} cm", tr("等比缩放", "Keep proportions")));
        } else if d.name_stamp {
            ui.small(tr("建议长边 1.5–2.5 厘米", "Suggested 1.5–2.5 cm"));
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([68., 23.], egui::Label::new(tr("旋转角度", "Angle")));
            ui.add_sized([85., 23.], egui::DragValue::new(&mut d.angle).speed(0.2).range(-180.0..=180.).fixed_decimals(1).suffix("°"));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("回正", "Reset")).clicked() {
                d.angle = 0.;
            }
            if ui.button(tr("随机旋转 ±15°", "Random ±15°")).clicked() {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().subsec_nanos();
                d.angle = (f64::from(t % 301) - 150.) / 10.;
            }
        });
        if d.original.is_some() {
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong(tr("印章调色", "Stamp color"));
                if ui.button(tr("重置调色", "Reset color")).clicked() {
                    d.tone = Tone::default();
                }
            });
            for (label, v, min, max, step, unit) in [
                (tr("曝光", "Exposure"), &mut d.tone.exposure, -2., 2., 0.05, " EV"),
                (tr("饱和度", "Saturation"), &mut d.tone.saturation, -100., 100., 1., "%"),
                (tr("色相", "Hue"), &mut d.tone.hue, -180., 180., 1., "°"),
                (tr("锐化", "Sharpen"), &mut d.tone.sharpen, 0., 100., 1., "%"),
                (tr("不透明度", "Opacity"), &mut d.tone.opacity, 0., 100., 1., "%"),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized([65., 23.], egui::Label::new(label));
                    ui.spacing_mut().slider_width = (ui.available_width() - 78.).max(38.);
                    ui.add(egui::Slider::new(v, min..=max).step_by(step).suffix(unit));
                });
            }
            if d.tone != prev.tone {
                d.refresh(ui.ctx());
            }
        }
        ui.separator();
        if d.target.is_some() {
            if let Some(mode) = crate::properties_panel::blend_row(ui, d.blend, true) {
                d.blend = mode;
                d.multiply = mode == pdfcraft_engine::ImageBlend::Multiply;
                d.live = true;
            }
        } else {
            ui.label(egui::RichText::new(tr("叠放方式", "Layering")).strong());
            let w = (ui.available_width() - 6.) / 2.;
            ui.horizontal(|ui| {
                for (value, label) in [(false, tr("置于顶层", "On top")), (true, tr("正片叠底", "Multiply"))] {
                    if ui.add_sized([w, 28.], egui::Button::new(label).selected(d.multiply == value).corner_radius(7)).clicked() {
                        d.multiply = value;
                        d.blend = if value { pdfcraft_engine::ImageBlend::Multiply } else { pdfcraft_engine::ImageBlend::Normal };
                    }
                }
            });
            ui.checkbox(&mut d.all, tr("盖在每一页", "All pages"));
            ui.checkbox(&mut d.fixed, tr("固定在页面内“焊死”", "Merge into page"));
            if d.fixed {
                ui.small(tr("合入页面，减少误移动。证书签名请使用“电子签名”。", "Merge as artwork. Use E-Sign for certificates."));
            }
        }
        if d.image.is_none() {
            return;
        }
        let view = &app.views[i];
        let current = d.target.and(d.preview_page).unwrap_or_else(|| view.current());
        let Some(p) = app.session.get(id).and_then(|doc| doc.info.pages.get(current)) else { return };
        let wh = vec2(p.width, p.height);
        if (d.angle, d.size, d.all, d.multiply) != (prev.angle, prev.size, prev.all, prev.multiply) {
            d.live = true;
            d.place(wh, prev.center(wh));
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.strong(tr("位置预览", "Preview"));
            ui.label(format!("{:.0}%", d.zoom * 100.));
            if ui.button(tr("适合页面", "Fit page")).clicked() {
                d.zoom = 1.;
                d.pan = Vec2::ZERO;
            }
        });
        let scale = ((ui.available_width() - 16.).max(1.) / wh.x).min(300. / wh.y);
        ui.small(tr("可在主画布或下方预览中拖动印章，位置同步。", "Drag the stamp on the page or in the preview. Both stay in sync."));
        ui.small(tr("滚轮缩放 · 中键平移 · 左键定位 · 蓝点旋转", "Scroll to zoom · Middle drag to pan · Drag to move · Blue handle to rotate"));
        let (preview, resp) = ui.allocate_exact_size(vec2(ui.available_width(), wh.y * scale + 16.), Sense::click_and_drag());
        ui.painter().rect_filled(preview, 7., theme.soft);
        if resp.hovered()
            && let Some(at) = ui.input(|i| i.pointer.hover_pos())
        {
            let steps = ui.input_mut(|input| {
                input.smooth_scroll_delta.y = 0.;
                input
                    .events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { delta, .. } if delta.y != 0. => Some(delta.y.signum()),
                        _ => None,
                    })
                    .sum::<f32>()
            });
            if steps != 0. {
                let old = d.zoom;
                d.zoom = (old + steps * 0.1).clamp(1., 8.);
                let focus = at - preview.center();
                d.pan = focus - (focus - d.pan) * (d.zoom / old);
                ui.ctx().request_repaint();
            }
        }
        let scale = scale * d.zoom;
        let bound = (wh * scale - preview.size() + Vec2::splat(16.)).max(Vec2::ZERO) * 0.5;
        if ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle)
            && i.pointer.press_origin().is_some_and(|p| preview.contains(p))) {
            d.pan += ui.input(|i| i.pointer.delta());
        }
        d.pan = d.pan.clamp(-bound, bound);
        let page = Rect::from_center_size(preview.center() + d.pan, wh * scale);
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(preview).intersect(page));
        painter.rect_filled(page, 1., Color32::WHITE);
        if d.target.is_some() {
            if let Some(bg) = d.background(app, ui.ctx(), current) {
                painter.image(bg.id(), page, UV, Color32::from_white_alpha(136));
            }
        } else if let Some(placed) = view.session.placed.iter().find(|v| v.page == current)
            && let TextureState::Ready(t) = &placed.picture
        {
            let mut mesh = egui::Mesh::with_texture(t.id);
            let size = if view.view.rotation % 180 == 0 { page.size() } else { vec2(page.height(), page.width()) };
            mesh.add_rect_with_uv(Rect::from_center_size(page.center(), size), UV, Color32::from_white_alpha(136));
            mesh.rotate(egui::emath::Rot2::from_angle(-(view.view.rotation as f32).to_radians()), page.center());
            painter.add(egui::Shape::mesh(mesh));
        }
        if !dark {
            painter.rect_stroke(page, 1., Stroke::new(1., Color32::from_gray(205)), egui::StrokeKind::Inside);
        }
        let center = page.min + d.center(wh) * scale;
        let half = d.dimensions() * (scale / 2.);
        let radius = half.y;
        let handle = |a: f64| center + Vec2::angled(a.to_radians() as f32 - std::f32::consts::FRAC_PI_2) * (radius - 4.).max(2.);
        let knob = ui.interact(Rect::from_center_size(handle(d.angle), Vec2::splat(14.)).intersect(preview), key.with("turn"), Sense::drag());
        if knob.dragged_by(egui::PointerButton::Primary)
            && let Some(at) = knob.interact_pointer_pos()
        {
            d.angle = f64::from(((at - center).angle().to_degrees() + 270.).rem_euclid(360.) - 180.);
            d.place(wh, (center - page.min) / scale);
        } else if (resp.clicked() || resp.dragged_by(egui::PointerButton::Primary))
            && let Some(at) = resp.interact_pointer_pos()
        {
            if resp.drag_started() || resp.clicked() {
                let start = ui.input(|v| v.pointer.press_origin()).unwrap_or(at);
                let local = egui::emath::Rot2::from_angle(-d.angle.to_radians() as f32) * (start - center);
                d.offset = if !resp.clicked() && local.x.abs() <= half.x && local.y.abs() <= half.y { (start - center) / scale } else { Vec2::ZERO };
            }
            d.drag_to(wh, (at - page.min) / scale);
        }
        let center = page.min + d.center(wh) * scale;
        d.paint(&painter, center, scale, 0, d.preview(app, ui.ctx(), current, true));
        let knob_pos = center + Vec2::angled(d.angle.to_radians() as f32 - std::f32::consts::FRAC_PI_2) * (radius - 4.).max(2.);
        painter.circle(knob_pos, 4., ink, Stroke::new(1., Color32::WHITE));
        if resp.clicked() || resp.dragged_by(egui::PointerButton::Primary) || knob.dragged_by(egui::PointerButton::Primary) {
            d.live = true;
            ui.ctx().request_repaint();
        }
        if d.target.is_some() {
            ui.small(tr("松开即应用，原位更新已盖印章。", "Release to update the existing stamp."));
            apply = d.live && !ui.input(|i| i.pointer.primary_down());
            ui.ctx().data_mut(|m| m.insert_temp(key.with("live"), true));
            return;
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        if crate::home::desk::button(ui, Rect::from_min_size(row.min, vec2(36., 36.)), 26, tr("清除印章图片", "Clear image"), theme, 3) {
            d.image = None;
            d.original = None;
            d.live = false;
        } else {
            apply = crate::home::desk::button(
                ui,
                Rect::from_min_max(row.min + vec2(43., 0.), row.max),
                33,
                if d.all { tr("确认盖在每一页", "Stamp all pages") } else { tr("确认盖章", "Apply stamp") },
                theme,
                2,
            );
        }
        if d.live || apply {
            d.preview_page = Some(current);
        }
        if d.live && !apply {
            ui.small(tr("保存或导出时自动盖章，点垃圾桶取消", "Auto-apply on save or export. Clear to cancel."));
            ui.ctx().data_mut(|m| m.insert_temp(key.with("live"), true));
        }
    });
    if let Some(files) = drop {
        let data = files.files.first().and_then(|f| {
            f.bytes.as_ref().map(|v| v.to_vec()).or_else(|| {
                let path = f.path.as_ref()?;
                if path.metadata().ok()?.len() > 128 << 20 {
                    return None;
                }
                std::fs::read(path).ok()
            })
        });
        if let Some(data) = data {
            load(app, ui.ctx(), key, d, &data)
        } else {
            app.notify_error("无法读取印章图片".to_string());
        }
        return expanded;
    }
    if pick {
        let saved = d.clone();
        let title = if d.live || d.target.is_some() { tr("替换印章", "Replace stamp") } else { tr("导入印章图片", "Import stamp") };
        app.pick_image(title, move |app, ctx, _, bytes| load(app, ctx, key, saved, &bytes));
    }
    if apply && !apply_stamp(app, ui.ctx(), id, &mut d) && d.target.is_some() {
        d = Draft::default();
        ui.ctx().data_mut(|m| m.remove::<Selection>(key.with("selected-seal")));
    }
    ui.ctx().data_mut(|m| m.insert_temp(key, d));
    expanded
}
// A preview belongs to its document. Never send an inactive tab's stamp to the active editor.
pub(crate) fn commit_pending(app: &mut PdfCraftApp, ctx: &egui::Context, id: pdfcraft_engine::DocId) -> bool {
    let key = stamp_key(id);
    let Some(mut draft) = ctx.data(|m| m.get_temp::<Draft>(key)).filter(|d| d.live) else { return true };
    if !apply_stamp(app, ctx, id, &mut draft) {
        return false;
    }
    ctx.data_mut(|m| {
        m.insert_temp(key, draft);
        m.remove::<bool>(key.with("live"));
    });
    ctx.request_repaint();
    true
}

fn apply_stamp(app: &mut PdfCraftApp, ctx: &egui::Context, id: pdfcraft_engine::DocId, d: &mut Draft) -> bool {
    if !d.live {
        return true;
    }
    if d.tone.opacity == 0. && d.target.is_none() {
        *d = Draft::default();
        return true;
    }
    let Some((i, _)) = app.active_ids().filter(|(_, active)| *active == id) else {
        app.notify_error(tr("请切回待盖章的文档再保存", "Activate the document to apply its stamp before saving").to_owned());
        return false;
    };
    let (Some(bytes), Some(doc)) = (&d.original, app.session.get(id)) else { return false };
    let Some(page) = d.preview_page.filter(|&page| page < doc.info.pages.len()) else {
        app.notify_error(tr("请先预览印章位置", "Preview the stamp position first").to_owned());
        return false;
    };
    let mut pages = Vec::new();
    let [width, height] = d.geometry().bounds;
    for (index, p) in doc.info.pages.iter().enumerate() {
        if !d.all && index != page {
            continue;
        }
        let (w, h) = (f64::from(p.width) - width, f64::from(p.height) - height);
        if w < 0. || h < 0. {
            app.notify_error(format!("印章大于第 {} 页，请减小尺寸", index + 1));
            return false;
        }
        let x = w * f64::from(d.anchor.x);
        let y = h * (1. - f64::from(d.anchor.y));
        pages.push((index, [x, y, x + width, y + height]));
    }
    let before = doc.added().iter().filter(|a| a.page == page).count();
    let settings = pdfcraft_engine::SealSettings {
        source: bytes.bytes().clone(),
        sharpen: d.tone.sharpen,
        tone: [d.tone.exposure, d.tone.saturation, d.tone.hue, d.tone.opacity],
        name_stamp: d.name_stamp,
        angle: d.angle,
        blend: d.blend,
    };
    let bytes = if d.tone == Tone::default() {
        bytes.bytes().clone()
    } else {
        let [w, h] = bytes.size();
        let mut rgba = bytes.rgba().to_vec();
        sharpen(&mut rgba, w, d.tone.sharpen);
        d.tone.adjust(&mut rgba);
        match SignatureImage::from_rgba(w as u32, h as u32, rgba) {
            Ok(image) => image.bytes().clone(),
            Err(err) => {
                app.notify_error(err.to_string());
                return false;
            }
        }
    };
    let edit = Edit::PlaceSeal { pages, name: "seal.png".into(), bytes, settings, replace: d.target, fixed: d.fixed };
    if !app.apply_edit(ctx, edit) {
        return false;
    }
    d.live = false;
    let before = d.target.map_or(before, |(index, _)| index);
    if !d.fixed && app.views[i].current() == page {
        app.views[i].session.content.selected = Some((page, before));
        app.views[i].session.content.select_added = Some((page, before));
    }
    true
}
// Split white out of premultiplied ink. Source-over then gives exactly
// dst*(1-alpha+src) with no opaque patch around the stamp.
fn ink(src: Color32, bg: Color32) -> Color32 {
    let [r, g, b, a] = src.to_array();
    let white = r.min(g).min(b).min(a);
    let mul = |v: u8, d: u8| ((u16::from(v - white) * u16::from(d) + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(mul(r, bg.r()), mul(g, bg.g()), mul(b, bg.b()), a - white)
}

#[derive(Clone)]
struct Sheet {
    key: Id,
    raster: Arc<std::sync::OnceLock<Option<egui::ColorImage>>>,
}
#[derive(Clone)]
struct Blend {
    key: Id,
    tex: egui::TextureHandle,
}
impl Draft {
    fn sheet(&self, app: &PdfCraftApp, ctx: &egui::Context, page: usize, faded: bool) -> Option<(Id, Sheet, Vec2)> {
        let (_, id) = app.active_ids()?;
        let doc = app.session.get(id)?;
        let p = doc.info.pages.get(page)?;
        let wh = vec2(p.width, p.height);

        let slot = Id::unique(("stamp-sheet", page % 6));
        let token = Id::unique((format!("{id:?}"), doc.edit_generation(), page, self.target, Arc::as_ptr(&doc.display) as usize));
        let sheet = ctx.data_mut(|m| m.get_temp::<Sheet>(slot));
        let Some(sheet) = sheet.filter(|s| s.key == token) else {
            // Keep a bounded number of rasters. Additional tiny visible pages use the cutout.
            if !faded && app.views[app.active_ids()?.0].current().abs_diff(page) > 2 {
                return None;
            }
            let raster = Arc::new(std::sync::OnceLock::new());
            ctx.data_mut(|m| m.insert_temp(slot, Sheet { key: token, raster: raster.clone() }));
            let without = match self.target {
                Some((index, _)) => Some(doc.added_content_preview(page, index).ok()?),
                None => None,
            };
            let bytes = doc.display.clone();
            let config = app.session.render_config(id).unwrap_or_default().on_screen();
            let scale = (2048. / wh.max_elem().max(1.)).min(3.);
            let wake = ctx.clone();
            let _ = std::thread::Builder::new().name("stamp-preview".into()).spawn(move || {
                use pdfcraft_render::{PageRenderer, RenderRequest, RequestKind};
                let out = if let Some(preview) = without {
                    let Ok(out) = preview.render_background(scale) else { return };
                    out
                } else {
                    PageRenderer::new(bytes, config).render(RenderRequest {
                        page,
                        scale,
                        kind: RequestKind::Pixels,
                        tile: None,
                        tag: 0,
                        preview: false,
                    })
                };
                let _ = raster.set(
                    (out.error.is_none() && out.width > 0 && out.height > 0)
                        .then(|| crate::canvas::texture_image([out.width as usize, out.height as usize], out.rgba)),
                );
                wake.request_repaint();
            });
            return None;
        };
        Some((slot, sheet, wh))
    }

    fn background(&self, app: &PdfCraftApp, ctx: &egui::Context, page: usize) -> Option<egui::TextureHandle> {
        let (slot, sheet, _) = self.sheet(app, ctx, page, true)?;
        let cache = slot.with("background");
        if let Some(old) = ctx.data(|m| m.get_temp::<Blend>(cache)).filter(|v| v.key == sheet.key) {
            return Some(old.tex);
        }
        let bg = sheet.raster.get()?.as_ref()?;
        let tex = ctx.load_texture("stamp-background", bg.clone(), egui::TextureOptions::LINEAR);
        ctx.data_mut(|m| m.insert_temp(cache, Blend { key: sheet.key, tex: tex.clone() }));
        Some(tex)
    }

    fn preview(&self, app: &PdfCraftApp, ctx: &egui::Context, page: usize, faded: bool) -> Option<egui::TextureHandle> {
        if !self.multiply {
            return None;
        }
        let (source, plain, cutout) = self.image.as_ref()?;
        let Some((slot, sheet, wh)) = self.sheet(app, ctx, page, faded) else { return Some(cutout.clone()) };
        let token = sheet.key;
        let center = self.center(wh);
        let Some(Some(bg)) = sheet.raster.get() else { return Some(cutout.clone()) };
        let key = token.with((plain.id(), center.x.to_bits(), center.y.to_bits(), self.angle.to_bits(), self.size.to_bits(), faded));
        let cache = slot.with(faded);
        if let Some(old) = ctx.data_mut(|m| m.get_temp::<Blend>(cache)).filter(|v| v.key == key) {
            return Some(old.tex);
        }
        let size = self.dimensions();
        let density = (size.max_elem() * bg.width() as f32 / wh.x).clamp(64., 768.) / size.max_elem();
        let grid = (size * density).round().max(Vec2::splat(1.));
        let (nx, ny) = (grid.x as usize, grid.y as usize);
        let turn = egui::emath::Rot2::from_angle(self.angle.to_radians() as f32);
        let mut pixels = Vec::with_capacity(nx * ny);
        for y in 0..ny {
            for x in 0..nx {
                let src = source[((2 * x + 1) * source.width() / (2 * nx), (2 * y + 1) * source.height() / (2 * ny))];
                if src == Color32::WHITE || src.a() == 0 {
                    pixels.push(Color32::TRANSPARENT);
                    continue;
                }
                let pt = (center + turn * ((vec2(x as f32 + 0.5, y as f32 + 0.5) / grid - Vec2::splat(0.5)) * size)) / wh;
                let dst =
                    bg[(((pt.x * bg.width() as f32) as usize).min(bg.width() - 1), ((pt.y * bg.height() as f32) as usize).min(bg.height() - 1))];
                let fade = |v: u8| 119 + ((u16::from(v) * 136 + 127) / 255) as u8;
                pixels.push(ink(src, if faded { Color32::from_rgb(fade(dst.r()), fade(dst.g()), fade(dst.b())) } else { dst }));
            }
        }
        let tex = ctx.load_texture("stamp-multiply", egui::ColorImage::new([nx, ny], pixels), egui::TextureOptions::LINEAR);
        ctx.data_mut(|m| m.insert_temp(cache, Blend { key, tex: tex.clone() }));
        Some(tex)
    }
}
