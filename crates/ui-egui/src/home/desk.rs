//! Local workbench. Keep the original start screen available for pinned folders and tools.
use crate::PdfCraftApp;
use egui::{Align2, Color32 as C, Context, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
pub(crate) fn tr(a: &'static str, b: &'static str) -> &'static str {
    if crate::i18n::current().code().starts_with("zh") { a } else { b }
}
pub(crate) fn dark(app: &PdfCraftApp, ui: &Ui) -> bool {
    match app.theme_preference {
        craft::theme::ModeChoice::Dark => true,
        craft::theme::ModeChoice::Light => false,
        _ => ui.visuals().dark_mode,
    }
}
#[derive(Clone, Copy)]
pub(crate) struct Skin {
    pub card: C,
    pub soft: C,
    pub ink: C,
    pub sub: C,
    pub line: C,
    pub active: C,
    pub blue: C,
    banner: C,
    nav: C,
}
pub(crate) fn skin(d: bool) -> Skin {
    let c = |n: u32| C::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
    if d {
        Skin {
            card: c(0x21262f),
            soft: c(0x16191f),
            ink: c(0xeff4ff),
            sub: c(0xb3bfd3),
            line: c(0x383e49),
            active: c(0x243e66),
            blue: c(0x88b5ff),
            banner: c(0x243853),
            nav: c(0x1c2028),
        }
    } else {
        Skin {
            card: C::WHITE,
            soft: c(0xf6f8fc),
            ink: c(0x192339),
            sub: c(0x5b6b84),
            line: c(0xdfe5ef),
            active: c(0xe4eeff),
            blue: c(0x2166eb),
            banner: c(0xe6efff),
            nav: c(0xf9fafe),
        }
    }
}
fn texture(ctx: &Context, k: &'static str, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let id = Id::unique(k);
    if let Some(tex) = ctx.data_mut(|m| m.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }
    let img = pdfcraft_engine::SignatureImage::from_bytes(bytes).ok()?;
    let tex = ctx.load_texture(k, egui::ColorImage::from_rgba_unmultiplied(img.size(), img.rgba()), egui::TextureOptions::LINEAR);
    ctx.data_mut(|m| m.insert_temp(id, tex.clone()));
    Some(tex)
}
pub(crate) fn icon(ui: &Ui, idx: usize, center: egui::Pos2, sz: f32, c: C) {
    if let Some(t) = texture(ui.ctx(), "solo.icons", include_bytes!("desk/icons.png")) {
        let x = (idx % 14) as f32;
        let y = (idx / 14) as f32;
        let uv = Rect::from_min_max(pos2((x + 0.1) / 14., (y + 0.1) / 4.), pos2((x + 0.9) / 14., (y + 0.9) / 4.));
        ui.painter().image(t.id(), Rect::from_center_size(center, vec2(sz, sz)), uv, c);
    }
}
pub(crate) fn brand(ui: &Ui, center: egui::Pos2) {
    if let Some(t) = texture(ui.ctx(), "solo.goose", include_bytes!("../../../../assets/app-icon/pdfsolo/app-256.png")) {
        let r = Rect::from_center_size(center, vec2(82., 82.));
        ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), C::WHITE);
    }
}
fn text(ui: &Ui, p: egui::Pos2, align: Align2, s: &str, sz: f32, c: C) {
    ui.painter().text(p, align, s, FontId::proportional(sz), c);
}
pub(crate) fn hit(ui: &mut Ui, r: Rect, s: &str) -> egui::Response {
    // Each row already reserves its height. A hit target inside it (e.g. the star at
    // the top of a card) must not move the next row back over the current one.
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let resp = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, s));
    resp
}
pub(crate) fn button(ui: &mut Ui, r: Rect, i: usize, s: &str, t: Skin, mode: u8) -> bool {
    let resp = hit(ui, r, s);
    let primary = mode == 2;
    let col = if primary {
        C::WHITE
    } else if mode == 1 {
        t.blue
    } else if mode == 3 {
        t.ink
    } else {
        t.sub
    };
    let bg = if primary {
        if resp.hovered() { C::from_rgb(25, 83, 219) } else { C::from_rgb(42, 107, 244) }
    } else if mode == 1 || resp.hovered() {
        t.active
    } else if mode == 3 {
        t.card
    } else {
        C::TRANSPARENT
    };
    ui.painter().rect_filled(r, 8., bg);
    if mode == 3 {
        ui.painter().rect_stroke(r, 8., Stroke::new(1., t.line), StrokeKind::Inside);
    }
    let compact = r.width() < 54.;
    let mid = if compact { r.center() } else { r.left_center() + vec2(21., 0.) };
    icon(ui, i, mid, 16., col);
    if compact {
        return resp.on_hover_text(s).clicked();
    }
    text(ui, mid + vec2(18., 0.), Align2::LEFT_CENTER, s, 13.5, col);
    resp.clicked()
}
#[derive(Clone, Default)]
struct State {
    tab: usize,
    query: String,
    grid: bool,
    reverse: bool,
    favs: Vec<String>,
    loaded: bool,
}
fn path() -> Option<std::path::PathBuf> {
    crate::settings::resolution().dir.as_ref().map(|d| d.join("favorite-pdfs.json"))
}
fn tools() -> [(&'static str, usize, C); 6 + cfg!(target_os = "macos") as usize] {
    [
        (tr("编辑 PDF", "Edit PDF"), 7, C::from_rgb(49, 117, 246)),
        (tr("图片转 PDF", "Images to PDF"), 8, C::from_rgb(247, 143, 39)),
        (tr("盖章", "Stamp"), 9, C::from_rgb(237, 73, 87)),
        (tr("组织页面", "Pages"), 10, C::from_rgb(134, 87, 237)),
        (tr("合并 PDF", "Merge PDF"), 11, C::from_rgb(22, 178, 133)),
        (tr("识别文字", "OCR"), 12, C::from_rgb(23, 154, 217)),
        #[cfg(target_os="macos")]
        (tr("压缩 PDF", "Compress PDF"), 11, C::from_rgb(15,155,167)),
    ]
}
pub(crate) fn choose(app: &mut PdfCraftApp, ctx: &Context, i: usize) {
    match i {
        1 | 6 if cfg!(target_os = "macos") => {
            let result = std::env::current_exe().and_then(|exe| std::process::Command::new(exe.with_file_name("PDFSoloImages")).args((i==6).then_some("--compress")).spawn());
            match result {
                Ok(mut child) => {
                    std::thread::spawn(move || {
                        let _ = child.wait();
                    });
                }
                Err(e) => app.notify_error(e.to_string()),
            }
        }
        2 if app.active.is_none() => {
            let request = craft::host::PickRequest::open("open").title(tr("选择要盖章的 PDF", "Open PDF to stamp"));
            app.pick_file(request, None, |app, ctx, picked| app.open_picked_then(ctx, picked, "solo.stamp"));
        }
        2 => {
            app.execute(ctx, "solo.stamp");
        }
        _ => app.run_command(
            ctx,
            match i {
                0 => "edit.edit_text",
                1 => "create.file",
                3 => "page.organize",
                4 => "page.combine",
                _ => "ocr.recognize",
            },
        ),
    }
}
pub(crate) fn reset(ctx: &Context) {
    ctx.data_mut(|m| {
        let key = Id::unique("solo.hub");
        if let Some(mut st) = m.get_temp::<State>(key) {
            st.tab = 0;
            st.query.clear();
            m.insert_temp(key, st);
        }
    });
}
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    let d = dark(app, ui);
    let t = skin(d);
    let ctx = ui.ctx().clone();
    let id = Id::unique("solo.hub");
    let mut st = ctx.data_mut(|m| m.get_temp::<State>(id)).unwrap_or_default();
    if !st.loaded {
        st.loaded = true;
        st.favs = path().and_then(|f| std::fs::read(f).ok()).and_then(|v| serde_json::from_slice(&v).ok()).unwrap_or_default()
    }
    *ui.visuals_mut() = if d { egui::Visuals::dark() } else { egui::Visuals::light() };
    ui.visuals_mut().override_text_color = Some(t.ink);
    ui.visuals_mut().extreme_bg_color = t.card;
    let bounds = ui.available_rect_before_wrap();
    let w = bounds.width();
    let side = if w >= 1060. {
        194.
    } else if w >= 850. {
        163.
    } else {
        58.
    };
    let left = Rect::from_min_size(bounds.min, vec2(side, bounds.height()));
    ui.painter().rect_filled(bounds, 0., t.soft);
    ui.painter().rect_filled(left, 0., t.nav);
    ui.painter().vline(left.right(), left.y_range(), Stroke::new(1., t.line));
    let mut action = None;
    let mut nav = ui.new_child(egui::UiBuilder::new().max_rect(left));
    nav.shrink_clip_rect(left);
    let mut y = left.top() + 18.;
    for (i, s) in [tr("首页", "Home"), tr("最近打开", "Recent"), tr("我的收藏", "Favorites"), tr("全部工具", "All tools"), tr("固定项目", "Pinned")]
        .iter()
        .enumerate()
    {
        let r = Rect::from_min_size(pos2(left.left() + 9., y), vec2(side - 18., 37.));
        if button(&mut nav, r, [0, 1, 2, 3, 4][i], s, t, u8::from(st.tab == i)) {
            st.tab = i;
            st.query.clear();
        }
        y += 41.;
    }
    if bounds.height() > 487. {
        nav.painter().hline(left.left() + 16. ..=left.right() - 16., y + 9., Stroke::new(1., t.line));
        y += 24.;
        if side > 100. {
            text(&nav, pos2(left.left() + 20., y + 8.), Align2::LEFT_CENTER, tr("常用工具", "Shortcuts"), 12., t.sub);
            y += 26.;
        }
        for (i, (s, ic, _)) in tools().iter().take(4).enumerate() {
            if y + 40. > left.bottom() - 96. {
                break;
            }
            if button(&mut nav, Rect::from_min_size(pos2(left.left() + 9., y), vec2(side - 18., 36.)), *ic, s, t, 0) {
                action = Some(i)
            }
            y += 39.;
        }
    }
    for (i, s) in [tr("设置", "Settings"), tr("快捷键", "Shortcuts")].iter().enumerate() {
        let r = Rect::from_min_size(pos2(left.left() + 9., left.bottom() - 49. - i as f32 * 39.), vec2(side - 18., 36.));
        if r.top() > y && button(&mut nav, r, 13 + i, s, t, 0) {
            app.run_command(&ctx, if i == 0 { "app.preferences" } else { "help.shortcuts" });
        }
    }
    let content = Rect::from_min_max(left.right_top(), bounds.max);
    let mut body = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
    body.shrink_clip_rect(content);
    if st.tab == 4 {
        super::show(app, &mut body);
    } else {
        egui::ScrollArea::vertical().id_salt(("solo.list", st.tab)).auto_shrink([false, false]).show(&mut body, |ui| {
            let pad = (ui.available_width() * 0.037).clamp(12., 46.);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(pad as i8, 22)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 0.);
                let width = ui.available_width().max(160.);
                if st.tab == 0 {
                    let tight = width < 525.;
                    let stacked = width < 665.;
                    let inset = if tight { 14. } else { 26. };
                    let decoration = if width > 830. { (width - 670.).min(381.) } else { 0. };
                    let mut frame = egui::Frame::new()
                        .fill(t.banner)
                        .corner_radius(16)
                        .inner_margin(egui::Margin { left: inset as i8, right: inset as i8, top: 19, bottom: 19 })
                        .begin(ui);
                    let body = &mut frame.content_ui;
                    body.set_width(width - 2. * inset);
                    let origin = body.cursor().min;
                    let x = origin.x;
                    let offset = if width >= 340. { 94. } else { 0. };
                    let header = body.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        ui.add_space(offset);
                        ui.vertical(|ui| {
                            ui.set_width((width - 2. * inset - offset - decoration).max(115.));
                            ui.spacing_mut().item_spacing = vec2(7., 6.);
                            let v = app.build_version.clone().unwrap_or_else(pdfcraft_engine::build_info::version);
                            let build = format!("{}  ·  {} {} (UTC+8)", v, tr("构建于", "Built"), env!("PDFNOHELP_BUILT"));
                            ui.horizontal_wrapped(|ui| {
                                let size = if tight { 18. } else { 24. };
                                ui.label(egui::RichText::new(tr("欢迎使用", "Welcome to")).size(size).color(t.ink));
                                let name = tr("PDF不求人", "PDFNoHelp");
                                let font = FontId::proportional(size);
                                let title = ui.add(egui::Label::new(egui::RichText::new(name).font(font.clone()).color(t.ink)).extend());
                                // Keep the same weight across fallback fonts that lack a bold face.
                                ui.painter().text(title.rect.left_center() + vec2(0.85, 0.), Align2::LEFT_CENTER, name, font, t.ink);
                                if !stacked {
                                    ui.label(egui::RichText::new(&build).size(12.).color(t.sub));
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                let (shield, _) = ui.allocate_exact_size(vec2(15., 15.), Sense::hover());
                                icon(ui, 15, shield.center(), 15., t.sub);
                                ui.label(egui::RichText::new(tr("常规编辑在本地完成", "Standard edits stay local")).size(13.).color(t.sub));
                            });
                            if stacked {
                                ui.label(egui::RichText::new(build).size(12.).color(t.sub));
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.visuals_mut().hyperlink_color = t.blue;
                                for (label, repo) in
                                    [(tr("基于开源项目", "Based on"), "storytold/pdfcraft"), (tr("本项目", "Project"), "cybershenyi/PDFNoHelp")]
                                {
                                    ui.label(egui::RichText::new(label).size(12.).color(t.sub));
                                    ui.hyperlink_to(egui::RichText::new(repo).size(12.), format!("https://github.com/{repo}"));
                                }
                            });
                        });
                    });
                    if offset > 0. {
                        brand(body, pos2(x + 41., header.response.rect.center().y));
                    }
                    body.add_space(18.);
                    body.allocate_space(vec2(1., 36.));
                    let r = frame.end(ui).rect;
                    if decoration > 0.
                        && let Some(pic) = texture(&ctx, "solo.hero", include_bytes!("desk/hero.png"))
                    {
                        ui.painter().image(
                            pic.id(),
                            Rect::from_center_size(r.right_center() - vec2(decoration * 0.5 + 9., 0.), vec2(decoration, decoration / 2.4)),
                            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                            C::WHITE,
                        );
                    }
                    let y = r.bottom() - 57.;
                    if button(ui, Rect::from_min_size(pos2(x, y), vec2(127., 36.)), 4, tr("打开文件", "Open file"), t, 2) {
                        app.open_dialog()
                    }
                    if width > 302. && button(ui, Rect::from_min_size(pos2(x + 139., y), vec2(122., 36.)), 6, tr("新建 PDF", "New PDF"), t, 3) {
                        app.create_blank()
                    }
                    ui.add_space(20.);
                }
                if st.tab == 0 || st.tab == 3 {
                    let (r, _) = ui.allocate_exact_size(vec2(width, 53.), Sense::hover());
                    text(
                        ui,
                        r.left_center(),
                        Align2::LEFT_CENTER,
                        if st.tab == 0 { tr("推荐工具", "Recommended") } else { tr("全部工具", "All tools") },
                        17.,
                        t.ink,
                    );
                    if st.tab == 0
                        && button(ui, Rect::from_min_size(r.right_center() - vec2(106., 15.), vec2(106., 30.)), 3, tr("全部工具", "All tools"), t, 0)
                    {
                        st.tab = 3;
                    }
                    let n = if width >= 740. {
                        tools().len()
                    } else if width >= 330. {
                        3
                    } else {
                        2
                    };
                    let cw = (width + 12.) / n as f32;
                    for (row, chunk) in tools().chunks(n).enumerate() {
                        let (r, _) = ui.allocate_exact_size(vec2(width, 119.), Sense::hover());
                        for (j, (s, ic, c)) in chunk.iter().enumerate() {
                            let tile = Rect::from_min_size(r.min + vec2(cw * j as f32, 0.), vec2(cw - 12., 107.));
                            let resp = hit(ui, tile, s);
                            if resp.clicked() {
                                action = Some(row * n + j)
                            }
                            let p = ui.painter();
                            p.rect_filled(tile.translate(vec2(0., 2.)), 13., C::from_black_alpha(7));
                            p.rect_filled(tile, 13., t.card);
                            p.rect_stroke(tile, 13., Stroke::new(1., if resp.hovered() { t.blue } else { t.line }), StrokeKind::Inside);
                            let center = tile.center_top() + vec2(0., 34.);
                            p.rect_filled(Rect::from_center_size(center + vec2(0., 2.), vec2(40., 40.)), 11., c.gamma_multiply(0.24));
                            p.rect_filled(Rect::from_center_size(center, vec2(40., 40.)), 11., *c);
                            icon(ui, *ic, center, 23., C::WHITE);
                            text(ui, tile.center_bottom() - vec2(0., 24.), Align2::CENTER_CENTER, s, if cw < 136. { 12. } else { 14. }, t.ink);
                        }
                    }
                }
                if st.tab == 3 {
                    if ui.button(tl!("Find tools and commands")).clicked() {
                        app.run_command(&ctx, "view.palette");
                    }
                    let groups: Vec<_> = pdfcraft_engine::catalog::TOOL_GROUPS.iter().collect();
                    let asked = std::cell::RefCell::new(Vec::new());
                    super::tool_grid(ui, "Library", &groups, false, &asked);
                    for a in asked.into_inner() {
                        if let super::Asked::Select(id) = a {
                            app.select_tool(&ctx, id);
                            app.open_dialog()
                        }
                    }
                } else {
                    recent(ui, app, &mut st, t, width);
                }
            });
        });
    }
    ctx.data_mut(|m| m.insert_temp(id, st));
    if let Some(i) = action {
        choose(app, &ctx, i)
    }
}
fn recent(ui: &mut Ui, app: &mut PdfCraftApp, st: &mut State, t: Skin, w: f32) {
    ui.add_space(3.);
    let (r, _) = ui.allocate_exact_size(vec2(w, 62.), Sense::hover());
    let title = if st.tab == 2 { tr("我的收藏", "Favorites") } else { tr("最近打开", "Recent") };
    text(ui, r.left_center(), Align2::LEFT_CENTER, title, 17., t.ink);
    let x = r.right() - 74.;
    for (i, ic) in [23, 10].iter().enumerate() {
        if button(
            ui,
            Rect::from_min_size(pos2(x + 38. * i as f32, r.center().y - 16.), vec2(34., 32.)),
            *ic,
            if i == 0 { tr("列表", "List") } else { tr("网格", "Grid") },
            t,
            if st.grid == (i == 1) { 1 } else { 3 },
        ) {
            st.grid = i == 1;
        }
    }
    if w > 335. {
        let sw = (w - 208.).min(204.);
        ui.put(
            Rect::from_min_size(pos2(x - sw - 10., r.center().y - 15.), vec2(sw, 30.)),
            egui::TextEdit::singleline(&mut st.query).hint_text(tr("搜索文件", "Search files")).margin(egui::Margin::symmetric(10, 6)),
        );
    }
    let mut list: Vec<_> = app.recent.iter().map(|f| (f.name.clone(), f.path.clone(), f.pages, super::human_size(f.size))).collect();
    if st.tab == 2 {
        list.retain(|f| st.favs.contains(&f.1));
        for p in &st.favs {
            if !list.iter().any(|f| &f.1 == p) {
                list.push((std::path::Path::new(p).file_name().unwrap_or_default().to_string_lossy().into_owned(), p.clone(), 0, "—".to_owned()));
            }
        }
    }
    let query = st.query.to_lowercase();
    list.retain(|f| f.0.to_lowercase().contains(&query));
    if st.reverse {
        list.reverse()
    }
    if !st.grid {
        let (r, _) = ui.allocate_exact_size(vec2(w, 36.), Sense::hover());
        ui.painter().rect_filled(r, egui::CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }, t.nav);
        text(ui, r.left_center() + vec2(18., 0.), Align2::LEFT_CENTER, tr("文件名称", "Name"), 12., t.sub);
        if w >= 550. {
            for (f, s) in [(0.51, tr("页数", "Pages")), (0.64, tr("大小", "Size")), (0.78, tr("打开顺序", "Recency"))] {
                text(ui, r.left_center() + vec2(w * f, 0.), Align2::LEFT_CENTER, s, 12., t.sub);
            }
        }
        let sort = Rect::from_center_size(r.right_center() - vec2(27., 0.), vec2(32., 29.));
        if button(ui, sort, 28, tr("切换顺序", "Reverse order"), t, 0) {
            st.reverse = !st.reverse;
        }
    }
    if list.is_empty() {
        let (r, _) = ui.allocate_exact_size(vec2(w, 122.), Sense::hover());
        ui.painter().rect_filled(r, 10., t.card);
        text(
            ui,
            r.center(),
            Align2::CENTER_CENTER,
            if st.query.is_empty() && st.tab != 2 {
                tr("拖入 PDF 或点击「打开文件」", "Drop a PDF or open a file")
            } else {
                tr("暂无匹配文件", "No files here")
            },
            14.,
            t.sub,
        );
    }
    let cols = if st.grid { ((w / 185.) as usize).max(1) } else { 1 };
    let mut pick = None;
    for (row, chunk) in list.chunks(cols).enumerate() {
        let (line, _) = ui.allocate_exact_size(vec2(w, if st.grid { 146. } else { 57. }), Sense::hover());
        if !ui.is_rect_visible(line) {
            continue;
        }
        for (j, (name, path, pages, size)) in chunk.iter().enumerate() {
            let step = (w + 12.) / cols as f32;
            let r = if st.grid { Rect::from_min_size(line.min + vec2(j as f32 * step, 0.), vec2(step - 12., 134.)) } else { line };
            let fav = st.favs.contains(path);
            let mut main = r;
            main.max.x -= if st.grid { 38. } else { 88. };
            let resp = hit(ui, main, name).on_hover_text(path);
            if resp.clicked() {
                pick = Some(path.clone());
            }
            let col = if resp.hovered() { t.active } else { t.card };
            ui.painter().rect_filled(r, if st.grid { 12. } else { 0. }, col);
            ui.painter().rect_stroke(r, if st.grid { 12. } else { 0. }, Stroke::new(0.7, t.line), StrokeKind::Inside);
            let c = if st.grid { r.center_top() + vec2(0., 38.) } else { r.left_center() + vec2(32., 0.) };
            icon(ui, 27, c, if st.grid { 47. } else { 30. }, C::from_rgb(166, 184, 208));
            let tag = Rect::from_center_size(c + vec2(-3., 5.), vec2(26., 13.));
            ui.painter().rect_filled(tag, 3., C::from_rgb(238, 75, 85));
            text(ui, tag.center(), Align2::CENTER_CENTER, "PDF", 9., C::WHITE);
            let title = if st.grid { r.center() + vec2(0., 16.) } else { r.left_center() + vec2(58., 0.) };
            let lim = if st.grid {
                r.shrink(6.)
            } else {
                Rect::from_min_max(r.min, pos2(if w >= 550. { r.left() + w * 0.5 } else { r.right() - 86. }, r.bottom()))
            };
            ui.painter().with_clip_rect(lim.intersect(ui.clip_rect())).text(
                title,
                if st.grid { Align2::CENTER_CENTER } else { Align2::LEFT_CENTER },
                name,
                FontId::proportional(14.),
                t.ink,
            );
            if st.grid {
                text(ui, r.center_bottom() - vec2(0., 23.), Align2::CENTER_CENTER, size, 12., t.sub);
            } else if w >= 550. {
                for (f, s) in [
                    (0.51, if *pages > 0 { pages.to_string() } else { "—".into() }),
                    (0.64, size.clone()),
                    (0.78, if st.reverse { list.len() - row } else { row + 1 }.to_string()),
                ] {
                    text(ui, r.left_center() + vec2(w * f, 0.), Align2::LEFT_CENTER, &s, 13., t.sub);
                }
            }
            let fp = if st.grid { r.right_top() + vec2(-21., 21.) } else { r.right_center() - vec2(65., 0.) };
            let fr = Rect::from_center_size(fp, vec2(30., 30.));
            let star = hit(ui, fr, if fav { tr("取消收藏", "Unfavorite") } else { tr("收藏", "Favorite") });
            icon(
                ui,
                2,
                fp,
                18.,
                if fav {
                    C::from_rgb(240, 156, 26)
                } else if star.hovered() {
                    t.blue
                } else {
                    t.sub
                },
            );
            if star.clicked() {
                if fav {
                    st.favs.retain(|f| f != path)
                } else {
                    st.favs.push(path.clone())
                }
                if let Some(file) = self::path()
                    && let Ok(json) = serde_json::to_vec(&st.favs)
                {
                    let _ = std::fs::create_dir_all(file.parent().unwrap());
                    if std::fs::write(file, json).is_err() {
                        app.notify_error(tr("无法保存收藏", "Failed to save favorites"))
                    }
                }
            }
            let mut file_actions = |ui: &mut Ui, app: &mut PdfCraftApp| {
                if ui.button(tr("打开", "Open")).clicked() {
                    pick = Some(path.clone());
                    ui.close();
                }
                let reveal = if cfg!(target_os = "macos") {
                    tr("在访达中显示", "Show in Finder")
                } else {
                    tr("在文件夹中显示", "Reveal in folder")
                };
                if ui.button(reveal).clicked() {
                    crate::menus::tab_context::reveal_on_jobs(app, path.into());
                    ui.close();
                }
            };
            egui::Popup::context_menu(&resp).id(resp.id.with(path.as_str())).show(|ui| file_actions(ui, app));
            if !st.grid {
                let more = hit(ui, Rect::from_center_size(r.right_center() - vec2(26., 0.), vec2(30., 30.)), tr("更多", "More"));
                icon(ui, 25, more.rect.center(), 18., if more.hovered() { t.blue } else { t.sub });
                egui::Popup::menu(&more).show(|ui| {
                    file_actions(ui, app);
                    if ui.button(tr("从最近移除", "Remove from recent")).clicked() {
                        app.recent.retain(|f| &f.path != path);
                        app.save_settings();
                        ui.close();
                    }
                });
            }
        }
    }
    if let Some(path) = pick {
        app.open_recent(&path)
    }
    if st.tab == 1 && ui.button(tr("清空最近记录", "Clear recent")).clicked() {
        app.execute(ui.ctx(), "file.clear_recent");
    }
}

pub(crate) fn document_bar(app: &mut PdfCraftApp, ui: &mut Ui, ready: bool) -> (bool, bool) {
    let t = skin(dark(app, ui));
    let w = ui.available_width().min(ui.ctx().content_rect().width());
    let (r, _) = ui.allocate_exact_size(vec2(w, 44.), Sense::hover());
    ui.painter().rect_filled(r, 0., t.card);
    ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1., t.line));
    let mut x = r.left() + 10.;
    let compact = w < 925.;
    let stamp_key = app.active_ids().map(|(_, doc)| Id::unique(("solo-stamp", format!("{doc:?}"))).with("header"));
    let stamping = app.mode == crate::Mode::Edit
        && app.left_open()
        && stamp_key.is_some_and(|key| ui.ctx().data_mut(|m| m.get_temp::<bool>(key)).unwrap_or(false));
    let zh = tr("zh", "en") == "zh";
    let slot = |x: f32, width: f32| Rect::from_min_size(pos2(x, r.top() + 6.), vec2(width, 31.));
    for (mode, i, s) in [
        (crate::Mode::AllTools, 3, tr("全部工具", "All tools")),
        (crate::Mode::Edit, 7, tr("编辑", "Edit")),
        (crate::Mode::Convert, 11, tr("转换", "Convert")),
        (crate::Mode::Sign, 9, tr("电子签名", "E-Sign")),
    ] {
        let size = if compact {
            35.
        } else if zh && s.chars().count() < 3 {
            77.
        } else {
            105.
        };
        if button(ui, slot(x, size), i, s, t, u8::from(!stamping && app.left_open() && app.mode == mode)) {
            if mode == crate::Mode::Edit
                && let Some(key) = stamp_key
            {
                ui.ctx().data_mut(|m| m.insert_temp(key, false));
            }
            app.switch_mode(ui.ctx(), mode, true)
        }
        x += size + 3.;
    }
    if w > 350. {
        let sw = if compact {
            35.
        } else if zh {
            77.
        } else {
            94.
        };
        if button(ui, slot(x, sw), 9, tr("盖章", "Stamp"), t, u8::from(stamping)) {
            app.execute(ui.ctx(), "solo.stamp");
        }
        x += sw + 3.;
    }
    #[cfg(any(target_os="macos",windows))]
    if w > 440. {
        let size = if compact { 50. } else { 112. };
        if button(ui,slot(x,size),8,tr("AI 图像工具","AI Image"),t,u8::from(app.left == crate::state::LeftPanel::Tool("ai-image") && app.left_open())){
            crate::ai::open(ui.ctx());
            app.left = crate::state::LeftPanel::Tool("ai-image");
            app.set_left_open(true);
        }
        x+=size+3.;
    }
    let gap = if w < 624. {
        34.
    } else if zh {
        109.
    } else {
        129.
    };
    let right = r.right() - 12.;
    let quick = button(ui, slot(right - gap, gap), 29, tr("快速导出", "Quick export"), t, 2);
    let ex = if w < 624. {
        34.
    } else if zh {
        78.
    } else {
        96.
    };
    let edge = right - gap - 7. - ex;
    let open = button(ui, slot(edge, ex), 30, tr("导出", "Export"), t, 3);
    let mut edge = edge - 9.;
    let ow = if edge - x > 121. { 107. } else { 34. };
    if edge - x > ow {
        edge -= ow;
        if button(ui, slot(edge, ow), 12, tr("识别文字", "OCR"), t, 0) {
            app.run_command(ui.ctx(), "ocr.recognize");
        }
    }
    for (i, s, cmd) in [
        (24, tr("搜索工具", "Search"), "view.palette"),
        (39, tr("保存", "Save"), "file.save"),
        (40, tr("打印", "Print"), "print.dialog"),
        (41, tr("文档属性", "Properties"), "file.properties"),
        (42, tr("重做", "Redo"), "edit.redo"),
        (43, tr("撤销", "Undo"), "edit.undo"),
    ] {
        if edge - x < 43. {
            break;
        }
        edge -= 36.;
        if let Some(spec) = pdfcraft_engine::commands::command(cmd)
            && !app.command_enabled(spec)
        {
            let b = slot(edge, 34.);
            icon(ui, i, b.center(), 16., t.sub.gamma_multiply(0.38));
            ui.interact(b, ui.scope_id().with(cmd), Sense::hover()).on_hover_text(s);
            continue;
        }
        if button(ui, slot(edge, 34.), i, s, t, 0) {
            app.run_command(ui.ctx(), cmd);
        }
    }
    (open || quick && !ready, quick && ready)
}

pub(crate) fn floating(app: &mut PdfCraftApp, ui: &Ui, r: Rect) {
    if r.width() < 360.
        || r.height() < 290.
        || app.modal_open()
        || app.palette_open
        || app.full_screen_document()
        || app.hidden_interface().window_ui
        || app.rail_controls_top
        || app.combine_showing()
        || app.all_tools_full && app.mode == crate::Mode::AllTools
    {
        return;
    }
    let Some((idx, id)) = app.active_ids() else { return };
    let v = &app.views[idx];
    if v.organize || v.session.line_editor.is_some() {
        return;
    }
    let Some(doc) = app.session.get(id) else { return };
    let n = doc.info.pages.len();
    if n == 0 {
        return;
    }
    let pg = v.current() + 1;
    let percent = format!("{:.0}%", v.view.zoom * 100.);
    let t = skin(dark(app, ui));
    let mut run = None;
    egui::Area::new(Id::unique("solo.floating"))
        .order(egui::Order::Middle)
        .movable(false)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(r.center_bottom() - vec2(0., 17.))
        .show(ui.ctx(), |ui| {
            let (boxr, _) = ui.allocate_exact_size(vec2(320., 40.), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(boxr.translate(vec2(0., 2.)), 12., C::from_black_alpha(25));
            p.rect_filled(boxr, 12., t.card);
            p.rect_stroke(boxr, 12., Stroke::new(1., t.line), StrokeKind::Inside);
            for off in [143., 277.] {
                p.vline(boxr.left() + off, boxr.top() + 10. ..=boxr.bottom() - 10., Stroke::new(1., t.line));
            }
            text(ui, boxr.left_center() + vec2(72., 0.), Align2::CENTER_CENTER, &format!("{pg} / {n}"), 13., t.ink);
            text(ui, boxr.left_center() + vec2(210., 0.), Align2::CENTER_CENTER, &percent, 13., t.ink);
            for (off, i, s, cmd, enabled) in [
                (21., 38, tr("上一页", "Previous"), "view.previous_page", pg > 1),
                (123., 21, tr("下一页", "Next"), "view.next_page", pg < n),
                (165., 36, tr("缩小", "Zoom out"), "view.zoom.out", true),
                (257., 5, tr("放大", "Zoom in"), "view.zoom.in", true),
                (298., 37, tr("适合页面", "Fit page"), "view.fit_one_page", true),
            ] {
                let b = Rect::from_center_size(boxr.left_center() + vec2(off, 0.), vec2(30., 30.));
                if enabled {
                    if button(ui, b, i, s, t, 0) {
                        run = Some(cmd)
                    }
                } else {
                    icon(ui, i, b.center(), 16., t.line);
                }
            }
        });
    if let Some(cmd) = run {
        app.execute(ui.ctx(), cmd);
    }
}
