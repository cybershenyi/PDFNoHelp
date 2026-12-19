//! PDFNoHelp checks public release notes only. Installation stays user initiated.
use semver::Version;
use std::sync::mpsc::{Receiver, TryRecvError};
const API: &str = "https://api.github.com/repos/cybershenyi/PDFNoHelp/releases/latest";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
struct Release {
    version: Version,
    notes: String,
}
fn parse(json: &str) -> Option<Release> {
    let obj: serde_json::Value = serde_json::from_str(json).ok()?;
    if obj.get("draft")?.as_bool()? || obj.get("prerelease")?.as_bool()? {
        return None;
    }
    let version = Version::parse(obj.get("tag_name")?.as_str()?.strip_prefix('v')?).ok()?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return None;
    }
    let notes = obj.get("body").and_then(|s| s.as_str()).unwrap_or_default().chars().take(8000).collect();
    Some(Release { version, notes })
}
fn fetch() -> Option<Release> {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let agent = ureq::Agent::config_builder().tls_config(tls).timeout_global(Some(std::time::Duration::from_secs(15))).build().new_agent();
    let mut response = agent.get(API).header("User-Agent", "PDFNoHelp").call().ok()?;
    parse(&response.body_mut().with_config().limit(1024 * 1024).read_to_string().ok()?)
}
fn skip_path() -> Option<std::path::PathBuf> {
    Some(crate::settings::resolution().dir.as_ref()?.join("skipped-release.txt"))
}
#[derive(Default)]
pub(crate) struct Checks {
    manual: bool,
    pending: Option<Receiver<Option<Release>>>,
    latest: Option<Release>,
}
impl Checks {
    pub(crate) fn request(&mut self) {
        self.manual = true;
    }
}
impl crate::PdfCraftApp {
    pub fn enable_release_notices(&mut self) {
        self.release_checks = Some(Checks::default());
    }
    pub(crate) fn release_tick(&mut self, ctx: &egui::Context) {
        let Some(checks) = &mut self.release_checks else { return };
        let today = self.session.today();
        let automatic = std::mem::take(&mut self.startup_check) && self.update_check_at_start && self.last_update_prompt_day != Some(today);
        if checks.pending.is_none() && (checks.manual || automatic) {
            self.last_update_prompt_day = Some(today);
            let (tx, rx) = std::sync::mpsc::channel();
            checks.pending = Some(rx);
            let wake = ctx.clone();
            let _ = std::thread::Builder::new().name("release-notes".into()).spawn(move || {
                let _ = tx.send(fetch());
                wake.request_repaint();
            });
            ctx.request_repaint_after(std::time::Duration::from_secs(16));
        }
        let Some(rx) = &checks.pending else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(_) => None,
        };
        checks.pending = None;
        let manual = std::mem::take(&mut checks.manual);
        match result {
            Some(r) if Version::parse(CURRENT).is_ok_and(|v| r.version > v) => {
                let skipped = skip_path().and_then(|p| std::fs::read_to_string(p).ok());
                if manual || skipped.as_deref() != Some(r.version.to_string().as_str()) {
                    checks.latest = Some(r);
                }
            }
            Some(_) if manual => self.notify("已是最新版本"),
            None if manual => self.notify("未能连接 GitHub，请稍后重试"),
            _ => {}
        }
    }
    pub(crate) fn release_modal(&mut self, ctx: &egui::Context) {
        if self.modal_open() || self.full_screen_document() {
            return;
        }
        let Some(checks) = &mut self.release_checks else { return };
        let Some(r) = &checks.latest else { return };
        let mut action = 0;
        let dialog = egui::Modal::new(egui::Id::unique("pdfnohelp.release")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 60.).clamp(180., 460.));
            ui.heading(format!("发现新版本 · PDF不求人 {}", r.version));
            ui.weak(format!("当前版本 {CURRENT}"));
            ui.separator();
            ui.strong("本次更新");
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() * 0.5).min(320.)).show(ui, |ui| {
                for line in r.notes.lines().map(str::trim).filter(|s| !s.is_empty()).take(60) {
                    if let Some((title, detail)) = line.trim_start_matches("- ").strip_prefix("**").and_then(|s| s.split_once("**")) {
                        ui.strong(title);
                        ui.label(detail.trim());
                    } else {
                        ui.label(line);
                    }
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                if ui.button("前往 GitHub 下载").clicked() {
                    action = 1;
                }
                if ui.button("稍后提醒").clicked() {
                    action = 2;
                }
                if ui.button("跳过此版本").clicked() {
                    action = 3;
                }
            });
        });
        if dialog.should_close() && action == 0 {
            action = 2;
        }
        if action != 0 {
            let version = r.version.to_string();
            checks.latest = None;
            if action == 1 {
                self.open_url(&format!("{}/tag/v{version}", super::updates::RELEASES_PAGE));
            }
            if action == 3 && !skip_path().is_some_and(|p| std::fs::write(p, version).is_ok()) {
                self.notify("未能保存跳过设置");
            }
        }
    }
}
#[test]
fn accepts_only_stable_tags() {
    let body = r#"{"draft":false,"prerelease":false,"tag_name":"v0.23.10","body":"**更新**"}"#;
    assert!(parse(body).is_some_and(|r| r.version > Version::new(0, 23, 9)));
    assert!(parse(&body.replace("false", "true")).is_none());
    assert!(parse(&body.replace("10", "10-beta.1")).is_none());
}
