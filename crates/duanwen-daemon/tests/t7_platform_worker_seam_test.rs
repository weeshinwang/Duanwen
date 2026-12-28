use duanwen_core::platform::{
    evaluate_required_fonts, ComEngineStatus, EnvInspectResult, FontInstallResult, PlatformWorker,
};
use duanwen_daemon::worker::SubprocessPlatformWorker;
use duanwen_daemon::{DaemonServer, JsonRpcResponse};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

struct MockWinWorker {
    installed_families: HashSet<String>,
    com_timeout: bool,
    wps_available: bool,
}

impl PlatformWorker for MockWinWorker {
    fn inspect_env(
        &self,
        required_fonts: &[String],
        preferred_engine: &str,
    ) -> Result<EnvInspectResult, String> {
        let fonts = evaluate_required_fonts(&self.installed_families, required_fonts);
        let all = fonts.iter().all(|f| f.installed);
        Ok(EnvInspectResult {
            fonts,
            all_required_fonts_installed: all,
            com: ComEngineStatus {
                wps_available: self.wps_available,
                office_available: false,
                preferred_engine: preferred_engine.to_string(),
            },
        })
    }

    fn install_user_fonts(
        &self,
        _source_dir: &Path,
        required_fonts: &[String],
    ) -> Result<FontInstallResult, String> {
        let mut after = self.installed_families.clone();
        for f in required_fonts {
            after.insert(f.clone());
        }
        let fonts = evaluate_required_fonts(&after, required_fonts);
        Ok(FontInstallResult {
            installed_files: vec!["FangSong_GB2312.ttf".into(), "KaiTi_GB2312.ttf".into()],
            inspect_after: EnvInspectResult {
                fonts,
                all_required_fonts_installed: true,
                com: ComEngineStatus {
                    wps_available: self.wps_available,
                    office_available: false,
                    preferred_engine: "wps_first".into(),
                },
            },
        })
    }

    fn convert_doc_to_docx(
        &self,
        _doc_path: &Path,
        _dest_docx_path: &Path,
        _preferred_engine: &str,
    ) -> Result<(), String> {
        if self.com_timeout {
            return Err("平台 Worker 执行超过 30 秒已强杀进程树".to_string());
        }
        Err("未检测到可用的本机 WPS 或 Microsoft Office".to_string())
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

#[test]
fn rejects_system_fangsong_and_kaiti_substitutes_and_supports_user_font_install_recheck() {
    let mut families = HashSet::new();
    families.insert("FangSong".to_string());
    families.insert("KaiTi".to_string());
    families.insert("黑体".to_string());
    families.insert("宋体".to_string());

    let server = DaemonServer::new(MockWinWorker {
        installed_families: families,
        com_timeout: false,
        wps_available: true,
    });

    let res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "env.inspect",
            "params": { "profileId": "by-xz-41-a-2020", "comEnginePriority": "office_first" }
        })],
    );
    let body = res[0].result.as_ref().unwrap();
    assert_eq!(body["allRequiredFontsInstalled"], false);
    assert_eq!(body["com"]["preferredEngine"], "office_first");

    let fonts = body["fonts"].as_array().unwrap();
    let fangsong = fonts.iter().find(|f| f["familyName"] == "仿宋_GB2312").unwrap();
    assert_eq!(fangsong["installed"], false);
    assert!(fangsong["substitutedWarning"]
        .as_str()
        .unwrap()
        .contains("FangSong"));

    let kaiti = fonts.iter().find(|f| f["familyName"] == "楷体_GB2312").unwrap();
    assert_eq!(kaiti["installed"], false);
    assert!(kaiti["substitutedWarning"]
        .as_str()
        .unwrap()
        .contains("KaiTi"));

    // User font install re-verifies immediately
    let install_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "font.install_user",
            "params": { "sourceDir": "C:\\CorpFonts", "profileId": "by-xz-41-a-2020" }
        })],
    );
    assert!(install_res[0].error.is_none());
    assert_eq!(
        install_res[0].result.as_ref().unwrap()["inspectAfter"]["allRequiredFontsInstalled"],
        true
    );
}

#[test]
fn doc_ingest_degrades_gracefully_with_clear_error_on_com_timeout() {
    let server = DaemonServer::new(MockWinWorker {
        installed_families: HashSet::new(),
        com_timeout: true,
        wps_available: true,
    });
    let res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "doc.ingest",
            "params": {
                "sourceType": "doc",
                "filePath": "C:\\legacy\\old.doc",
                "comEnginePriority": "wps_first"
            }
        })],
    );
    let err = res[0].error.as_ref().expect("timeout must return structured error");
    assert_eq!(err.code, -32012);
    assert!(err.message.contains("强杀进程树"));
}

#[test]
fn doc_ingest_directly_parses_docx_disguised_as_doc_without_invoking_com() {
    let disguised_doc = std::env::temp_dir().join(format!("duanwen_disguised_{}.doc", Uuid::new_v4()));
    {
        let file = std::fs::File::create(&disguised_doc).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("word/document.xml", opts).unwrap();
        std::io::Write::write_all(
            &mut zip,
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>关于开展专项排查的通知</w:t></w:r></w:p>
    <w:p><w:r><w:t>各单位请于本月底前报送材料。</w:t></w:r></w:p>
  </w:body>
</w:document>"#
                .as_bytes(),
        )
        .unwrap();
        zip.finish().unwrap();
    }

    // MockWinWorker::convert_doc_to_docx always errors; succeeding proves COM was bypassed
    let server = DaemonServer::new(MockWinWorker {
        installed_families: HashSet::new(),
        com_timeout: false,
        wps_available: false,
    });
    let res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "doc.ingest",
            "params": {
                "sourceType": "doc",
                "filePath": disguised_doc.to_string_lossy(),
                "comEnginePriority": "wps_first"
            }
        })],
    );
    let _ = std::fs::remove_file(&disguised_doc);
    assert!(res[0].error.is_none(), "unexpected error: {:?}", res[0].error);
    let body = res[0].result.as_ref().unwrap();
    assert!(body["ir"]["metadata"]["originalFileName"]
        .as_str()
        .unwrap()
        .ends_with(".doc"));
    assert!(body["ir"]["sourceFingerprint"]["visibleCharCount"].as_u64().unwrap() > 10);
}

#[test]
fn doc_ingest_rejects_empty_doc_file_before_com() {
    let empty_doc = std::env::temp_dir().join(format!("duanwen_empty_{}.doc", Uuid::new_v4()));
    std::fs::write(&empty_doc, b"").unwrap();

    let server = DaemonServer::new(MockWinWorker {
        installed_families: HashSet::new(),
        com_timeout: true,
        wps_available: true,
    });
    let res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "doc.ingest",
            "params": {
                "sourceType": "doc",
                "filePath": empty_doc.to_string_lossy()
            }
        })],
    );
    let _ = std::fs::remove_file(&empty_doc);
    let err = res[0].error.as_ref().expect("empty file must return error");
    assert_eq!(err.code, -32010);
    assert!(err.message.contains("0 字节"));
}

#[cfg(windows)]
#[test]
fn real_windows_host_smoke_directwrite_and_timeout_process_tree_kill() {
    let target_debug = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug/duanwen-win-worker.exe");
    if !target_debug.is_file() {
        return;
    }

    // 1. Real DirectWrite font inspection on Windows host
    let worker = SubprocessPlatformWorker::with_timeout(target_debug.clone(), Duration::from_secs(10));
    let required = vec![
        "方正小标宋简体".to_string(),
        "仿宋_GB2312".to_string(),
        "楷体_GB2312".to_string(),
        "黑体".to_string(),
        "宋体".to_string(),
    ];
    let inspected = worker.inspect_env(&required, "wps_first").expect("DirectWrite inspect");
    assert_eq!(inspected.fonts.len(), 5);

    // 2. Real timeout kill on a hanging worker process (1s timeout vs 15s hang)
    let fast_timeout_worker =
        SubprocessPlatformWorker::with_timeout(target_debug, Duration::from_secs(1));
    let err = fast_timeout_worker
        .invoke_raw(&json!({ "cmd": "sleep_hang", "millis": 15000 }))
        .unwrap_err();
    assert!(err.contains("强杀进程树"), "unexpected error: {err}");

    let _ = Uuid::new_v4();
}
