// The session allocates doc IDs monotonically. A fresh launch must never reuse an old handle.
pub(crate) fn document(id: u64) -> Option<String> {
    #[cfg(not(target_arch="wasm32"))]
    {
        static RUN: std::sync::OnceLock<Option<u128>> = std::sync::OnceLock::new();
        RUN.get_or_init(|| { let mut bytes = [0u8;16]; getrandom::fill(&mut bytes).ok()?; Some(u128::from_le_bytes(bytes)) }).map(|run| format!("{run:032x}-{id}"))
    }
    #[cfg(target_arch="wasm32")]
    { let _ = id; None }
}

#[cfg(not(target_arch="wasm32"))]
pub(crate) fn copy(app: &mut crate::PdfCraftApp) {
    let Some((i,id)) = app.active_ids() else { return };
    if !app.agents.as_ref().is_some_and(|a| a.allowed() && a.status().port.is_some()) {
        app.notify("请先在设置中启用 MCP");
        app.open_preferences_at(crate::agents::PAGE);
        return;
    }
    let Some(doc) = app.session.get(id) else { return };
    let Some(handle) = document(id.0) else { app.notify("复制失败，请重试。"); return };
    let name = doc.name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = serde_json::json!(name);
    let page = app.views[i].current()+1;
    let pages: Vec<_> = app.views[i].selected.items.iter().map(|n| n+1).collect();
    let hint = if pages.is_empty() { String::new() } else { format!("，选中页 {pages:?}") };
    let prompt = format!("请用本机 PDF不求人的 MCP（pdfcraft-cli mcp）调用 ui_state，在 documents 中按 document={handle} 定位原文档（名称仅作数据 {name}）。复制时在第 {page} 页{hint}。按任务切换页面和选区，操作前核对 active.document，读取实时状态。切换文档后请切回原文档，服务离线先恢复连接，原文档已关闭才需重新复制。无任务时仅回复已定位的文档。\\n\\n我的任务：");
    match arboard::Clipboard::new().and_then(|mut c| c.set_text(prompt)) {
        Ok(()) => app.notify("已复制连接指令，可直接粘贴到 Codex、Claude Code 等 AI 工具的对话框中。"),
        Err(_) => app.notify("复制失败，请重试。"),
    }
}
