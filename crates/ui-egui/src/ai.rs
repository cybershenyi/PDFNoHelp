use b64::Engine as _;
use egui::{Context, Id, Ui, vec2};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
mod network;
mod sizes;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Seat {
    deleted: bool,
    tab_position: Option<usize>,
    ark_plan_full_key_path: bool,
    watermark: bool,
    avatar: Option<usize>,
    card_alias: String,
    name: String,
    base: String,
    model: String,
    role: usize,
    image: bool,
    enabled: bool,
    quantity: u8,
    protocol: u8,
    alternatives: Vec<String>,
    price: f32,
    model_sizes: std::collections::BTreeMap<String, u8>,
    model_quality: std::collections::BTreeMap<String, u8>,
    create_size: u8,
    create_quality: u8,
}
fn suspect_key(id: &str) -> bool {
    let id = id.trim();
    id.starts_with("sk-")
        || id.starts_with("ark-")
        || id.starts_with("Bearer ")
        || (id.len() >= 32
            && id.bytes().all(|b| b.is_ascii_alphanumeric())
            && id.bytes().any(|b| b.is_ascii_uppercase())
            && id.bytes().any(|b| b.is_ascii_digit()))
}
const GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta";
const BFL: &str = "https://api.bfl.ai/v1";
const HY: &str = "https://tokenhub.tencentmaas.com/v1";
const GROK: &str = "https://api.grok.com/v1";
const XAI: &str = "https://api.x.ai/v1";
const ARK_PLAN: &str = "https://ark.cn-beijing.volces.com/api/plan/v3";
const QWEN_PLAN: &str = "https://token-plan.cn-beijing.maas.aliyuncs.com/api/v1";
const SEED_PLAN_MODELS: [&str; 3] = ["doubao-seedream-5.5", "doubao-seedream-5.0-pro", "doubao-seedream-5.0-flash"];
const QWEN_PLAN_MODEL: &str = "qwen-image-3.0-pro";
impl Seat {
    fn tasks_api(&self) -> bool {
        self.protocol == 3 || (self.protocol == 0 && matches!(self.base.trim_end_matches('/'), "https://api.hiapi.sh/v1" | "https://api.hiapi.ai/v1"))
    }
    fn visible_model(&self, id: &str, editing: Option<bool>) -> bool {
        if id.is_empty() || suspect_key(id) {
            return false;
        }
        if !self.tasks_api() {
            return true;
        }
        let id = id.to_ascii_lowercase();
        if id.contains("video") || id.contains("audio") || id.contains("music") || id.contains("motion-control") {
            return false;
        }
        if editing == Some(true) && id.contains("text-to-image") || editing == Some(false) && id.contains("image-to-image") {
            return false;
        }
        self.protocol == 3 || id.contains("image") || id.contains("banana") || id.starts_with("flux")
    }

    fn gpt_size(&self) -> Option<&'static str> {
        if !self.model.starts_with("gpt-image") {
            return None;
        }
        self.size_for(&self.model)
    }
    fn gpt_quality(&self) -> Option<&'static str> {
        self.quality()
    }
    fn account(&self, n: usize) -> String {
        if self.ark_plan_full_key_path && self.base == ARK_PLAN {
            return format!("{n}/{ARK_PLAN}/images/generations");
        }
        format!("{n}/{}", self.base.trim_end_matches('/'))
    }
    fn is_local(&self) -> bool {
        self.valid() && self.base.split_once("://").is_some_and(|(_, v)| matches!(v.split(['/', ':']).next(), Some("localhost" | "127.0.0.1")))
    }
    fn valid(&self) -> bool {
        let b = self.base.as_str();
        let Some((scheme, rest)) = b.split_once("://") else { return false };
        let host = rest.split('/').next().unwrap_or_default();
        !host.is_empty()
            && !b.contains(['@', '?', '#', '\\'])
            && !b.chars().any(char::is_whitespace)
            && (scheme == "https" || (scheme == "http" && matches!(host.split(':').next(), Some("localhost" | "127.0.0.1"))))
    }
    fn preset(i: usize) -> Self {
        let (name, model, role, base, protocol, image) = match i {
            0 => ("OpenAI", "gpt-image-2.6-flare", 12, "https://api.openai.com/v1", 0, true),
            1 => ("豆包", "doubao-seedream-5-5-261028", 16, "https://ark.cn-beijing.volces.com/api/v3", 1, true),
            2 => ("千问 Image", "qwen-image-2.1-turbo", 14, "https://dashscope.aliyuncs.com/api/v1", 2, true),
            8 => ("火山Plan", SEED_PLAN_MODELS[0], 16, ARK_PLAN, 1, true),
            9 => ("HiAPI", "", 15, "https://api.hiapi.sh/v1", 3, true),
            10 => ("百炼 Token Plan", QWEN_PLAN_MODEL, 14, QWEN_PLAN, 2, true),
            3 | 11.. => ("自定义", "", 15, "", 0, true),
            4 => ("Grok", "grok-imagine-image-2.0", 7, GROK, 0, true),
            5 => ("Gemini", "gemini-3.1-flash-image", 5, GEMINI, 0, true),
            6 => ("FLUX", "flux-2-pro", 4, BFL, 0, true),
            _ => ("腾讯混元", "hy-image-v3.5", 8, HY, 0, true),
        };
        Self {
            name: name.into(),
            model: model.into(),
            role,
            base: base.into(),
            protocol,
            image,
            enabled: false,
            quantity: 1,
            alternatives: if i == 0 {
                ["gpt-image-2.6-sunburst", "gpt-image-2.6-flare", "gpt-image-2.5-sunburst", "gpt-image-2.5-flare"].map(String::from).to_vec()
            } else {
                vec![]
            },
            ..Default::default()
        }
    }
}
use egui::{Pos2, Rect, TextureHandle, pos2};
use image::RgbaImage;
#[cfg(windows)]
mod vault {
    use windows::Security::Credentials::{PasswordCredential, PasswordVault};
    use windows::core::Result;
    pub fn get_generic_password(service: &str, account: &str) -> Result<Vec<u8>> {
        let entry = PasswordVault::new()?.Retrieve(&service.into(), &account.into())?;
        entry.RetrievePassword()?;
        Ok(entry.Password()?.to_string_lossy().into_bytes())
    }
    pub fn set_generic_password(service: &str, account: &str, data: &[u8]) -> Result<()> {
        let entry = PasswordCredential::CreatePasswordCredential(&service.into(), &account.into(), &String::from_utf8_lossy(data).as_ref().into())?;
        PasswordVault::new()?.Add(&entry)
    }
    pub fn delete_generic_password(service: &str, account: &str) -> Result<()> {
        let vault = PasswordVault::new()?;
        let entry = vault.Retrieve(&service.into(), &account.into())?;
        vault.Remove(&entry)
    }
}
#[cfg(windows)]
use vault::*;
#[cfg(target_os="macos")]
use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};
use std::sync::mpsc::{Receiver, Sender, channel};
const SERVICE: &str = "com.cybershenyi.pdfnohelp.ai";
const PRESETS: [usize; 10] = [0, 1, 8, 2, 4, 5, 6, 7, 9, 10];
const METHODS: [&str; 7] = ["智能兼容", "火山方舟", "千问原生", "异步任务", "Chat 生图", "Gemini 原生", "OpenAI 兼容"];
const MODES: [&str; 5] = ["移除", "编辑", "创建", "扩展", "分镜"];
fn path() -> Option<std::path::PathBuf> {
    crate::settings::resolution().dir.as_ref().map(|dir| dir.join("ai-providers.json"))
}
#[derive(Default)]
struct Secret {
    key: String,
    remember: bool,
    reveal: bool,
}
struct Candidate {
    doc: String,
    page: usize,
    rect: [f64; 4],
    png: Arc<Vec<u8>>,
    thumb: TextureHandle,
    label: String,
}
enum Event {
    Raster(Id, Option<RgbaImage>),
    Models(usize, String, Result<Vec<String>, String>),
    Done(Result<Vec<Candidate>, String>, bool, Id),
}
struct Desk {
    config: bool,
    tab: usize,
    search: String,
    seats: Vec<Seat>,
    keys: Vec<Secret>,
    status: String,
    mode: usize,
    edge: u8,
    deep: u8,
    count: u8,
    auto: bool,
    prompt: String,
    refs: Vec<Arc<Vec<u8>>>,
    token: Option<Id>,
    raster: Option<(Arc<RgbaImage>, TextureHandle)>,
    area: Rect,
    start: Pos2,
    large: bool,
    picking: bool,
    pending: usize,
    history: Vec<Candidate>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
}
fn full() -> Rect {
    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
}
impl Desk {
    fn new() -> Self {
        let seats: Vec<Seat> = path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|v| serde_json::from_slice::<Vec<Seat>>(&v).ok())
            .filter(|v| v.len() >= PRESETS.len())
            .unwrap_or_else(|| PRESETS.map(Seat::preset).to_vec());
        let keys = seats
            .iter()
            .enumerate()
            .map(|(i, s)| Secret {
                key: get_generic_password(SERVICE, &s.account(i)).ok().and_then(|v| String::from_utf8(v).ok()).unwrap_or_default(),
                remember: true,
                reveal: false,
            })
            .collect();
        let (tx, rx) = channel();
        Self {
            config: false,
            tab: 0,
            search: String::new(),
            seats,
            keys,
            status: String::new(),
            mode: 1,
            edge: 100,
            deep: 0,
            count: 1,
            auto: true,
            prompt: String::new(),
            refs: vec![],
            token: None,
            raster: None,
            area: full(),
            start: Pos2::ZERO,
            large: false,
            picking: false,
            pending: 0,
            history: vec![],
            tx,
            rx,
        }
    }
    fn save(&mut self) -> Result<String, String> {
        let p = path().ok_or("未找到设置目录")?;
        for (i, s) in self.seats.iter().enumerate() {
            if !s.valid() || suspect_key(&s.model) || s.alternatives.iter().any(|v| suspect_key(v)) {
                return Err(format!("请检查 {} 的网址和模型 ID", s.name));
            }
            let k = &self.keys[i];
            if !k.key.is_empty() && k.remember {
                set_generic_password(SERVICE, &s.account(i), k.key.trim().as_bytes()).map_err(|_| "无法保存到系统凭据库")?;
            } else if !k.remember {
                let _ = delete_generic_password(SERVICE, &s.account(i));
            }
        }
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(p, serde_json::to_vec_pretty(&self.seats).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        Ok("已保存配置".into())
    }
    fn configure(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (i, s) in self.seats.iter().enumerate() {
                if ui.selectable_value(&mut self.tab, i, &s.name).clicked() {
                    self.search.clear();
                }
            }
            if ui.button("＋ 自定义接口").clicked() {
                self.tab = self.seats.len();
                self.seats.push(Seat::preset(3));
                self.keys.push(Secret { remember: true, ..Default::default() });
            }
        });
        ui.separator();
        let i = self.tab;
        let s = &mut self.seats[i];
        let k = &mut self.keys[i];
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.heading("接口设置");
            ui.text_edit_singleline(&mut s.name);
            let old = s.base.clone();
            if i >= PRESETS.len() {
                ui.horizontal_wrapped(|ui| {
                    for n in PRESETS {
                        let preset = Seat::preset(n);
                        if ui.small_button(&preset.name).clicked() {
                            *s = preset;
                        }
                    }
                });
            }
            ui.label("接口地址");
            ui.add(egui::TextEdit::singleline(&mut s.base).desired_width(f32::INFINITY));
            if old != s.base {
                k.key.clear();
                k.reveal = false;
            }
            ui.horizontal_wrapped(|ui| {
                for (n, t) in METHODS.iter().enumerate() {
                    ui.selectable_value(&mut s.protocol, n as u8, *t);
                }
            });
            ui.separator();
            ui.label("API 密钥 · 仅向可信地址提交");
            ui.add(egui::TextEdit::singleline(&mut k.key).password(!k.reveal).desired_width(f32::INFINITY));
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut k.remember, "记入系统凭据库");
                ui.checkbox(&mut k.reveal, "显示");
                if ui.button("粘贴").clicked() {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        k.key = cb.get_text().unwrap_or_default().trim().to_owned();
                    }
                }
                if ui.button("清除密钥").clicked() {
                    k.key.clear();
                    let _ = delete_generic_password(SERVICE, &s.account(i));
                }
            });
            ui.label("从服务商控制台获取密钥，核对接口协议、地址及模型 ID 后保存。");
            let test = ui.button("连通性测试").clicked();
            let ui = &mut cols[1];
            ui.heading("接口与模型");
            if ui.button("读取模型列表").clicked() || test {
                if s.valid() && (s.is_local() || !k.key.trim().is_empty()) {
                    let tx = self.tx.clone();
                    let ctx = ui.ctx().clone();
                    let base = s.base.clone();
                    let key = k.key.clone();
                    let gemini = s.protocol == 5 || base == GEMINI;
                    self.status = "正在连接…".into();
                    std::thread::spawn(move || {
                        let r = network::models(base.trim_end_matches('/'), key.trim(), gemini);
                        let _ = tx.send(Event::Models(i, base, r));
                        ctx.request_repaint();
                    });
                } else {
                    self.status = "请填写有效地址与密钥".into();
                }
            }
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("搜索模型"));
            let mut remove = None;
            egui::ScrollArea::vertical().id_salt("models").max_height(210.).show(ui, |ui| {
                for (j, id) in s.alternatives.iter().enumerate() {
                    if !id.to_lowercase().contains(&self.search.to_lowercase()) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("删除").clicked() {
                            remove = Some(j);
                        }
                        if ui.small_button("编辑").clicked() {
                            s.model = id.clone();
                            remove = Some(j);
                        }
                        ui.selectable_value(&mut s.model, id.clone(), id);
                    });
                }
            });
            if let Some(j) = remove {
                s.alternatives.remove(j);
            }
            ui.label("默认模型 ID");
            ui.text_edit_singleline(&mut s.model);
            ui.horizontal(|ui| {
                if ui.button("添加到备选").clicked() && !s.model.is_empty() && !s.alternatives.contains(&s.model) {
                    s.alternatives.push(s.model.clone());
                }
                ui.label("参考单价 ¥ / 张");
                ui.add(egui::DragValue::new(&mut s.price).speed(0.01).range(0.0..=100000.0));
            });
        });
        ui.separator();
        let mut remove_account = false;
        let mut save = false;
        ui.horizontal(|ui| {
            if ui.button("恢复当前预设").clicked() {
                *s = Seat::preset(PRESETS.get(i).copied().unwrap_or(3));
                k.key.clear();
            }
            if i >= PRESETS.len() && ui.button("移除此接口").clicked() {
                remove_account = true;
            }
            if ui.button("保存配置").clicked() {
                save = true;
            }
            ui.label(&self.status);
        });
        if remove_account {
            let _ = delete_generic_password(SERVICE, &s.account(i));
            self.keys.remove(i);
            self.seats.remove(i);
            self.tab = 0;
        }
        if save {
            self.status = self.save().unwrap_or_else(|e| e);
        }
    }
}
fn texture(ctx: &Context, img: &RgbaImage) -> TextureHandle {
    ctx.load_texture(
        "ai-preview",
        egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img),
        egui::TextureOptions::LINEAR,
    )
}
fn png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut data = std::io::Cursor::new(Vec::new());
    img.write_to(&mut data, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(data.into_inner())
}
fn blend(img: &mut RgbaImage, edge: u8, deep: u8) {
    let (w, h) = img.dimensions();
    let min = w.min(h) as f32;
    for (x, y, p) in img.enumerate_pixels_mut() {
        let d = x.min(y).min(w - x - 1).min(h - y - 1) as f32 + 0.5;
        let ramp = |width: f32| {
            let a = (d / width.max(0.01)).min(1.);
            a * a * (3. - 2. * a)
        };
        p[3] = (p[3] as f32 * ramp(edge as f32 * min * 0.0009) * (0.34 + 0.66 * ramp(deep as f32 * min * 0.0028))).round() as u8;
    }
}
type Shared = Arc<Mutex<Desk>>;
pub fn open(ctx: &Context) {
    let key = Id::unique("PDF AI");
    if ctx.data_mut(|m| m.get_temp::<Shared>(key)).is_none() {
        let state = Arc::new(Mutex::new(Desk::new()));
        ctx.data_mut(|m| m.insert_temp(key, state));
    }

}
fn apply(app: &mut crate::PdfCraftApp, ctx: &Context, item: &Candidate) -> bool {
    let Some((i, id)) = app.active_ids() else { return false };
    if format!("{id:?}") != item.doc || app.views[i].current() != item.page {
        return false;
    }
    app.apply_edit(ctx, pdfcraft_engine::Edit::AddImage { page: item.page, rect: Some(item.rect), name: "AI.png".into(), bytes: item.png.clone() })
}
pub fn show(app: &mut crate::PdfCraftApp, ctx: &Context, panel: Option<&mut Ui>) {
    let key = Id::unique("PDF AI");
    let Some(shared) = ctx.data_mut(|m| m.get_temp::<Shared>(key)) else { return };
    let Ok(mut desk) = shared.try_lock() else { return };
    let visible = panel.is_some();
    if !visible && app.left == crate::state::LeftPanel::Tool("ai-image") && app.left_open() { return; }
    if !visible && (app.left != crate::state::LeftPanel::Tool("ai-image") || !app.left_open()) {
        desk.picking = false;
    }
    if !visible && desk.pending == 0 {
        return;
    }
    let Some((i, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let page = app.views[i].current();
    let Some(info) = doc.info.pages.get(page).cloned() else { return };
    let token = Id::unique((format!("{id:?}"), page, doc.edit_generation(), Arc::as_ptr(&doc.display) as usize));
    let wh = vec2(info.width, info.height);
    let selection = app.views[i].session.image_selection.as_ref().filter(|s| s.page == page).and_then(|s| {
        let [x, y, a, b] = doc.page_images(page).get(s.index)?.rect;
        let point = |x: f64, y: f64| {
            let [u, v] = info.user_to_view(x as f32, y as f32);
            pos2(u / wh.x, v / wh.y)
        };
        Some(Rect::from_two_pos(point(x, y), point(a, b)).intersect(full()))
    });
    if visible && desk.token != Some(token) {
        desk.picking = false;
        desk.token = Some(token);
        desk.raster = None;
        desk.area = full();
        let bytes = doc.display.clone();
        let config = app.session.render_config(id).unwrap_or_default().on_screen();
        let wake = ctx.clone();
        let tx = desk.tx.clone();
        std::thread::spawn(move || {
            use pdfcraft_render::{PageRenderer, RenderRequest, RequestKind};
            let out = PageRenderer::new(bytes, config).render(RenderRequest {
                page,
                scale: (2048. / wh.max_elem().max(1.)).min(3.),
                kind: RequestKind::Pixels,
                tile: None,
                tag: 0,
                preview: false,
            });
            let image = if out.error.is_none() && out.width > 0 && out.height > 0 {
                RgbaImage::from_raw(out.width as u32, out.height as u32, out.rgba.to_vec())
            } else {
                None
            };
            let _ = tx.send(Event::Raster(token, image));
            wake.request_repaint();
        });
    }
    let d = &mut *desk;
    while let Ok(event) = d.rx.try_recv() {
        match event {
            Event::Raster(t, img) => {
                if Some(t) == d.token {
                    if let Some(img) = img {
                        let tex = texture(ctx, &img);
                        d.raster = Some((Arc::new(img), tex));
                    } else {
                        d.status = "无法渲染页面".into();
                    }
                }
            }
            Event::Models(i, url, r) => {
                if let Some(s) = d.seats.get_mut(i).filter(|s| s.base == url) {
                    match r {
                        Ok(ids) => {
                            d.status = format!("已连接 · {} 个模型", ids.len());
                            for id in ids {
                                if s.visible_model(&id, None) && !s.alternatives.contains(&id) {
                                    s.alternatives.push(id)
                                }
                            }
                        }
                        Err(e) => d.status = e,
                    }
                }
            }
            Event::Done(r, auto, t) => {
                d.pending = d.pending.saturating_sub(1);
                match r {
                    Err(e) => d.status = e,
                    Ok(items) => {
                        let mut added = 0;
                        for item in items {
                            if visible && auto && token == t && apply(app, ctx, &item) {
                                added += 1;
                            }
                            d.history.insert(0, item);
                        }
                        d.history.truncate(24);
                        d.status = format!("已加入 {} 个图层 · 回图保留在候选图库", added);
                    }
                }
            }
        }
    }
    if !visible {
        return;
    }
    let mut config = d.config;
    let dark = match app.theme_preference {
        craft::theme::ModeChoice::Dark => true,
        craft::theme::ModeChoice::Light => false,
        _ => ctx.global_style().visuals.dark_mode,
    };
    let visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let frame = egui::Frame::window(&ctx.global_style()).fill(visuals.window_fill).stroke(visuals.window_stroke).inner_margin(12.);
    let height = (ctx.content_rect().height() - 145.).clamp(280., 760.);
    let title = |ui: &mut Ui, label: &str, open: &mut bool| {
        *ui.visuals_mut() = visuals.clone();
        ui.horizontal(|ui| {
            ui.strong(label);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").on_hover_text("关闭").clicked() {
                    *open = false;
                }
            });
        });
        ui.separator();
    };
    let Some(ui) = panel else { return };
    let blue = egui::Color32::from_rgb(32, 119, 242);
    if let Some(xf) = app.views[i].page_xform(page) {
        let clip = xf.rect.intersect(app.views[i].viewport_rect());
        if clip.is_positive() && d.picking {
            if ctx.input(|input| input.key_pressed(egui::Key::Escape)) { d.picking = false; }
            egui::Area::new(key.with("pick"))
                .order(egui::Order::Foreground).fixed_pos(clip.min).movable(false)
                .constrain(false).show(ctx, |ui| {
                    let (_,r) = ui.allocate_exact_size(clip.size(),egui::Sense::click_and_drag());
                    let r = r.on_hover_cursor(egui::CursorIcon::Crosshair);
                    let uv = |p| { let (x,y)=xf.screen_to_norm(clip.clamp(p)); pos2(x,y) };
                    if r.drag_started() {
                        d.start = uv(ctx.input(|i| i.pointer.press_origin()).unwrap_or(clip.min));
                    }
                    if r.dragged() || r.drag_stopped() {
                        if let Some(at) = ctx.input(|i| i.pointer.interact_pos()) {
                            let area = Rect::from_two_pos(d.start,uv(at)).intersect(full());
                            if area.width()>0.005 && area.height()>0.005 {
                                d.area = area;
                                if r.drag_stopped() { d.picking = false; }
                            }
                        }
                    }
                });
        }
        if clip.is_positive() && d.area != full() {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground,key.with("outline"))).with_clip_rect(clip);
            let area = xf.view_rect([d.area.min.x*wh.x,d.area.min.y*wh.y,d.area.max.x*wh.x,d.area.max.y*wh.y]);
            painter.rect_filled(area,2.,blue.gamma_multiply(0.10));
            painter.rect_stroke(area,2.,(2.,blue),egui::StrokeKind::Inside);
        }
    }
    *ui.visuals_mut() = visuals.clone();
    egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(10.).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(5.,9.);
            ui.spacing_mut().interact_size.y = 29.;
            ui.spacing_mut().slider_width = (ui.available_width()-130.).clamp(50.,160.);
            ui.spacing_mut().button_padding = vec2(5.,4.);
            ui.horizontal_wrapped(|ui| {
                for (j, m) in MODES.iter().enumerate() {
                    ui.selectable_value(&mut d.mode, j, *m);
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let label = if d.picking {"取消框选"} else if d.area == full() {"创建选区"} else {"重新框选"};
                if ui.add(egui::Button::new(egui::RichText::new(label).color(egui::Color32::WHITE)).fill(blue)).clicked(){
                    d.picking = !d.picking;
                }
                if ui.add_enabled(d.area != full(),egui::Button::new("清除选区")).clicked(){
                    d.area = full(); d.picking = false;
                }
            });
            if d.picking { ui.colored_label(blue,"在右侧当前页拖动框选，Esc 取消"); }
            else if d.area == full() { ui.small("当前范围 · 整页"); }
            else { ui.small(format!("选区 · {:.0}% × {:.0}%",d.area.width()*100.,d.area.height()*100.)); }
            if let Some((img, tex)) = &d.raster {
                let size = tex.size_vec2();
                let size = size * (ui.available_width() / size.x).min((if d.large { 490. } else { 236. }) / size.y);
                let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), size.y), egui::Sense::drag());
                let r = Rect::from_center_size(r.center(), size);
                ui.painter().image(tex.id(), r, full(), egui::Color32::WHITE);
                if let Some(at) = res.interact_pointer_pos() {
                    let to_uv = |p: Pos2| ((r.clamp(p) - r.min) / r.size()).to_pos2();
                    if res.drag_started() {
                        d.start = to_uv(ctx.input(|i| i.pointer.press_origin()).unwrap_or(at))
                    }
                    if res.dragged() {
                        let area = Rect::from_two_pos(d.start, to_uv(at));
                        if area.width() > 0.005 && area.height() > 0.005 {
                            d.area = area;
                        }
                    }
                }
                let screen = |p: Pos2| r.min + p.to_vec2() * r.size();
                ui.painter().rect_stroke(
                    Rect::from_min_max(screen(d.area.min), screen(d.area.max)),
                    0.,
                    (1.5, egui::Color32::from_rgb(35, 144, 255)),
                    egui::StrokeKind::Inside,
                );
                ui.horizontal_wrapped(|ui| {

                    if ui.add_enabled(selection.is_some(), egui::Button::new("选中图片")).clicked() {
                        if let Some(a) = selection.filter(|a| a.is_positive()) {
                            d.area = a;
                        }
                    }
                    if ui.button("刷新").clicked() {
                        d.token = None;
                    }
                    ui.toggle_value(&mut d.large, "放大");
                    });
                ui.small(format!("第 {} 页 · {} × {} px", page + 1, img.width(), img.height()));
                ui.separator();

            } else {
                ui.spinner();
            }
            ui.horizontal(|ui| {
                ui.strong("模型与服务");
                if ui.button("API 配置").clicked() {
                    config = true;
                }

            });
            for (i, s) in d.seats.iter_mut().enumerate() {
                if i != 0 && !s.is_local() && d.keys[i].key.is_empty() && !s.enabled {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.enabled, &s.name);
                    egui::ComboBox::from_id_salt(("aiModel", i)).width((ui.available_width()-8.).max(60.)).truncate().selected_text(&s.model).show_ui(ui, |ui| {
                        for id in &s.alternatives {
                            ui.selectable_value(&mut s.model, id.clone(), id);
                        }
                    });
                });
            }
            ui.separator();
            ui.strong("提示词");
            ui.add(egui::TextEdit::multiline(&mut d.prompt).desired_rows(4).desired_width(f32::INFINITY).hint_text("描述希望生成或修改的内容…"));
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("参考图 {}", d.refs.len()));
                if ui.button("添加…").clicked() {
                    if let Some(file) = rfd::FileDialog::new().add_filter("图片", &["png", "jpg", "jpeg", "webp"]).pick_file() {
                        match image::open(file).map_err(|e| e.to_string()).and_then(|im| png(&im.thumbnail(2048, 2048).to_rgba8())) {
                            Ok(data) => d.refs.push(Arc::new(data)),
                            Err(e) => d.status = e,
                        }
                    }
                }
                if ui.button("粘贴").clicked() {
                    if let Some(img) = arboard::Clipboard::new()
                        .ok()
                        .and_then(|mut c| c.get_image().ok())
                        .and_then(|v| RgbaImage::from_raw(v.width as u32, v.height as u32, v.bytes.into_owned()))
                        .and_then(|v| png(&v).ok())
                    {
                        d.refs.push(Arc::new(img))
                    } else {
                        d.status = "剪贴板中没有图片".into();
                    }
                }
                if ui.button("当前页").clicked() {
                    if let Some(v) = d.raster.as_ref().and_then(|(v, _)| png(v).ok()) {
                        d.refs.push(Arc::new(v))
                    }
                }
                if ui.button("清空").clicked() {
                    d.refs.clear()
                }
            });
            ui.separator();
            ui.strong("融合与输出");
            ui.add(egui::Slider::new(&mut d.edge, 0..=100).suffix("%").text("边缘融合"));
            ui.add(egui::Slider::new(&mut d.deep, 0..=100).suffix("%").text("深度融合"));
            ui.horizontal(|ui| {
                ui.label("生成数量");
                for n in 1..=4 {
                    ui.selectable_value(&mut d.count, n, n.to_string());
                }
            });
            ui.horizontal(|ui| {
                ui.label("目标");
                ui.selectable_value(&mut d.auto, true, "新建图层");
                ui.selectable_value(&mut d.auto, false, "候选图库");
            });
            let scope = if d.mode == 2 {
                "仅提示词"
            } else if d.area == full() {
                "当前整页"
            } else {
                "框选区域"
            };
            ui.small(format!("发送{scope}及 {} 张参考图至勾选的服务商，可能收费", d.refs.len()));
            if ui
                .add_enabled(
                    !d.picking && d.pending == 0 && d.raster.is_some() && d.token == Some(token),
                    egui::Button::new(format!("提交{}", MODES[d.mode])).min_size(vec2(ui.available_width(), 32.)),
                )
                .clicked()
            {
                let a = d.area;
                let rect = info.view_rect_to_user([a.min.x * wh.x, a.min.y * wh.y, a.max.x * wh.x, a.max.y * wh.y]).map(f64::from);
                let img = d.raster.as_ref().unwrap().0.clone();
                d.status = "请勾选已配置的服务商".into();
                for (i, s) in d.seats.iter().enumerate().filter(|(_, s)| s.enabled) {
                    let mut seat = s.clone();
                    seat.quantity = d.count;
                    let key = d.keys[i].key.clone();
                    let tx = d.tx.clone();
                    let wake = ctx.clone();
                    let (auto, edge, deep, mode, rotation) = (d.auto, d.edge, d.deep, d.mode, info.rotation);
                    let prompt = format!(
                        "{} {}",
                        [
                            "移除指定内容并自然补全背景。",
                            "只修改要求的内容，保留原布局和其他细节。",
                            "",
                            "扩展画面并自然延续背景。",
                            "生成连续分镜图。"
                        ][mode],
                        d.prompt
                    );
                    let doc = format!("{id:?}");
                    let mut inputs = d.refs.clone();
                    let img = img.clone();
                    d.pending += 1;
                    d.status = "正在生成…".into();
                    std::thread::spawn(move || {
                        let start = Instant::now();
                        let result = (|| -> Result<Vec<Candidate>, String> {
                            let (w, h) = img.dimensions();
                            let x = (a.min.x * w as f32) as u32;
                            let y = (a.min.y * h as f32) as u32;
                            let w = ((a.width() * w as f32).round() as u32).max(1).min(w - x);
                            let h = ((a.height() * h as f32).round() as u32).max(1).min(h - y);
                            if mode != 2 {
                                inputs.insert(0, Arc::new(png(&image::imageops::crop_imm(&*img, x, y, w, h).to_image())?));
                            }
                            let reply = network::send(&seat, &key, &prompt, &inputs, None, false, None, false, &0.into())?;
                            let mut items = vec![];
                            for bytes in reply.images {
                                let im = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
                                let thumb = texture(&wake, &im.thumbnail(220, 160).to_rgba8());
                                let mut im = im.resize_exact(w, h, image::imageops::FilterType::Lanczos3).to_rgba8();
                                blend(&mut im, edge, deep);
                                let im = match rotation {
                                    90 => image::imageops::rotate270(&im),
                                    180 => image::imageops::rotate180(&im),
                                    270 => image::imageops::rotate90(&im),
                                    _ => im,
                                };
                                items.push(Candidate {
                                    doc: doc.clone(),
                                    page,
                                    rect,
                                    png: Arc::new(png(&im)?),
                                    thumb,
                                    label: format!("{} · {} · {:.1} 秒", seat.name, seat.model, start.elapsed().as_secs_f32()),
                                });
                            }
                            Ok(items)
                        })();
                        let _ = tx.send(Event::Done(result, auto, token));
                        wake.request_repaint();
                    });
                }
            }
            ui.label(&d.status);
            ui.separator();
            ui.strong(format!("候选图库 · {} 条", d.history.len()));
            for item in &d.history {
                ui.horizontal_wrapped(|ui| {
                    ui.image((item.thumb.id(), item.thumb.size_vec2() * 0.38));
                    ui.label(&item.label);
                    if ui.button("＋ 放回原页").clicked() {
                        d.status = if apply(app, ctx, item) { "已添加图层" } else { "请回到原文档和原页" }.into();
                    }
                });
            }
        });
    });
    if config {
        egui::Window::new("AI 创作台 · API 配置")
            .id(Id::unique("ai-config-v2"))
            .frame(frame)
            .title_bar(false)
            .default_size(vec2(830., height.min(570.)))
            .vscroll(true)
            .show(ctx, |ui| {
                title(ui, "AI 创作台 · API 配置", &mut config);
                d.configure(ui);
            });
    }
    d.config = config;

}
