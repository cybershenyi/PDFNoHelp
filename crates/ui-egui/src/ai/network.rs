//! Provider adapters. Keys are never persisted with account JSON. Authenticated
//! requests reject redirects. Image downloads use a fresh unauthenticated request.
use super::*;
mod tasks;
use b64::engine::general_purpose::STANDARD;
const LIMIT: u64 = 80 * 1024 * 1024;

pub(super) struct Reply {
    pub(super) images: Vec<Vec<u8>>,
}
fn error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401 | 403) => "认证失败，请检查当前账户密钥及权限".into(),
        ureq::Error::StatusCode(429) => "请求过于频繁或额度不足".into(),

        ureq::Error::StatusCode(400 | 422) => "请求参数不兼容，请确认模型是否支持当前编辑方式".into(),
        ureq::Error::StatusCode(413) => "上传内容过大（HTTP 413），请缩小选区或参考图".into(),
        ureq::Error::StatusCode(404) => "未找到接口或模型，请核对根地址和模型 ID".into(),
        ureq::Error::Timeout(stage) => format!("请求超时（{stage:?}），请检查代理和网络"),
        ureq::Error::HostNotFound => "域名解析失败".into(),
        ureq::Error::ConnectionFailed => "无法连接服务，请检查网络和代理".into(),
        ureq::Error::Io(e) => format!("网络读写失败（{:?}）", e.kind()),
        ureq::Error::Tls(_) => "无法建立安全连接，请检查证书".into(),
        ureq::Error::StatusCode(code) => format!("服务返回 HTTP {code}"),
        _ => "请求失败，请检查网络、模型和接口地址".into(),
    }
}
// Never echo free-form provider messages, which may contain keys, data URLs or prompt text.
fn invalid_request(status: u16, raw: &[u8]) -> String {
    let body: Value = serde_json::from_slice(raw).unwrap_or_default();
    let e = body.get("error").unwrap_or(&body);
    let code = e["code"].as_str().or_else(|| e["type"].as_str()).unwrap_or_default();
    let param = e["param"].as_str().unwrap_or_default();
    let msg = e["message"].as_str().unwrap_or_default().to_lowercase();
    let reason = match code {
        "content_policy_violation" | "moderation_blocked" | "safety_violations" => "服务商内容审核未通过",
        "invalid_image" | "invalid_image_format" | "image_parse_error" => "无法解析输入图片，请检查图片格式",
        "image_too_large" | "invalid_image_size" => "输入图片尺寸或体积超限",
        "unsupported_parameter" | "unsupported_value" => "该模型不支持这个参数或取值",
        "model_not_found" => "模型不可用，请检查模型 ID 和权限",
        _ if msg.contains("safety system") || msg.contains("content policy") => "服务商内容审核未通过",
        _ => "服务商拒绝了请求",
    };
    let mut out = format!("{reason} · HTTP {status}");
    for s in [code, param] {
        if !s.is_empty() && s.len() <= 52 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._[]".contains(&b)) {
            out.push_str(" · ");
            out.push_str(s);
        }
    }
    out
}
fn proxy() -> Option<ureq::Proxy> {
    // All AI endpoints are HTTPS. ureq tries ALL_PROXY first, including SOCKS
    // proxies unsupported by this build. Honor the more specific HTTPS route.
    for name in ["HTTPS_PROXY", "https_proxy"] {
        let Ok(value) = std::env::var(name) else { continue };
        let Ok(p) = ureq::Proxy::new(&value) else { continue };
        if !matches!(p.protocol(), ureq::ProxyProtocol::Http | ureq::ProxyProtocol::Https) {
            continue;
        }
        let mut builder = ureq::Proxy::builder(p.protocol()).host(p.host()).port(p.port()).resolve_target(p.resolve_target());
        if let Some(user) = p.username() {
            builder = builder.username(user);
        }
        if let Some(pass) = p.password() {
            builder = builder.password(pass);
        }
        if let Ok(skip) = std::env::var("NO_PROXY").or_else(|_| std::env::var("no_proxy")) {
            for item in skip.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                builder = builder.no_proxy(item);
            }
        }
        if let Ok(proxy) = builder.build() {
            return Some(proxy);
        }
    }
    if let Some(p) = ureq::Proxy::try_from_env() {
        return Some(p);
    }
    #[cfg(target_os = "macos")]
    {
        let data = std::process::Command::new("/usr/sbin/scutil").arg("--proxy").output().ok()?;
        let text = String::from_utf8(data.stdout).ok()?;
        let read = |k: &str| text.lines().filter_map(|s| s.trim().split_once(" : ")).find(|(key, _)| *key == k).map(|(_, v)| v);
        if read("HTTPSEnable") == Some("1") {
            let url = format!("http://{}:{}", read("HTTPSProxy")?, read("HTTPSPort")?.parse::<u16>().ok()?);
            return ureq::Proxy::new(&url).ok();
        }
    }
    None
}
fn agent() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .proxy(proxy())
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_global(Some(Duration::from_secs(300)))
            .max_redirects(0)
            .build(),
    )
}
pub(super) fn models(base: &str, key: &str, gemini: bool) -> Result<Vec<String>, String> {
    if base == ARK_PLAN {
        // A missing model is rejected before inference. Never send user content in a probe.
        let mut response = agent()
            .post(format!("{ARK_PLAN}/images/generations"))
            .header("Authorization", format!("Bearer {key}"))
            .header("Content-Type", "application/json")
            .config()
            .http_status_as_error(false)
            .build()
            .send("{}")
            .map_err(error)?;
        let status = response.status().as_u16();
        if status != 400 {
            return Err(error(ureq::Error::StatusCode(status)));
        }
        let raw = response.body_mut().with_config().limit(65536).read_to_vec().map_err(error)?;
        let body: Value = serde_json::from_slice(&raw).unwrap_or_default();
        if body["error"]["code"] == "MissingParameter" && body["error"]["message"].as_str().is_some_and(|s| s.contains("model")) {
            return Ok(vec![]);
        }
        return Err("套餐接口返回了未预期的响应，未验证密钥".into());
    }
    let base = base.trim_end_matches('/');
    let req = agent().get(format!("{base}/models"));
    let mut response =
        if base == GEMINI || gemini { req.header("x-goog-api-key", key) } else { req.header("Authorization", format!("Bearer {key}")) }
            .call()
            .map_err(error)?;
    let raw = response.body_mut().with_config().limit(2 * 1024 * 1024).read_to_vec().map_err(error)?;
    let json: Value = serde_json::from_slice(&raw).map_err(|_| "模型列表无法读取")?;
    parse_model_list(if gemini { GEMINI } else { base }, &json)
}

fn parse_model_list(base: &str, json: &Value) -> Result<Vec<String>, String> {
    let unavailable = "未获取到在线模型列表，仍可使用已配置的模型。";
    let list: Vec<_> = json[if base == GEMINI { "models" } else { "data" }]
        .as_array()
        .ok_or(unavailable)?
        .iter()
        .filter_map(|v| {
            if base == GEMINI {
                v["name"].as_str()?.strip_prefix("models/").filter(|s| s.contains("image") || s.contains("banana"))
            } else {
                v["id"].as_str()
            }
        })
        .filter(|s| s.len() <= 255 && !s.to_ascii_lowercase().contains("claude"))
        .take(300)
        .map(str::to_string)
        .collect();
    if list.is_empty() {
        return Err(unavailable.into());
    }
    Ok(list)
}
fn json_request(seat: &Seat, base: &str, prompt: &str, inputs: &[Arc<Vec<u8>>], describe: bool) -> (String, Value) {
    let (url, mut body) = request_body(seat, base, prompt, inputs, describe);
    if !describe
        && seat.image
        && let Some(size) = seat.size_for(&seat.model)
    {
        match base {
            GEMINI => body["generationConfig"]["imageConfig"] = json!({"imageSize":size}),
            BFL => {
                if let Some((w, h)) = size.split_once('x') {
                    body["width"] = json!(w.parse::<u32>().unwrap());
                    body["height"] = json!(h.parse::<u32>().unwrap());
                }
            }
            HY => body["size"] = json!(size),
            GROK | XAI => body["resolution"] = json!(size),
            _ if seat.protocol == 1 => body["size"] = json!(size),
            _ if seat.protocol == 2 => body["parameters"]["size"] = json!(size.replace('x', "*")),
            _ => {}
        }
    }
    (url, body)
}
fn request_body(seat: &Seat, base: &str, prompt: &str, inputs: &[Arc<Vec<u8>>], describe: bool) -> (String, Value) {
    let pictures: Vec<_> = inputs.iter().map(|b| format!("data:image/png;base64,{}", STANDARD.encode(b.as_slice()))).collect();
    let n = seat.quantity.clamp(1, 4);
    if seat.image && !describe {
        match base {
            "https://api.openai.com/v1" if !inputs.is_empty() && seat.model.starts_with("gpt-image") => {
                let images: Vec<_> = pictures.into_iter().map(|data| json!({"image_url":data})).collect();
                let mut body = json!({"model":seat.model,"prompt":prompt,"images":images});
                if n > 1 {
                    body["n"] = json!(n);
                }
                if let Some(size) = seat.gpt_size() {
                    body["size"] = json!(size);
                }
                if let Some(q) = seat.gpt_quality() {
                    body["quality"] = json!(q);
                }
                return (format!("{base}/images/edits"), body);
            }
            _ if base == GEMINI || seat.protocol == 5 => {
                let mut parts = vec![json!({"text":prompt})];
                parts.extend(inputs.iter().map(|im| json!({"inlineData":{"mimeType":"image/png","data":STANDARD.encode(im.as_slice())}})));
                return (
                    format!("{base}/models/{}:generateContent", seat.model),
                    json!({"contents":[{"role":"user","parts":parts}],"generationConfig":{"responseModalities":["TEXT","IMAGE"]}}),
                );
            }
            BFL => {
                let mut body = json!({"prompt":prompt,"output_format":"png"});
                for (i, pic) in inputs.iter().enumerate() {
                    let name = if i == 0 { "input_image".to_owned() } else { format!("input_image_{}", i + 1) };
                    body[name] = json!(STANDARD.encode(pic.as_slice()));
                }
                return (format!("{base}/{}", seat.model), body);
            }
            HY => {
                let mut content = vec![json!({"type":"text","text":prompt})];
                content.extend(pictures.into_iter().map(|p| json!({"type":"image_url","image_url":{"url":p}})));
                return (
                    format!("{base}/wand/hunyuan-image/generation"),
                    json!({"model":seat.model,"task_type":if inputs.is_empty(){"text2image"}else{"image2image"},"messages":[{"role":"user","content":content}]}),
                );
            }
            GROK | XAI if !pictures.is_empty() => {
                let mut body = json!({"model":seat.model,"prompt":prompt,"n":n,"response_format":"b64_json"});
                let mut images: Vec<_> = pictures.into_iter().map(|url| json!({"type":"image_url","url":url})).collect();
                if images.len() == 1 {
                    body["image"] = images.remove(0);
                } else {
                    body["images"] = json!(images);
                }
                return (format!("{base}/images/edits"), body);
            }
            _ => {}
        }
    }
    if !describe && seat.image && (base == "https://openrouter.ai/api/v1" || seat.protocol == 4) {
        let mut contents = vec![json!({"type":"text","text":prompt})];
        contents.extend(pictures.into_iter().map(|s| json!({"type":"image_url","image_url":{"url":s}})));
        let modalities = if seat.model.starts_with("google/") { json!(["image", "text"]) } else { json!(["image"]) };
        return (
            format!("{base}/chat/completions"),
            json!({"model":seat.model,"messages":[{"role":"user","content":contents}],"modalities":modalities,"n":n}),
        );
    }
    if describe || !seat.image {
        let mut contents = vec![json!({"type":"text","text":prompt})];
        contents.extend(pictures.into_iter().map(|s| json!({"type":"image_url","image_url":{"url":s}})));
        return (format!("{base}/chat/completions"), json!({"model":seat.model,"messages":[{"role":"user","content":contents}]}));
    }
    match seat.protocol {
        1 => {
            let mut body = json!({"model":seat.model,"prompt":prompt,"response_format":"b64_json","size":"2K","watermark":seat.watermark});
            if !pictures.is_empty() {
                body["image"] = if pictures.len() == 1 { json!(pictures[0]) } else { json!(pictures) };
            }
            if n > 1 {
                body["sequential_image_generation"] = json!("auto");
                body["sequential_image_generation_options"] = json!({"max_images":n});
            }
            (format!("{base}/images/generations"), body)
        }
        2 => {
            let mut contents: Vec<_> = pictures.into_iter().map(|s| json!({"image":s})).collect();
            contents.push(json!({"text":prompt}));
            (
                format!("{base}/services/aigc/multimodal-generation/generation"),
                json!({"model":seat.model,"input":{"messages":[{"role":"user","content":contents}]},"parameters":{"n":n,"watermark":seat.watermark}}),
            )
        }
        _ => {
            let mut body = json!({"model":seat.model,"prompt":prompt,"n":n});
            if let Some(size) = seat.gpt_size() {
                body["size"] = json!(size);
            }
            if let Some(quality) = seat.gpt_quality() {
                body["quality"] = json!(quality);
            }
            if !seat.model.starts_with("gpt-image") {
                body["response_format"] = json!("b64_json");
            }
            (format!("{base}/images/generations"), body)
        }
    }
}
fn multipart(
    seat: &Seat,
    prompt: &str,
    inputs: &[Arc<Vec<u8>>],
    guide: Option<(&str, &[u8])>,
    size: Option<&str>,
) -> Result<(String, Vec<u8>), String> {
    let boundary = "----PhotoCraftStudioBoundary2898ccebfc84";
    let mut data = Vec::new();
    let count = seat.quantity.clamp(1, 4).to_string();
    let mut fields = vec![("model", seat.model.as_str()), ("prompt", prompt), ("n", &count)];
    if let Some(s) = size.or_else(|| seat.gpt_size()) {
        fields.push(("size", s));
    }
    if size.is_some() && seat.model.starts_with("gpt-image") {
        fields.extend([("quality", "high"), ("background", "opaque")]);
        if seat.model.starts_with("gpt-image-2.6-") || seat.model.starts_with("gpt-image-2.5-") {
            fields.push(("complexity", "low"));
        }
    } else if let Some(q) = seat.gpt_quality() {
        fields.push(("quality", q));
    }
    if !seat.model.starts_with("gpt-image") {
        fields.push(("response_format", "b64_json"));
    }
    for (name, value) in fields {
        if value.contains(boundary) {
            return Err("提示词包含请求分隔符".into());
        }
        data.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    }
    let mut add = |name: &str, i: usize, bytes: &[u8]| {
        data.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"input{i}.png\"\r\nContent-Type: image/png\r\n\r\n")
                .as_bytes(),
        );
        data.extend_from_slice(bytes);
        data.extend_from_slice(b"\r\n");
    };
    for (i, pic) in inputs.iter().enumerate() {
        add(if seat.model.starts_with("gpt-image") || inputs.len() > 1 { "image[]" } else { "image" }, i, pic);
    }
    if let Some((field, m)) = guide {
        add(field, inputs.len(), m);
    }
    data.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok((format!("multipart/form-data; boundary={boundary}"), data))
}
fn read_image(item: &Value, origin: &str) -> Result<Vec<u8>, String> {
    let data = item["image_url"]
        .as_str()
        .or_else(|| item["b64_json"].as_str())
        .or_else(|| item["image_url"]["url"].as_str())
        .or_else(|| item["image"].as_str())
        .or_else(|| item["url"].as_str())
        .ok_or("缺少图像")?;
    if let Some(path) = data.strip_prefix("https://") {
        // Signed output URLs are accepted only on the providers' delivery domains.
        let host = path.split('/').next().unwrap_or_default();
        if host.contains(['@', ':', '\\', '?', '#'])
            || host.is_empty()
            || (origin.strip_prefix("https://").and_then(|s| s.split('/').next()) != Some(host)
                && !(origin == HY && host.starts_with("aigc-output-image-file-") && host.ends_with(".cos.ap-guangzhou.myqcloud.com"))
                && !(matches!(origin, "https://api.hiapi.sh/v1" | "https://api.hiapi.ai/v1")
                    && (host.ends_with(".hiapi.ai") || host.ends_with(".hiapi.sh")))
                && !(origin == BFL && (host.ends_with(".bfl.ai") || host.ends_with(".bfl.delivery")))
                && ![".aliyuncs.com", ".volces.com", ".volccdn.com", ".openai.com", ".blob.core.windows.net", ".x.ai"]
                    .iter()
                    .any(|suffix| host.ends_with(suffix)))
        {
            return Err("请将中转站配置为返回 b64_json 图像".into());
        }
        let mut response = agent().get(data).call().map_err(error)?;
        if !response.status().is_success() {
            return Err("图像下载未完成".into());
        }
        return response.body_mut().with_config().limit(32 * 1024 * 1024).read_to_vec().map_err(error);
    }
    STANDARD.decode(data.split_once(";base64,").map_or(data, |v| v.1)).map_err(|_| "图像数据无效".to_owned())
}
fn gemini_images(v: &Value) -> Vec<Value> {
    v["candidates"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|c| c["content"]["parts"].as_array().into_iter().flatten())
        .filter(|p| p["thought"] != true)
        .filter_map(|p| p["inlineData"]["data"].as_str().or_else(|| p["inline_data"]["data"].as_str()))
        .map(|b| json!({"b64_json":b}))
        .collect()
}

fn poll_flux(v: &Value, key: &str) -> Result<Value, String> {
    let url = v["polling_url"].as_str().ok_or("FLUX 未返回任务地址")?;
    let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("无效的 FLUX 任务地址")?;
    if !host.ends_with(".bfl.ai") || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b)) || !path.starts_with("v1/get_result?") {
        return Err("已拒绝非官方 FLUX 任务地址".into());
    }
    let client = agent();
    for _ in 0..120 {
        std::thread::sleep(Duration::from_secs(2));
        let mut r = client.get(url).header("x-key", key).call().map_err(error)?;
        let bytes = r.body_mut().with_config().limit(1024 * 1024).read_to_vec().map_err(error)?;
        let item: Value = serde_json::from_slice(&bytes).map_err(|_| "FLUX 任务格式错误")?;
        match item["status"].as_str() {
            Some("Ready") => return Ok(json!({"url":item["result"]["sample"]})),
            Some("Pending" | "Processing") => continue,
            _ => return Err("FLUX 未能完成任务，请检查任务状态".into()),
        }
    }
    Err("FLUX 等待超时".into())
}
pub(super) fn send(
    seat: &Seat,
    key: &str,
    prompt: &str,
    inputs: &[Arc<Vec<u8>>],
    mask: Option<&[u8]>,
    describe: bool,
    gpt_edit: Option<(bool, bool)>,
    studio: bool,
    state: &std::sync::atomic::AtomicU8,
) -> Result<Reply, String> {
    if !seat.valid() || (key.trim().is_empty() && !seat.is_local()) {
        return Err("请先配置接口和密钥".into());
    }
    if suspect_key(&seat.model) || (!key.trim().is_empty() && seat.model.trim() == key.trim()) {
        return Err("模型 ID 疑似密钥，请先移除或修改".into());
    }
    if inputs.iter().map(|v| v.len()).sum::<usize>() > 48 * 1024 * 1024 {
        return Err("发送图片过大，请缩小参考范围".into());
    }
    let base = seat.base.trim_end_matches('/');
    if base == super::ARK_PLAN && !super::SEED_PLAN_MODELS.contains(&seat.model.as_str()) {
        return Err("请在接口预设中选择 Agent Plan 支持的豆包模型".into());
    }
    if matches!(base, GEMINI | BFL | HY) && describe {
        return Err("该官方图像接口不支持此分析操作".into());
    }
    if (matches!(base, GEMINI | BFL) || seat.protocol == 5)
        && (seat.model.is_empty() || !seat.model.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) || seat.model.starts_with('.'))
    {
        return Err("请使用官方模型 ID，不含路径前缀".into());
    }
    let reference_json = studio && base == "https://api.openai.com/v1" && seat.model.starts_with("gpt-image") && mask.is_none() && gpt_edit.is_none();
    if suspect_key(&seat.model) || seat.model.trim().is_empty() {
        return Err("请先填写正确的模型 ID".into());
    }
    let v: Value = if seat.tasks_api() && seat.image && !describe {
        if !seat.visible_model(&seat.model, None) {
            return Err("请选择图像模型".into());
        }
        tasks::run(seat, key, prompt, inputs, state)?
    } else {
        let (url, mime, data) = if !reference_json
            && !matches!(base, "https://openrouter.ai/api/v1" | GEMINI | BFL | HY | GROK | XAI)
            && matches!(seat.protocol, 0 | 6)
            && !inputs.is_empty()
            && seat.image
            && !describe
        {
            let (kind, bytes) = multipart(seat, prompt, inputs, mask.map(|m| ("mask", m)), None)?;
            (format!("{base}/images/edits"), kind, bytes)
        } else {
            let (url, v) = json_request(seat, base, prompt, inputs, describe);
            (url, "application/json".to_owned(), v.to_string().into_bytes())
        };
        let request = agent().post(url).header("Content-Type", mime);
        let request = if base == GEMINI || seat.protocol == 5 {
            request.header("x-goog-api-key", key.trim())
        } else if base == BFL {
            request.header("x-key", key.trim())
        } else if key.trim().is_empty() {
            request
        } else {
            request.header("Authorization", format!("Bearer {}", key.trim()))
        };
        let mut response = request.config().http_status_as_error(false).build().send(data.as_slice()).map_err(error)?;
        drop(data);
        let status = response.status().as_u16();
        if status == 404 {
            let raw = response.body_mut().with_config().limit(64 * 1024).read_to_vec().unwrap_or_default();
            if String::from_utf8_lossy(&raw).to_ascii_lowercase().contains("has not activated the model") {
                return Err("当前账号尚未开通所选模型。请用此密钥所属账号登录火山方舟控制台，开通该模型后重试，或切换到已开通的模型。".into());
            }
        }
        if matches!(status, 400 | 422) {
            let raw = response.body_mut().with_config().limit(64 * 1024).read_to_vec().unwrap_or_default();
            return Err(invalid_request(status, &raw));
        }
        if status >= 400 {
            return Err(error(ureq::Error::StatusCode(status)));
        }
        if !response.status().is_success() {
            return Err("请使用最终服务地址，未跟随重定向".into());
        }
        let data = response.body_mut().with_config().limit(LIMIT).read_to_vec().map_err(error)?;
        serde_json::from_slice(&data).map_err(|_| "回复格式错误")?
    };
    let normalized = match base {
        _ if base == GEMINI || seat.protocol == 5 => Some(gemini_images(&v)),
        HY => Some(vec![json!({"url":v.pointer("/choices/0/delta/image/url").ok_or("混元未返回最终图片")?})]),
        BFL => Some(vec![poll_flux(&v, key)?]),
        _ => None,
    };
    let items = normalized
        .as_ref()
        .or_else(|| v["data"].as_array())
        .or_else(|| v["choices"][0]["message"]["images"].as_array())
        .or_else(|| v["choices"][0]["message"]["content"].as_array())
        .or_else(|| v["output"]["choices"][0]["message"]["content"].as_array())
        .ok_or("服务未返回图像")?;
    let mut images = Vec::new();
    for item in items
        .iter()
        .filter(|p| p.get("image_url").is_some() || p.get("image").is_some() || p.get("url").is_some() || p.get("b64_json").is_some())
        .take(seat.quantity.clamp(1, 4) as usize)
    {
        let bytes = read_image(item, base)?;
        let dims = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|_| "图像格式错误")?
            .into_dimensions()
            .map_err(|_| "图像尺寸无效")?;
        if dims.0 == 0 || dims.1 == 0 || u64::from(dims.0) * u64::from(dims.1) > 36_000_000 {
            return Err("返回图像尺寸超限".into());
        }
        images.push(bytes);
    }
    if images.is_empty() {
        return Err("未返回图片".into());
    }
    Ok(Reply { images })
}
