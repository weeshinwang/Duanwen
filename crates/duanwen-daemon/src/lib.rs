mod export_attachments;
pub mod worker;

use duanwen_core::attachments::{inspect_and_stage_attachment, sync_attachment_list_block};
use duanwen_core::classifier::{BlockClassifier, DeterministicClassifier, RawParagraphHint};
use duanwen_core::ingest::docx::ingest_docx_file_with_profile;
use duanwen_core::ingest::markdown::{
    ingest_markdown_file_with_profile, ingest_markdown_str_with_profile,
};
use duanwen_core::ingest::{
    default_session_dir, ingest_plain_text_with_profile, ingest_txt_file_with_profile,
    PlainTextIngestOptions, DEFAULT_PROFILE_ID,
};
use duanwen_core::integrity::IntegrityReport;
use duanwen_core::ir::{BodyBlock, OfficialDocumentIR, SourceType};
use duanwen_core::ooxml::{
    export_docx_guarded_with_attachments, export_docx_guarded_with_profile, ExportError,
};
use export_attachments::{finalize_package_artifacts, prepare_attachments_for_merged_export};
use duanwen_core::platform::{PdfExportMeta, PlatformWorker};
use duanwen_core::profile::{
    get_builtin_profile, is_builtin_profile_id, load_builtin_profiles, load_custom_profile_file,
    parse_custom_profile_str, RegulationProfile,
};
use duanwen_core::review::{apply_review_fix, apply_review_fixes_batch};
use duanwen_core::storage::{open_gdoc_snapshot, save_gdoc_snapshot};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EnvInspectParams {
    profile_id: Option<String>,
    com_engine_priority: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FontInstallParams {
    source_dir: String,
    profile_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocIngestParams {
    source_type: String,
    file_path: Option<String>,
    text: Option<String>,
    original_file_name: Option<String>,
    profile_id: Option<String>,
    session_dir: Option<String>,
    com_engine_priority: Option<String>,
    #[serde(default = "default_true")]
    allow_strip_leading_layout_indent: bool,
    #[serde(default)]
    incognito: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveSnapshotParams {
    ir: OfficialDocumentIR,
    output_path: String,
    session_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenSnapshotParams {
    file_path: String,
    session_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DocExportParams {
    ir: OfficialDocumentIR,
    output_path: String,
    session_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplyReviewFixParams {
    ir: OfficialDocumentIR,
    fix_id: String,
    action: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviewPagesParams {
    ir: OfficialDocumentIR,
    session_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentAddParams {
    ir: OfficialDocumentIR,
    file_path: String,
    session_dir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttachmentSyncParams {
    ir: OfficialDocumentIR,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DocExportResult {
    output_path: String,
    integrity_report: IntegrityReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pdf: Option<PdfExportMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pdf_degraded_warning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    package_artifact_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    attachment_warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileImportParams {
    file_path: Option<String>,
    content: Option<String>,
    format: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProfileDeleteParams {
    profile_id: String,
}

fn serialize_profile_entry(profile: &RegulationProfile, is_builtin: bool) -> Value {
    let mut val = serde_json::to_value(profile).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        obj.insert("isBuiltin".to_string(), json!(is_builtin));
        obj.insert(
            "structureMode".to_string(),
            json!(profile.effective_structure_mode()),
        );
    }
    val
}

fn load_persisted_profiles(dir: &PathBuf) -> HashMap<String, RegulationProfile> {
    let mut loaded = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return loaded;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        if !matches!(ext.to_ascii_lowercase().as_str(), "json" | "toml") {
            continue;
        }
        if let Ok(profile) = load_custom_profile_file(&path) {
            if !is_builtin_profile_id(&profile.profile_id) {
                loaded.insert(profile.profile_id.clone(), profile);
            }
        }
    }
    loaded
}

pub struct DaemonServer<W: PlatformWorker> {
    worker: W,
    custom_profiles: Mutex<HashMap<String, RegulationProfile>>,
    custom_profiles_dir: Option<PathBuf>,
}

impl<W: PlatformWorker> DaemonServer<W> {
    pub fn new(worker: W) -> Self {
        let env_dir = std::env::var("DUANWEN_PROFILES_DIR")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        Self::with_profiles_dir(worker, env_dir)
    }

    pub fn with_profiles_dir(worker: W, custom_profiles_dir: Option<PathBuf>) -> Self {
        let loaded = custom_profiles_dir
            .as_ref()
            .map(load_persisted_profiles)
            .unwrap_or_default();
        Self {
            worker,
            custom_profiles: Mutex::new(loaded),
            custom_profiles_dir,
        }
    }

    fn persist_custom_profile(&self, profile: &RegulationProfile) -> Result<(), String> {
        let Some(ref dir) = self.custom_profiles_dir else {
            return Ok(());
        };
        std::fs::create_dir_all(dir).map_err(|e| format!("创建规范目录失败：{e}"))?;
        let dest = dir.join(format!("{}.json", profile.profile_id));
        let payload = serde_json::to_string_pretty(profile)
            .map_err(|e| format!("序列化规范失败：{e}"))?;
        std::fs::write(&dest, payload).map_err(|e| format!("写入规范文件失败：{e}"))?;
        Ok(())
    }

    fn remove_persisted_profile(&self, profile_id: &str) {
        let Some(ref dir) = self.custom_profiles_dir else {
            return;
        };
        let _ = std::fs::remove_file(dir.join(format!("{profile_id}.json")));
        let _ = std::fs::remove_file(dir.join(format!("{profile_id}.toml")));
    }

    fn resolve_profile(&self, profile_id: &str) -> Result<RegulationProfile, String> {
        if let Ok(guard) = self.custom_profiles.lock() {
            if let Some(p) = guard.get(profile_id) {
                return Ok(p.clone());
            }
        }
        get_builtin_profile(profile_id).map_err(|e| e.to_string())
    }

    pub fn serve_ndjson<R: BufRead, O: Write>(&self, reader: R, mut writer: O) -> std::io::Result<()> {
        for line_res in reader.lines() {
            let line = line_res?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let response = self.handle_line(trimmed);
            let encoded = serde_json::to_string(&response).unwrap_or_else(|e| {
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{{\"code\":-32603,\"message\":\"{}\"}}}}",
                    e
                )
            });
            writeln!(writer, "{encoded}")?;
            writer.flush()?;
        }
        Ok(())
    }

    pub fn handle_line(&self, raw_line: &str) -> JsonRpcResponse {
        let req: JsonRpcRequest = match serde_json::from_str(raw_line) {
            Ok(r) => r,
            Err(err) => {
                return JsonRpcResponse::err(
                    Value::Null,
                    -32700,
                    format!("JSON-RPC 请求解析失败：{err}"),
                    None,
                );
            }
        };

        if req.jsonrpc != "2.0" {
            return JsonRpcResponse::err(
                req.id,
                -32600,
                "仅支持 JSON-RPC 2.0 协议".to_string(),
                None,
            );
        }

        match req.method.as_str() {
            "env.inspect" => self.handle_env_inspect(req.id, req.params),
            "font.install_user" => self.handle_font_install_user(req.id, req.params),
            "profile.list" => self.handle_profile_list(req.id),
            "profile.import" => self.handle_profile_import(req.id, req.params),
            "profile.delete" => self.handle_profile_delete(req.id, req.params),
            "doc.ingest" => self.handle_doc_ingest(req.id, req.params),
            "doc.reclassify" => self.handle_doc_reclassify(req.id, req.params),
            "doc.save_snapshot" => self.handle_save_snapshot(req.id, req.params),
            "doc.open_snapshot" => self.handle_open_snapshot(req.id, req.params),
            "doc.apply_review_fix" => self.handle_apply_review_fix(req.id, req.params),
            "doc.apply_review_fixes_batch" => {
                self.handle_apply_review_fixes_batch(req.id, req.params)
            }
            "attachment.add" => self.handle_attachment_add(req.id, req.params),
            "attachment.sync" => self.handle_attachment_sync(req.id, req.params),
            "doc.preview_pages" => self.handle_preview_pages(req.id, req.params),
            "doc.export" => self.handle_doc_export(req.id, req.params),
            other => JsonRpcResponse::err(req.id, -32601, format!("不支持的方法：{other}"), None),
        }
    }

    fn handle_env_inspect(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: EnvInspectParams = if params.is_null() {
            EnvInspectParams {
                profile_id: None,
                com_engine_priority: None,
            }
        } else {
            match serde_json::from_value(params) {
                Ok(p) => p,
                Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
            }
        };

        let profile_id = parsed.profile_id.as_deref().unwrap_or(DEFAULT_PROFILE_ID);
        let profile = match self.resolve_profile(profile_id) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32001, e, None),
        };
        let preferred = parsed
            .com_engine_priority
            .as_deref()
            .unwrap_or("wps_first");

        match self.worker.inspect_env(&profile.required_fonts, preferred) {
            Ok(result) => JsonRpcResponse::ok(id, serde_json::to_value(result).unwrap()),
            Err(err) => JsonRpcResponse::err(id, -32002, err, None),
        }
    }

    fn handle_font_install_user(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: FontInstallParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let profile_id = parsed.profile_id.as_deref().unwrap_or(DEFAULT_PROFILE_ID);
        let profile = match self.resolve_profile(profile_id) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32001, e, None),
        };

        match self
            .worker
            .install_user_fonts(&PathBuf::from(&parsed.source_dir), &profile.required_fonts)
        {
            Ok(res) => JsonRpcResponse::ok(id, serde_json::to_value(res).unwrap()),
            Err(err) => JsonRpcResponse::err(id, -32004, err, None),
        }
    }

    fn handle_profile_list(&self, id: Value) -> JsonRpcResponse {
        let builtins = match load_builtin_profiles() {
            Ok(b) => b.presets,
            Err(e) => return JsonRpcResponse::err(id, -32001, e.to_string(), None),
        };
        let mut presets: Vec<Value> = builtins
            .iter()
            .map(|p| serialize_profile_entry(p, true))
            .collect();
        if let Ok(guard) = self.custom_profiles.lock() {
            let mut custom_list: Vec<&RegulationProfile> = guard.values().collect();
            custom_list.sort_by(|a, b| a.profile_id.cmp(&b.profile_id));
            for p in custom_list {
                presets.push(serialize_profile_entry(p, false));
            }
        }
        JsonRpcResponse::ok(id, json!({ "presets": presets }))
    }

    fn handle_profile_import(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: ProfileImportParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let profile = if let Some(ref fp) = parsed.file_path {
            load_custom_profile_file(&PathBuf::from(fp))
        } else if let Some(ref content) = parsed.content {
            parse_custom_profile_str(content, parsed.format.as_deref())
        } else {
            return JsonRpcResponse::err(
                id,
                -32602,
                "必须提供 filePath 或 content".to_string(),
                None,
            );
        };

        match profile {
            Ok(p) => {
                if is_builtin_profile_id(&p.profile_id) {
                    return JsonRpcResponse::err(
                        id,
                        -32003,
                        format!(
                            "不能覆盖内置规范 ID「{}」，请为自定义规范修改 profileId",
                            p.profile_id
                        ),
                        None,
                    );
                }
                if let Err(err) = self.persist_custom_profile(&p) {
                    return JsonRpcResponse::err(id, -32003, err, None);
                }
                if let Ok(mut guard) = self.custom_profiles.lock() {
                    guard.insert(p.profile_id.clone(), p.clone());
                }
                JsonRpcResponse::ok(id, json!({ "profile": serialize_profile_entry(&p, false) }))
            }
            Err(e) => JsonRpcResponse::err(id, -32003, e.to_string(), None),
        }
    }

    fn handle_profile_delete(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: ProfileDeleteParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        if is_builtin_profile_id(&parsed.profile_id) {
            return JsonRpcResponse::err(
                id,
                -32003,
                "内置规范不可删除".to_string(),
                None,
            );
        }
        let removed = if let Ok(mut guard) = self.custom_profiles.lock() {
            guard.remove(&parsed.profile_id).is_some()
        } else {
            false
        };
        self.remove_persisted_profile(&parsed.profile_id);
        JsonRpcResponse::ok(
            id,
            json!({ "deleted": removed, "profileId": parsed.profile_id }),
        )
    }

    fn handle_doc_ingest(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: DocIngestParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };

        let session_override = parsed.session_dir.map(PathBuf::from);
        let profile_id = parsed.profile_id.as_deref().unwrap_or(DEFAULT_PROFILE_ID);
        let profile = match self.resolve_profile(profile_id) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32010, format!("规范预设无效：{e}"), None),
        };
        match parsed.source_type.as_str() {
            "doc" => {
                let Some(ref fp) = parsed.file_path else {
                    return JsonRpcResponse::err(
                        id,
                        -32602,
                        "doc 模式必须提供 filePath".to_string(),
                        None,
                    );
                };
                let src_path = PathBuf::from(fp);
                if src_path.is_file() {
                    if let Ok(meta) = std::fs::metadata(&src_path) {
                        if meta.len() == 0 {
                            return JsonRpcResponse::err(
                                id,
                                -32010,
                                "该 .doc 文件为空（0 字节），无法导入".to_string(),
                                None,
                            );
                        }
                    }
                    if is_zip_docx(&src_path) {
                        return match ingest_docx_file_with_profile(
                            &src_path,
                            session_override,
                            &profile,
                            parsed.allow_strip_leading_layout_indent,
                            parsed.incognito,
                        ) {
                            Ok(mut res) => {
                                res.ir.metadata.original_file_name = src_path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned());
                                JsonRpcResponse::ok(
                                    id,
                                    json!({
                                        "ir": res.ir,
                                        "sessionDir": res.session_dir.to_string_lossy(),
                                    }),
                                )
                            }
                            Err(e) => JsonRpcResponse::err(id, -32010, e.to_string(), None),
                        };
                    }
                }
                let preferred = parsed
                    .com_engine_priority
                    .as_deref()
                    .unwrap_or("wps_first");
                let temp_docx = std::env::temp_dir()
                    .join(format!("duanwen_doc_conv_{}.docx", uuid::Uuid::new_v4()));
                if let Err(err) = self.worker.convert_doc_to_docx(
                    &src_path,
                    &temp_docx,
                    preferred,
                ) {
                    let _ = std::fs::remove_file(&temp_docx);
                    return JsonRpcResponse::err(
                        id,
                        -32012,
                        err,
                        Some(json!({ "kind": "DOC_CONVERSION_UNAVAILABLE" })),
                    );
                }
                let ingest_res = ingest_docx_file_with_profile(
                    &temp_docx,
                    session_override,
                    &profile,
                    parsed.allow_strip_leading_layout_indent,
                    parsed.incognito,
                );
                let _ = std::fs::remove_file(&temp_docx);
                match ingest_res {
                    Ok(mut res) => {
                        res.ir.metadata.source_type = SourceType::DocConverted;
                        res.ir.metadata.original_file_name = src_path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned());
                        JsonRpcResponse::ok(
                            id,
                            json!({
                                "ir": res.ir,
                                "sessionDir": res.session_dir.to_string_lossy(),
                            }),
                        )
                    }
                    Err(e) => JsonRpcResponse::err(id, -32010, e.to_string(), None),
                }
            }
            "docx" => {
                let Some(ref fp) = parsed.file_path else {
                    return JsonRpcResponse::err(
                        id,
                        -32602,
                        "docx 模式必须提供 filePath".to_string(),
                        None,
                    );
                };
                match ingest_docx_file_with_profile(
                    &PathBuf::from(fp),
                    session_override,
                    &profile,
                    parsed.allow_strip_leading_layout_indent,
                    parsed.incognito,
                ) {
                    Ok(res) => JsonRpcResponse::ok(
                        id,
                        json!({
                            "ir": res.ir,
                            "sessionDir": res.session_dir.to_string_lossy(),
                        }),
                    ),
                    Err(e) => JsonRpcResponse::err(id, -32010, e.to_string(), None),
                }
            }
            "md" => {
                let res = if let Some(ref fp) = parsed.file_path {
                    ingest_markdown_file_with_profile(
                        &PathBuf::from(fp),
                        &profile,
                        parsed.allow_strip_leading_layout_indent,
                        parsed.incognito,
                    )
                } else if let Some(ref text) = parsed.text {
                    ingest_markdown_str_with_profile(
                        text,
                        parsed.original_file_name,
                        &profile,
                        parsed.allow_strip_leading_layout_indent,
                        parsed.incognito,
                    )
                } else {
                    return JsonRpcResponse::err(
                        id,
                        -32602,
                        "md 模式必须提供 filePath 或 text".to_string(),
                        None,
                    );
                };
                match res {
                    Ok(ir) => {
                        let sdir = session_override.unwrap_or_else(|| default_session_dir(&ir.doc_id));
                        JsonRpcResponse::ok(
                            id,
                            json!({ "ir": ir, "sessionDir": sdir.to_string_lossy() }),
                        )
                    }
                    Err(e) => JsonRpcResponse::err(id, -32010, e.to_string(), None),
                }
            }
            "txt" => {
                let Some(ref fp) = parsed.file_path else {
                    return JsonRpcResponse::err(
                        id,
                        -32602,
                        "txt 模式必须提供 filePath".to_string(),
                        None,
                    );
                };
                match ingest_txt_file_with_profile(
                    &PathBuf::from(fp),
                    &profile,
                    parsed.allow_strip_leading_layout_indent,
                    parsed.incognito,
                ) {
                    Ok(ir) => {
                        let sdir = session_override.unwrap_or_else(|| default_session_dir(&ir.doc_id));
                        JsonRpcResponse::ok(
                            id,
                            json!({ "ir": ir, "sessionDir": sdir.to_string_lossy() }),
                        )
                    }
                    Err(e) => JsonRpcResponse::err(id, -32010, e.to_string(), None),
                }
            }
            "clipboard" => {
                let Some(ref text) = parsed.text else {
                    return JsonRpcResponse::err(
                        id,
                        -32602,
                        "clipboard 模式必须提供 text".to_string(),
                        None,
                    );
                };
                match ingest_plain_text_with_profile(
                    text,
                    &profile,
                    PlainTextIngestOptions {
                        source_type: SourceType::Clipboard,
                        original_file_name: parsed.original_file_name,
                        profile_id: profile.profile_id.clone(),
                        allow_strip_leading_layout_indent: parsed.allow_strip_leading_layout_indent,
                        incognito: parsed.incognito,
                    },
                ) {
                    Ok(ir) => {
                        let sdir = session_override.unwrap_or_else(|| default_session_dir(&ir.doc_id));
                        JsonRpcResponse::ok(
                            id,
                            json!({ "ir": ir, "sessionDir": sdir.to_string_lossy() }),
                        )
                    }
                    Err(e) => JsonRpcResponse::err(id, -32010, e.to_string(), None),
                }
            }
            other => JsonRpcResponse::err(
                id,
                -32602,
                format!("当前版本暂不支持该导入类型：{other}"),
                None,
            ),
        }
    }

    fn handle_save_snapshot(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: SaveSnapshotParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let sdir = parsed.session_dir.map(PathBuf::from);
        let out = PathBuf::from(&parsed.output_path);
        match save_gdoc_snapshot(&parsed.ir, sdir.as_deref(), &out) {
            Ok(()) => JsonRpcResponse::ok(id, json!({ "outputPath": parsed.output_path })),
            Err(e) => JsonRpcResponse::err(id, -32030, e.to_string(), None),
        }
    }

    fn handle_open_snapshot(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: OpenSnapshotParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let sdir = parsed.session_dir.map(PathBuf::from);
        match open_gdoc_snapshot(&PathBuf::from(&parsed.file_path), sdir) {
            Ok(res) => JsonRpcResponse::ok(
                id,
                json!({
                    "ir": res.ir,
                    "sessionDir": res.session_dir.to_string_lossy(),
                }),
            ),
            Err(e) => JsonRpcResponse::err(id, -32031, e.to_string(), None),
        }
    }

    fn handle_doc_reclassify(&self, id: Value, params: Value) -> JsonRpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ReclassifyParams {
            ir: OfficialDocumentIR,
            profile_id: String,
        }
        let parsed: ReclassifyParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let profile = match self.resolve_profile(&parsed.profile_id) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32001, e, None),
        };
        let mut ir = parsed.ir;
        let text_indices: Vec<usize> = ir
            .body_blocks
            .iter()
            .enumerate()
            .filter_map(|(idx, b)| matches!(b, BodyBlock::Text(_)).then_some(idx))
            .collect();
        let total = text_indices.len();
        let hints: Vec<RawParagraphHint> = text_indices
            .iter()
            .enumerate()
            .filter_map(|(pos, &blk_idx)| match &ir.body_blocks[blk_idx] {
                BodyBlock::Text(tb) => Some(RawParagraphHint {
                    raw_text: tb.content.clone(),
                    is_bold: false,
                    is_centered: false,
                    font_size_half_pt: None,
                    outline_lvl: None,
                    has_word_num_pr: false,
                    index_in_doc: pos,
                    total_paragraphs: total,
                }),
                _ => None,
            })
            .collect();

        let classifier = DeterministicClassifier::for_profile_spec(&profile, false);
        let mut classified = classifier.classify(&hints);
        let mut id_remap: HashMap<String, String> = HashMap::new();
        for (&blk_idx, next_blk) in text_indices.iter().zip(classified.blocks.into_iter()) {
            if let (BodyBlock::Text(existing), BodyBlock::Text(reclassified)) =
                (&mut ir.body_blocks[blk_idx], next_blk)
            {
                id_remap.insert(reclassified.id.clone(), existing.id.clone());
                if !existing.user_confirmed {
                    existing.role = reclassified.role;
                    existing.numbering = reclassified.numbering;
                    existing.confidence = reclassified.confidence;
                }
                existing.diagnostics = reclassified.diagnostics;
            }
        }
        for fix in &mut classified.review_fixes {
            if let Some(real_id) = id_remap.get(&fix.block_id) {
                fix.block_id = real_id.clone();
            }
        }
        ir.profile_id = profile.profile_id;
        ir.review_fixes = classified.review_fixes;
        JsonRpcResponse::ok(id, json!({ "ir": ir }))
    }

    fn handle_apply_review_fix(&self, id: Value, params: Value) -> JsonRpcResponse {
        let mut parsed: ApplyReviewFixParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };

        let accept = match parsed.action.as_str() {
            "accept" => true,
            "ignore" => false,
            other => {
                return JsonRpcResponse::err(
                    id,
                    -32602,
                    format!("无效操作类型：{other}，仅支持 accept 或 ignore"),
                    None,
                );
            }
        };

        match apply_review_fix(&mut parsed.ir, &parsed.fix_id, accept) {
            Ok(()) => JsonRpcResponse::ok(id, json!({ "ir": parsed.ir })),
            Err(e) => JsonRpcResponse::err(id, -32015, e.to_string(), None),
        }
    }

    fn handle_apply_review_fixes_batch(&self, id: Value, params: Value) -> JsonRpcResponse {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ApplyReviewFixesBatchParams {
            ir: OfficialDocumentIR,
            fix_ids: Vec<String>,
            action: String,
        }
        let mut parsed: ApplyReviewFixesBatchParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let accept = match parsed.action.as_str() {
            "accept" => true,
            "ignore" => false,
            other => {
                return JsonRpcResponse::err(
                    id,
                    -32602,
                    format!("无效操作类型：{other}，仅支持 accept 或 ignore"),
                    None,
                );
            }
        };
        let applied_count = apply_review_fixes_batch(&mut parsed.ir, &parsed.fix_ids, accept);
        JsonRpcResponse::ok(
            id,
            json!({ "ir": parsed.ir, "appliedCount": applied_count }),
        )
    }

    fn handle_attachment_add(&self, id: Value, params: Value) -> JsonRpcResponse {
        let mut parsed: AttachmentAddParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let sdir = parsed
            .session_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| default_session_dir(&parsed.ir.doc_id));
        let next_order = (parsed.ir.attachments.len() as u32) + 1;
        match inspect_and_stage_attachment(&PathBuf::from(&parsed.file_path), &sdir, next_order) {
            Ok(added) => {
                let item = added.item.clone();
                parsed.ir.attachments.push(added.item);
                sync_attachment_list_block(&mut parsed.ir);
                JsonRpcResponse::ok(
                    id,
                    json!({
                        "ir": parsed.ir,
                        "sessionDir": sdir.to_string_lossy(),
                        "item": item,
                        "diagnostics": added.diagnostics,
                    }),
                )
            }
            Err(err) => JsonRpcResponse::err(id, -32040, err.to_string(), None),
        }
    }

    fn handle_attachment_sync(&self, id: Value, params: Value) -> JsonRpcResponse {
        let mut parsed: AttachmentSyncParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        for (i, att) in parsed.ir.attachments.iter_mut().enumerate() {
            att.order_index = (i as u32) + 1;
        }
        sync_attachment_list_block(&mut parsed.ir);
        JsonRpcResponse::ok(id, json!({ "ir": parsed.ir }))
    }

    fn handle_preview_pages(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: PreviewPagesParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };
        let profile = match self.resolve_profile(&parsed.ir.profile_id) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32001, e, None),
        };
        let preferred = parsed.ir.export_options.com_engine_priority.as_str();

        if let Ok(env) = self.worker.inspect_env(&profile.required_fonts, preferred) {
            if !env.all_required_fonts_installed {
                let missing: Vec<String> = env
                    .fonts
                    .into_iter()
                    .filter(|f| !f.installed)
                    .map(|f| f.family_name)
                    .collect();
                return JsonRpcResponse::err(
                    id,
                    -32050,
                    format!(
                        "本机缺少必需国标字体（{}），已阻断真实分页预览以防版式错位，请先在「版式」栏安装企业字库",
                        missing.join("、")
                    ),
                    Some(json!({ "kind": "MISSING_REQUIRED_FONTS", "missingFonts": missing })),
                );
            }
        }

        let preview_dir = std::env::temp_dir().join("duanwen-previews");
        let _ = std::fs::create_dir_all(&preview_dir);
        let token = uuid::Uuid::new_v4();
        let temp_docx = preview_dir.join(format!("preview_{token}.docx"));
        let temp_pdf = preview_dir.join(format!("preview_{token}.pdf"));
        let sdir = parsed.session_dir.map(PathBuf::from);

        if let Err(err) =
            export_docx_guarded_with_profile(&parsed.ir, &profile, sdir.as_deref(), &temp_docx)
        {
            let _ = std::fs::remove_file(&temp_docx);
            return JsonRpcResponse::err(id, -32020, err.to_string(), None);
        }

        let pdf_res = self
            .worker
            .export_docx_to_pdf(&temp_docx, &temp_pdf, preferred);
        let _ = std::fs::remove_file(&temp_docx);

        match pdf_res {
            Ok(meta) => {
                let odd_warning = if meta.is_odd_pages {
                    Some(format!(
                        "当前共 {} 页（奇数页），双面打印装订时建议核对末页留白",
                        meta.page_count
                    ))
                } else {
                    None
                };
                JsonRpcResponse::ok(
                    id,
                    json!({
                        "pdfPath": meta.pdf_path,
                        "pageCount": meta.page_count,
                        "isOddPages": meta.is_odd_pages,
                        "engineUsed": meta.engine_used,
                        "oddPageWarning": odd_warning
                    }),
                )
            }
            Err(err) => JsonRpcResponse::err(
                id,
                -32051,
                format!("真实分页预览不可用：{err}"),
                Some(json!({ "kind": "PREVIEW_UNAVAILABLE" })),
            ),
        }
    }

    fn handle_doc_export(&self, id: Value, params: Value) -> JsonRpcResponse {
        let parsed: DocExportParams = match serde_json::from_value(params) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32602, format!("参数无效：{e}"), None),
        };

        let out_path = PathBuf::from(&parsed.output_path);
        let sdir = parsed.session_dir.map(PathBuf::from);
        let profile = match self.resolve_profile(&parsed.ir.profile_id) {
            Ok(p) => p,
            Err(e) => return JsonRpcResponse::err(id, -32001, e, None),
        };
        let preferred = parsed.ir.export_options.com_engine_priority.as_str();

        // 缺字环境拦截 PDF 固化，防字体替换导致版式报废（纯 .docx 导出不受阻断）
        if parsed.ir.export_options.generate_pdf {
            if let Ok(env) = self.worker.inspect_env(&profile.required_fonts, preferred) {
                if !env.all_required_fonts_installed {
                    let missing: Vec<String> = env
                        .fonts
                        .into_iter()
                        .filter(|f| !f.installed)
                        .map(|f| f.family_name)
                        .collect();
                    return JsonRpcResponse::err(
                        id,
                        -32050,
                        format!(
                            "本机缺少必需国标字体（{}），已阻断转 PDF；可先安装企业字库或关闭「同时导出 PDF」仅导出 Word 文档",
                            missing.join("、")
                        ),
                        Some(json!({ "kind": "MISSING_REQUIRED_FONTS", "missingFonts": missing })),
                    );
                }
            }
        }

        let prepared = prepare_attachments_for_merged_export(
            &self.worker,
            &parsed.ir,
            &profile,
            sdir.as_deref(),
        );

        match export_docx_guarded_with_attachments(
            &parsed.ir,
            &profile,
            sdir.as_deref(),
            &prepared.embedded,
            &out_path,
        ) {
            Ok(report) => {
                let mut pdf_meta = None;
                let mut degraded_warning = None;

                if parsed.ir.export_options.generate_pdf {
                    let pdf_path = out_path.with_extension("pdf");
                    match self
                        .worker
                        .export_docx_to_pdf(&out_path, &pdf_path, preferred)
                    {
                        Ok(meta) => pdf_meta = Some(meta),
                        Err(err) => {
                            degraded_warning = Some(format!(
                                "已成功导出 Word 文档，但 PDF 固化失败并自动降级：{err}"
                            ));
                        }
                    }
                }

                let mut attachment_warnings = prepared.warnings;
                let package_artifact_path = match finalize_package_artifacts(
                    &parsed.ir,
                    &out_path,
                    sdir.as_deref(),
                    &prepared.standalone_items,
                ) {
                    Ok(opt) => opt.map(|p| p.to_string_lossy().into_owned()),
                    Err(err) => {
                        attachment_warnings.push(format!("交付包打包失败：{err}"));
                        None
                    }
                };

                JsonRpcResponse::ok(
                    id,
                    serde_json::to_value(DocExportResult {
                        output_path: parsed.output_path,
                        integrity_report: report,
                        pdf: pdf_meta,
                        pdf_degraded_warning: degraded_warning,
                        package_artifact_path,
                        attachment_warnings,
                    })
                    .unwrap(),
                )
            }
            Err(ExportError::Integrity(violation)) => JsonRpcResponse::err(
                id,
                -32065,
                violation.to_string(),
                Some(json!({ "kind": "INTEGRITY_VIOLATION" })),
            ),
            Err(ExportError::PassthroughFailure { block_id, reason }) => JsonRpcResponse::err(
                id,
                -32066,
                format!("非文本或透传元素落盘受阻（{block_id}）：{reason}"),
                Some(json!({ "kind": "PASSTHROUGH_BLOCKED", "blockId": block_id })),
            ),
            Err(err) => JsonRpcResponse::err(id, -32020, err.to_string(), None),
        }
    }
}

impl JsonRpcResponse {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    fn err(id: Value, code: i32, message: String, data: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            result: None,
            error: Some(JsonRpcError { code, message, data }),
        }
    }
}

/// 识别伪装为 `.doc` 后缀的真实 OOXML `.docx`（ZIP 且包含 `word/document.xml`）
fn is_zip_docx(path: &std::path::Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    if std::io::Read::read_exact(&mut file, &mut magic).is_err() || &magic != b"PK\x03\x04" {
        return false;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    let has_document_xml = archive.by_name("word/document.xml").is_ok();
    has_document_xml
}
