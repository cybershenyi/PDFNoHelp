use super::*;
use std::sync::atomic::{AtomicU8, Ordering};

fn stage(state: &AtomicU8, n: u8) -> Result<(), String> {
    state.try_update(Ordering::Relaxed, Ordering::Relaxed, |x| (x != 255).then_some(n)).map(|_| ()).map_err(|_| "已停止".into())
}

fn request(client: &ureq::Agent, url: &str, key: &str, body: Option<(&str, &[u8])>) -> Result<Value, String> {
    let auth = format!("Bearer {}", key.trim());
    let mut res = match body {
        Some((mime, data)) => client.post(url).header("Authorization", auth).header("Content-Type", mime).send(data),
        None => client.get(url).header("Authorization", auth).call(),
    }
    .map_err(error)?;
    if !res.status().is_success() {
        return Err("异步服务未接受请求，请核对根地址".into());
    }
    let data = res.body_mut().with_config().limit(2 * 1024 * 1024).read_to_vec().map_err(error)?;
    serde_json::from_slice(&data).map_err(|_| "异步服务未返回 JSON".into())
}

fn checked_id(v: &Value) -> Result<&str, String> {
    v.pointer("/data/taskId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 160 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)))
        .ok_or_else(|| "未取得有效任务编号，请先在服务商后台核对，避免重复计费".into())
}

fn result(v: &Value) -> Result<Option<Value>, String> {
    let d = &v["data"];
    match d["status"].as_str() {
        Some("success") => {
            let items: Vec<_> = d["output"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|p| p["type"].as_str().is_none_or(|t| t == "image") && p["url"].as_str().is_some_and(|u| u.starts_with("https://")))
                .collect();
            if items.is_empty() {
                return Err("任务完成但未取得图片链接".into());
            }
            Ok(Some(json!({"data":items})))
        }
        Some("fail" | "failed" | "canceled" | "cancelled") => Err("异步生成失败，请在服务商后台查看任务详情".into()),
        Some("handling" | "pending" | "waiting" | "created" | "queued" | "processing" | "running" | "archiving" | "submitted" | "generating") => {
            Ok(None)
        }
        _ => Err("无法识别异步任务状态，请到服务商后台核对".into()),
    }
}

fn inputs_for(id: &str, count: usize) -> Result<&'static str, String> {
    if count == 0 && (id.contains("/image-to-image") || id.ends_with("/edit")) {
        return Err("该模型需要输入图，请添加底图或参考图".into());
    }
    if count > 0 && id.contains("/text-to-image") {
        return Err("该模型只支持文生图，请改选图生图模型".into());
    }
    if id == "grok-imagine-image-2.0/image-to-image" {
        if count != 1 {
            return Err("Grok 2.0 仅支持一张图，已有底图时请移除附图".into());
        }
        return Ok("image");
    }
    if (id.starts_with("grok-imagine/") || id.starts_with("qwen-image")) && count > 3 {
        return Err("该模型最多接收三张输入图".into());
    }
    Ok("image_urls")
}

pub(super) fn run(seat: &Seat, key: &str, prompt: &str, inputs: &[Arc<Vec<u8>>], state: &AtomicU8) -> Result<Value, String> {
    let base = seat.base.trim_end_matches('/');
    if seat.quantity > 1 {
        return Err("异步任务每次提交一张，请将生成数量设为 1".into());
    }
    if prompt.trim().is_empty() {
        return Err("请填写提示词".into());
    }
    let field = inputs_for(&seat.model, inputs.len())?;
    if inputs.iter().any(|im| im.len() > 10_000_000) {
        return Err("输入图超过 10 MB，请缩小选区或参考图".into());
    }
    let client = agent();
    let mut urls = vec![];
    for im in inputs {
        stage(state, 1)?;
        let boundary = "----PhotoCraftStationImage9";
        let mut data =
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"input.png\"\r\nContent-Type: image/png\r\n\r\n")
                .into_bytes();
        data.extend_from_slice(im);
        data.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let v = request(&client, &format!("{base}/uploads"), key, Some((&format!("multipart/form-data; boundary={boundary}"), &data)))
            .map_err(|e| format!("上传底图或参考图失败 · {e}"))?;
        let url = v["url"].as_str().or_else(|| v["data"]["url"].as_str()).filter(|u| u.starts_with("https://")).ok_or("缺少临时图片地址")?;
        urls.push(url.to_owned());
    }
    let mut input = json!({"prompt":prompt});
    if !urls.is_empty() {
        input[field] = if field == "image" { json!(urls.first()) } else { json!(urls) };
    }
    let body = json!({"model":seat.model,"input":input}).to_string();
    stage(state, 2)?;
    let task = request(&client, &format!("{base}/tasks"), key, Some(("application/json", body.as_bytes()))).map_err(|e| format!("提交任务 · {e}"))?;
    let id = checked_id(&task)?;
    let deadline = Instant::now() + Duration::from_secs(600);
    while Instant::now() < deadline {
        stage(state, 3)?;
        std::thread::sleep(Duration::from_secs(2));
        stage(state, 3)?;
        let reply = request(&client, &format!("{base}/tasks/{id}"), key, None).map_err(|e| format!("查询任务 {id} · {e}"))?;
        if let Some(items) = result(&reply).map_err(|e| format!("{e} · {id}"))? {
            stage(state, 4)?;
            return Ok(items);
        }
    }
    Err(format!("等待超时，请在后台查看任务 {id}，不要重复提交"))
}
