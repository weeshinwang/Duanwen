use duanwen_core::platform::{
    evaluate_required_fonts, ComEngineStatus, EnvInspectResult, PdfExportMeta, PlatformWorker,
};
use duanwen_daemon::{DaemonServer, JsonRpcResponse};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use uuid::Uuid;

struct MockPdfWorker {
    all_fonts_present: bool,
    pdf_fails_with: Option<String>,
    page_count: usize,
}

impl PlatformWorker for MockPdfWorker {
    fn inspect_env(
        &self,
        required_fonts: &[String],
        preferred_engine: &str,
    ) -> Result<EnvInspectResult, String> {
        let mut set = HashSet::new();
        if self.all_fonts_present {
            for f in required_fonts {
                set.insert(f.clone());
            }
        }
        let fonts = evaluate_required_fonts(&set, required_fonts);
        Ok(EnvInspectResult {
            all_required_fonts_installed: self.all_fonts_present,
            fonts,
            com: ComEngineStatus {
                wps_available: self.pdf_fails_with.is_none(),
                office_available: false,
                preferred_engine: preferred_engine.into(),
            },
        })
    }

    fn export_docx_to_pdf(
        &self,
        _docx_path: &Path,
        dest_pdf_path: &Path,
        preferred_engine: &str,
    ) -> Result<PdfExportMeta, String> {
        if let Some(ref err) = self.pdf_fails_with {
            return Err(err.clone());
        }
        std::fs::write(dest_pdf_path, b"%PDF-1.4\n/Type /Page\n").unwrap();
        Ok(PdfExportMeta {
            pdf_path: dest_pdf_path.to_string_lossy().into_owned(),
            page_count: self.page_count,
            is_odd_pages: self.page_count % 2 == 1,
            engine_used: if preferred_engine == "office_first" {
                "Word.Application".into()
            } else {
                "KWPS.Application".into()
            },
        })
    }
}

fn send_ndjson<W: PlatformWorker>(server: &DaemonServer<W>, requests: &[Value]) -> Vec<JsonRpcResponse> {
    let mut input = String::new();
    for req in requests {
        input.push_str(&serde_json::to_string(req).unwrap());
        input.push('\n');
    }
    let mut output = Vec::new();
    server
        .serve_ndjson(Cursor::new(input.as_bytes()), &mut output)
        .unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<JsonRpcResponse>(l).unwrap())
        .collect()
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("duanwen_t8_{tag}_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn missing_fonts_blocks_pdf_and_preview_but_allows_pure_docx_export() {
    let dir = temp_dir("missing_fonts");
    let out_docx = dir.join("pure.docx");
    let server = DaemonServer::new(MockPdfWorker {
        all_fonts_present: false,
        pdf_fails_with: None,
        page_count: 3,
    });

    let ingest = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "doc.ingest",
            "params": { "sourceType": "clipboard", "text": "缺字环境测试\n正文内容。" }
        })],
    );
    let mut ir = ingest[0].result.as_ref().unwrap()["ir"].clone();

    // 1. Preview pages blocked when missing GB fonts
    let prev = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "doc.preview_pages",
            "params": { "ir": ir }
        })],
    );
    assert_eq!(prev[0].error.as_ref().unwrap().code, -32050);

    // 2. Export with generatePdf=true blocked when missing GB fonts
    ir["exportOptions"]["generatePdf"] = json!(true);
    let exp_pdf = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_docx.to_string_lossy() }
        })],
    );
    assert_eq!(exp_pdf[0].error.as_ref().unwrap().code, -32050);

    // 3. Pure .docx export (generatePdf=false) STILL SUCCEEDS!
    ir["exportOptions"]["generatePdf"] = json!(false);
    let exp_docx = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_docx.to_string_lossy() }
        })],
    );
    assert!(exp_docx[0].error.is_none());
    assert!(out_docx.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn preview_reports_odd_page_warning_and_com_timeout_degrades_export_gracefully_to_docx() {
    let dir = temp_dir("odd_and_degrade");
    let out_docx = dir.join("degraded.docx");

    // Case A: odd-page true pagination preview
    let ok_server = DaemonServer::new(MockPdfWorker {
        all_fonts_present: true,
        pdf_fails_with: None,
        page_count: 3,
    });
    let ingest = send_ndjson(
        &ok_server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "doc.ingest",
            "params": { "sourceType": "clipboard", "text": "奇数页公文\n正文段落。" }
        })],
    );
    let mut ir = ingest[0].result.as_ref().unwrap()["ir"].clone();

    let prev = send_ndjson(
        &ok_server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "doc.preview_pages",
            "params": { "ir": ir }
        })],
    );
    assert!(prev[0].error.is_none(), "{:?}", prev[0].error);
    let res = prev[0].result.as_ref().unwrap();
    assert_eq!(res["pageCount"], 3);
    assert_eq!(res["isOddPages"], true);
    assert!(res["oddPageWarning"].as_str().unwrap().contains("奇数页"));

    // Case B: COM timeout during PDF export gracefully degrades to verified pure .docx!
    let timeout_server = DaemonServer::new(MockPdfWorker {
        all_fonts_present: true,
        pdf_fails_with: Some("平台 Worker 执行超过 30 秒已强杀进程树".into()),
        page_count: 3,
    });
    ir["exportOptions"]["generatePdf"] = json!(true);
    let exp = send_ndjson(
        &timeout_server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_docx.to_string_lossy() }
        })],
    );
    assert!(exp[0].error.is_none(), "{:?}", exp[0].error);
    assert!(out_docx.exists());
    let exp_res = exp[0].result.as_ref().unwrap();
    assert!(exp_res["pdf"].is_null());
    assert!(exp_res["pdfDegradedWarning"]
        .as_str()
        .unwrap()
        .contains("自动降级"));

    let _ = std::fs::remove_dir_all(&dir);
}
