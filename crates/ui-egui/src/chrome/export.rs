//! Export a copy without changing the source tab's save path or dirty state.
use crate::PdfCraftApp;
use craft::host::{PickRequest, WriteIntent};
use pdfcraft_engine::{DocId, ExportFonts as Fonts, ExportMetadata as Mode};
use std::path::PathBuf;

fn tr(zh: &'static str, en: &'static str) -> &'static str {
    if crate::i18n::current().code().starts_with("zh") { zh } else { en }
}
#[derive(Default, Clone)]
struct Config {
    dir: PathBuf,
    mode: Mode,
    fonts: Fonts,
}
fn path() -> Option<PathBuf> {
    crate::settings::resolution().dir.as_ref().map(|d| d.join("export.json"))
}
fn last_directory() -> Option<PathBuf> {
    let bytes = std::fs::read(path()?.with_file_name("export-folder.json")).ok()?;
    serde_json::from_slice::<PathBuf>(&bytes).ok().filter(|p| p.is_absolute())
}
fn remember_directory(dir: &std::path::Path) -> Option<()> {
    let file = path()?.with_file_name("export-folder.json");
    std::fs::create_dir_all(file.parent()?).ok()?;
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(dir).ok()?).ok()?;
    std::fs::rename(tmp, file).ok()
}
impl Config {
    fn read() -> Option<Self> {
        let data = std::fs::read(path()?).ok()?;
        let (dir, key, font): (PathBuf, String, String) = serde_json::from_slice(&data)
            .or_else(|_| serde_json::from_slice::<(PathBuf, String)>(&data).map(|(dir, key)| (dir, key, String::new())))
            .ok()?;
        if !dir.is_absolute() {
            return None;
        }
        Some(Self {
            dir,
            fonts: match font.as_str() {
                "strict" => Fonts::NoNew,
                "glyphs" => Fonts::GlyphsOnly,
                _ => Fonts::Preserve,
            },
            mode: match key.as_str() {
                "clear" => Mode::Clear,
                "craft" => Mode::PdfCraft,
                _ => Mode::Original,
            },
        })
    }
    fn save(&self) -> Option<()> {
        let file = path()?;
        std::fs::create_dir_all(file.parent()?).ok()?;
        let data = serde_json::to_vec(&(
            &self.dir,
            match self.mode {
                Mode::Original => "source",
                Mode::Clear => "clear",
                Mode::PdfCraft => "craft",
            },
            match self.fonts {
                Fonts::Preserve => "preserve",
                Fonts::GlyphsOnly => "glyphs",
                Fonts::NoNew => "strict",
            },
        ))
        .ok()?;
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, data).ok()?;
        std::fs::rename(tmp, file).ok()
    }
}
#[derive(Clone)]
struct Flight {
    file: PathBuf,
    bytes: Option<u64>,
    start: f64,
    tex: Option<egui::TextureHandle>,
}
#[derive(Clone, Default)]
struct State {
    saved: Option<Config>,
    draft: Option<(DocId, Config)>,
    flight: Option<Flight>,
    confirm: Option<(DocId, Config, bool)>,
}
fn slot() -> egui::Id {
    egui::Id::unique("pdfnohelp-export")
}
pub(super) fn buttons(ui: &mut egui::Ui, ready: bool, compact: bool) -> (bool, bool) {
    use craft::behavior::IconId;
    use craft::ui::{
        buttons::Button,
        contract::{Props as _, Show as _},
        style::Variant,
    };
    let label = tr("导出", "Export");
    let quick = tr("快速导出", "Quick export");
    let tip = if ready {
        tr("快速导出 · F12", "Quick export · F12")
    } else {
        tr("请先在「导出」中设置文件夹", "Choose a folder in Export first")
    };
    let b = Button::new(if compact { "" } else { quick })
        .icon(IconId::new("arrow-up-right"))
        .variant(Variant::GHOST)
        .enabled(ready)
        .tooltip(tip)
        .show(ui)
        .clicked();
    let a = Button::new(if compact { "" } else { label }).icon(IconId::new("file-output")).variant(Variant::GHOST).tooltip(label).show(ui).clicked();
    (a, b && ready)
}
pub(super) fn ready(ctx: &egui::Context) -> bool {
    let mut s = ctx.data_mut(|m| m.get_temp::<State>(slot()));
    if s.is_none() {
        let value = State { saved: Config::read(), ..Default::default() };
        ctx.data_mut(|m| m.insert_temp(slot(), value.clone()));
        s = Some(value);
    }
    s.is_some_and(|s| s.saved.is_some())
}
pub(super) fn show(app: &mut PdfCraftApp, ctx: &egui::Context, open: bool, quick: bool) {
    let mut state = ctx.data_mut(|m| m.get_temp::<State>(slot())).unwrap_or_default();
    let Some((index, id)) = app.active_ids() else { return };
    let mut run = None;
    if open {
        let mut cfg = state.saved.clone().unwrap_or_default();
        if let Some(dir) = last_directory() {
            cfg.dir = dir;
        }
        state.draft = Some((id, cfg));
    }
    if state.confirm.is_none()
        && state.draft.is_none()
        && !app.modal_open()
        && (quick || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12)))
    {
        if let Some(c) = state.saved.clone() {
            run = Some((c, true));
        } else {
            app.notify(tr("请先完成导出设置", "Configure Export first"));
        }
    }
    let dialog = |name: &'static str, theme: craft::theme::ModeChoice| {
        use craft::theme::ModeChoice;
        let style = ctx.global_style();
        let visuals = match theme {
            ModeChoice::System => style.visuals.clone(),
            ModeChoice::Dark => egui::Visuals::dark(),
            ModeChoice::Light => egui::Visuals::light(),
        };
        let frame = egui::Frame::popup(&style).fill(visuals.window_fill()).stroke(visuals.window_stroke());
        (egui::Modal::new(egui::Id::unique(name)).frame(frame), visuals)
    };
    let signed = app.session.get(id).is_some_and(|d| d.is_signed());
    let mut confirmed = false;
    if let Some((owner, cfg, fast)) = state.confirm.take().filter(|(owner, _, _)| *owner == id) {
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let (modal, visuals) = dialog("export-signed-copy", app.theme_preference);
        modal.show(ctx, |ui| {
            *ui.visuals_mut() = visuals;
            ui.set_max_width(380.);
            ui.heading(tr("导出已修改的签名文件？", "Export a modified signed file?"));
            ui.label(tr(
                "原签名只覆盖签署时的内容。导出的副本可能显示签名后有修改或验签失败。原文件不会被覆盖。",
                "The original signature does not cover your edits. The copy may show later changes or fail validation. The source stays unchanged.",
            ));
            ui.horizontal(|ui| {
                cancel |= ui.button(tr("取消", "Cancel")).clicked();
                confirmed = ui.button(tr("导出副本", "Export copy")).clicked();
            });
        });
        if confirmed {
            run = Some((cfg, fast));
        } else if !cancel {
            state.confirm = Some((owner, cfg, fast));
        }
    }
    if let Some((owner, mut c)) = state.draft.take().filter(|(d, _)| *d == id) {
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut choose = false;
        let mut ok = false;
        let (modal, visuals) = dialog("export-dialog", app.theme_preference);
        modal.show(ctx, |ui| {
            *ui.visuals_mut() = visuals;
            ui.set_width((ctx.content_rect().width() - 64.).clamp(200., 410.));
            ui.heading(tr("导出 PDF", "Export PDF"));
            ui.add_space(8.);
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 140.).max(110.)).show(ui, |ui| {
                ui.label(tr("保存位置", "Destination"));
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("选择文件夹…", "Choose folder…")).clicked() {
                        choose = true
                    }
                    ui.label(c.dir.to_string_lossy().as_ref());
                    if c.dir.is_absolute() && !c.dir.is_dir() {
                        ui.label(tr("原文件夹不可用，请重新选择", "Folder unavailable. Choose another folder."));
                    }
                });
                ui.separator();
                ui.label(tr("字体嵌入方式", "Font embedding"));
                ui.radio_value(&mut c.fonts, Fonts::Preserve, tr("保持原文件方式（推荐）", "Preserve original (recommended)"));
                ui.radio_value(&mut c.fonts, Fonts::GlyphsOnly, tr("仅补必要字形", "Only add required glyphs"));
                ui.radio_value(&mut c.fonts, Fonts::NoNew, tr("不新增嵌入字体", "No new embedded fonts"));
                ui.small(match c.fonts {
                    Fonts::Preserve => tr("优先沿用原字体，缺字时自动补充。", "Reuse the source font and fill missing characters as needed."),
                    Fonts::GlyphsOnly => {
                        tr("只补缺少的字形。需要新增整套字体时停止导出。", "Add missing glyphs only. Stop if a new font file is required.")
                    }
                    Fonts::NoNew => {
                        tr("保留已有字体。需要新增字体或字形时停止导出。", "Keep existing fonts. Stop if new fonts or glyphs are required.")
                    }
                });
                ui.separator();
                ui.label(tr("文档信息", "Document metadata"));
                if signed {
                    c.mode = Mode::Original;
                    ui.small(tr("签名文件仅支持保留原文件信息。", "Signed files keep original metadata."));
                }
                ui.radio_value(&mut c.mode, Mode::Original, tr("保留原文件信息", "Preserve source metadata"));
                ui.add_enabled_ui(!signed, |ui| {
                    ui.radio_value(&mut c.mode, Mode::Clear, tr("清除文档信息和 XMP", "Remove document info and XMP"));
                    ui.radio_value(&mut c.mode, Mode::PdfCraft, tr("使用 PdfCraft 生成软件信息", "Use PdfCraft as producer"));
                });
                ui.add_space(6.);
                ui.small(tr(
                    "加密方式和权限随原文件保留。快速导出始终保留原文件信息，同名文件自动编号。",
                    "Original security is retained. Quick export keeps source metadata and numbers duplicate names.",
                ));
            });
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui.add_enabled(c.dir.is_absolute(), egui::Button::new(tr("确认导出", "Export copy"))).clicked();
                cancel |= ui.button(tr("取消", "Cancel")).clicked();
            });
        });
        if choose {
            let mut request = PickRequest::folder("pdfnohelp.export").title(tr("选择导出文件夹", "Choose export folder"));
            if c.dir.is_dir() {
                request.directory = Some(c.dir.clone());
            }
            app.pick_file(request, None, move |app, ctx, picked| {
                if let Some(dir) = picked.first_path() {
                    if remember_directory(dir.as_ref()).is_none() {
                        app.notify(tr("未能记住保存位置", "Could not remember folder"));
                    }
                    ctx.data_mut(|m| {
                        if let Some(mut state) = m.get_temp::<State>(slot()) {
                            if let Some((d, draft)) = &mut state.draft
                                && *d == owner
                            {
                                draft.dir = dir.to_path_buf();
                            }
                            m.insert_temp(slot(), state);
                        }
                    });
                }
            });
        }
        if ok {
            run = Some((c, false));
        } else if !cancel {
            state.draft = Some((owner, c));
        }
    }
    if let Some((cfg, fast)) = run
        && app.commit_typing_in(ctx, id)
        && crate::panels::seal::commit_pending(app, ctx, id)
    {
        if signed && !confirmed && app.session.get(id).is_some_and(|doc| doc.dirty) {
            state.confirm = Some((id, cfg, fast));
            ctx.request_repaint();
        } else {
            match export(app, ctx, id, &cfg, fast) {
                Ok(file) => {
                    if !fast {
                        if cfg.save().is_none() {
                            app.notify(tr("设置保存失败", "Could not save preferences"));
                        }
                        state.saved = Some(cfg);
                    }

                    if fast {
                        let image = thumbnail(app, id, index);
                        #[cfg(target_os = "macos")]
                        let shown = pdfcraft_export_panel::show(
                            &file,
                            image.as_ref().map(|img| bytemuck::cast_slice(&img.pixels)),
                            image.as_ref().map_or(0, |img| img.size[0]),
                            image.as_ref().map_or(0, |img| img.size[1]),
                            ctx.global_style().visuals.dark_mode,
                            crate::i18n::current().code().starts_with("zh"),
                        );
                        #[cfg(not(target_os = "macos"))]
                        let shown = false;
                        state.flight = (!shown).then(|| Flight {
                            file: file.clone(),
                            bytes: file.metadata().ok().map(|m| m.len()),
                            start: ctx.input(|i| i.time),
                            tex: image.map(|img| ctx.load_texture("quick-copy", img, Default::default())),
                        });
                    }
                    if !fast || state.flight.is_some() {
                        app.notify(format!("{} {}", tr("已导出至", "Exported to"), file.display()));
                    }
                }
                Err(msg) => {
                    if fast && !cfg.dir.is_dir() {
                        state.saved = None;
                    }
                    if !fast {
                        state.draft = Some((id, cfg));
                    }
                    app.notify(format!("{} {}", tr("导出失败", "Export failed"), msg));
                }
            }
        }
    }
    if let Some(f) = &state.flight {
        let t = (ctx.input(|i| i.time) - f.start) as f32;
        if t < 10. {
            let screen = ctx.content_rect();
            let progress = ((t - 0.14) / 0.52).clamp(0., 1.);
            let k = progress * progress * (3. - 2. * progress);
            let mut center = screen.center().lerp(screen.right_top() + egui::vec2(-100., 192.), k);
            center.y -= 26. * (t / 0.14).min(1.) * (1. - k);
            let size = egui::vec2(142., 184.);
            let rect = egui::Rect::from_center_size(center, size);
            let paint = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, slot()));
            paint.rect_filled(rect.expand(3.), 4., egui::Color32::from_black_alpha(45));
            paint.rect_filled(rect, 2., egui::Color32::WHITE);
            if let Some(tex) = &f.tex {
                let v = tex.size_vec2();
                let scale = (size.x / v.x).min(size.y / v.y);
                paint.image(
                    tex.id(),
                    egui::Rect::from_center_size(center, v * scale),
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    egui::Color32::WHITE,
                );
            } else {
                paint.text(center, egui::Align2::CENTER_CENTER, "PDF", egui::FontId::proportional(14.), egui::Color32::RED);
            }
            if k >= 1. {
                egui::Area::new(slot().with("reveal"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-18., 289.))
                    .show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.set_width(150.);
                                if let Some(bytes) = f.bytes {
                                    let label = if bytes >= 1_000_000 {
                                        format!("{:.2} MB", bytes as f64 / 1e6)
                                    } else if bytes >= 1000 {
                                        format!("{:.1} KB", bytes as f64 / 1e3)
                                    } else {
                                        format!("{bytes} B")
                                    };
                                    ui.label(label);
                                }
                                let caption = if cfg!(target_os = "macos") {
                                    tr("在访达中显示", "Show in Finder")
                                } else {
                                    tr("打开文件位置", "Show in folder")
                                };
                                if ui.button(caption).clicked() {
                                    crate::menus::tab_context::reveal_on_jobs(app, f.file.clone());
                                }
                            });
                        });
                    });
            }
            if k < 1. {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f32(10. - t));
            }
        } else {
            state.flight = None;
        }
    }
    ctx.data_mut(|m| m.insert_temp(slot(), state));
}
fn thumbnail(app: &PdfCraftApp, id: DocId, index: usize) -> Option<egui::ColorImage> {
    use pdfcraft_render::{PageRenderer, RenderRequest, RequestKind};
    let doc = app.session.get(id)?;
    let page = app.views.get(index)?.current();
    let p = doc.info.pages.get(page)?;
    let scale = 360. / p.width.max(p.height).max(1.);
    let out = PageRenderer::new(doc.display.clone(), app.session.render_config(id).unwrap_or_default().on_screen()).render(RenderRequest {
        page,
        scale,
        kind: RequestKind::Pixels,
        tile: None,
        tag: 0,
        preview: false,
    });
    if out.error.is_some() || out.width == 0 || out.height == 0 {
        return None;
    }
    Some(crate::canvas::texture_image([out.width as usize, out.height as usize], out.rgba))
}
fn export(app: &mut PdfCraftApp, ctx: &egui::Context, id: DocId, cfg: &Config, fast: bool) -> Result<PathBuf, String> {
    if !cfg.dir.is_absolute() || !cfg.dir.is_dir() {
        return Err(tr("请重新选择文件夹", "Choose another folder").into());
    }
    if !app.session.get(id).is_some_and(|doc| doc.is_signed()) {
        app.run_document_actions(ctx, id, pdfcraft_engine::js::DocumentScriptEvent::WillSave);
    }
    let doc = app.session.get(id).ok_or("PDF")?;
    let name = std::path::Path::new(&doc.name).file_stem().and_then(|s| s.to_str()).unwrap_or("PDF");
    let base = name;
    let path = (1..=9999)
        .map(|i| cfg.dir.join(if i == 1 { format!("{base}.pdf") } else { format!("{base}-{i}.pdf") }))
        .find(|p| !p.exists() && !p.is_symlink())
        .ok_or("Too many files")?;
    let bytes = app.session.export_with_fonts(id, if fast { Mode::Original } else { cfg.mode }, true, cfg.fonts).map_err(|e| match e {
        pdfcraft_engine::EditError::Write(reason) => reason,
        other => other.to_string(),
    })?;
    let taken = app.host.files().write(&path, &bytes, WriteIntent::SaveAs).map_err(|e| e.to_string())?;
    if !taken {
        app.mark_written_from(id, &path);
    }
    Ok(path)
}
