//! Values on the wire, keyed by model because one account can submit several models.
use super::*;
const BASIC: &[&str] = &["1024x1024", "1536x1024", "1024x1536"];
const GPT: &[&str] = &[
    "1024x1024",
    "1536x1024",
    "1024x1536",
    "1536x864",
    "864x1536",
    "1920x1088",
    "1088x1920",
    "2048x2048",
    "2560x1440",
    "1440x2560",
    "2880x2880",
    "3840x2160",
    "2160x3840",
];
const STANDARD: &[&str] = &["1024x1024", "1536x1024", "1024x1536", "1920x1088", "1088x1920", "2048x2048"];
impl Seat {
    fn modern(model: &str) -> bool {
        model.starts_with("gpt-image-2.5-") || model.starts_with("gpt-image-2.6-")
    }
    pub(super) fn choices(&self, model: &str) -> &'static [&'static str] {
        match self.base.trim_end_matches('/') {
            GEMINI if model.starts_with("gemini-3.1-flash-image") => &["512", "1K", "2K", "4K"],
            GEMINI if model.starts_with("gemini-3-pro-image") => &["1K", "2K", "4K"],
            BFL if model.starts_with("flux-2-") => STANDARD,
            HY if model == "hy-image-v3.5-preview" => &["1024x1024", "1536x1024", "1024x1536", "2048x2048", "3840x2160", "2160x3840", "4096x4096"],
            HY if model == "hy-image-v3.5" => STANDARD,
            GROK | XAI if model.starts_with("grok-imagine-image") => &["1k", "2k"],
            ARK_PLAN if SEED_PLAN_MODELS.contains(&model) => &["1K", "1.5K", "2K", "1920x1080", "1080x1920", "2048x2048", "2560x1440", "1440x2560"],
            _ if self.protocol == 1 && model.starts_with("doubao-seedream-5-0") => {
                &["1K", "1.5K", "2K", "1920x1080", "1080x1920", "2048x2048", "2560x1440", "1440x2560"]
            }
            _ if self.protocol == 1 && (model.starts_with("doubao-seedream-5-5") || model.starts_with("doubao-seedream-5.5")) => {
                &["1K", "1.5K", "2K", "1920x1080", "1080x1920", "2048x2048", "2560x1440", "1440x2560", "2880x2880", "3840x2160", "2160x3840"]
            }
            _ if self.protocol == 2 && (model.starts_with("qwen-image-2.1") || model.starts_with("qwen-image-3.0")) => STANDARD,
            _ if self.protocol == 0 && (Self::modern(model) || model == "gpt-image-2") => GPT,
            _ if self.protocol == 0 && model.starts_with("gpt-image") => BASIC,
            _ => &[],
        }
    }
    pub(super) fn size_for(&self, model: &str) -> Option<&'static str> {
        let i = self.model_sizes.get(model).copied().unwrap_or(if model.starts_with("gpt-image") { self.create_size } else { 0 });
        self.choices(model).get(i.wrapping_sub(1) as usize).copied()
    }
    pub(super) fn quality(&self) -> Option<&'static str> {
        if !self.model.starts_with("gpt-image") {
            return None;
        }
        let i = self.model_quality.get(&self.model).copied().unwrap_or(self.create_quality);
        if i > 3 && !Self::modern(&self.model) {
            return None;
        }
        ["low", "medium", "high", "xhigh", "max"].get(i.wrapping_sub(1) as usize).copied()
    }
}
