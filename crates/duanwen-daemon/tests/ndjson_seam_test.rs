use duanwen_core::platform::{ComEngineStatus, EnvInspectResult, FontCheckItem, PlatformWorker};
use duanwen_daemon::{DaemonServer, JsonRpcResponse};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use uuid::Uuid;
use zip::ZipArchive;

struct StubPlatformWorker {
    installed_fonts: Vec<String>,
    wps_available: bool,
}

impl PlatformWorker for StubPlatformWorker {
    fn inspect_env(
        &self,
        required_fonts: &[String],
        preferred_engine: &str,
    ) -> Result<EnvInspectResult, String> {
        let fonts: Vec<FontCheckItem> = required_fonts
            .iter()
            .map(|req| FontCheckItem {
                family_name: req.clone(),
                installed: self.installed_fonts.iter().any(|f| f == req),
                substituted_warning: None,
            })
            .collect();
        let all_installed = fonts.iter().all(|f| f.installed);
        Ok(EnvInspectResult {
            fonts,
            all_required_fonts_installed: all_installed,
            com: ComEngineStatus {
                wps_available: self.wps_available,
                office_available: false,
                preferred_engine: preferred_engine.to_string(),
            },
        })
    }
}

fn send_ndjson(server: &DaemonServer<StubPlatformWorker>, requests: &[Value]) -> Vec<JsonRpcResponse> {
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
        .map(|line| serde_json::from_str::<JsonRpcResponse>(line).unwrap())
        .collect()
}

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("duanwen_t1_{tag}_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn env_inspect_delegates_to_platform_worker_port() {
    let worker = StubPlatformWorker {
        installed_fonts: vec!["方正小标宋简体".into(), "黑体".into()],
        wps_available: true,
    };
    let server = DaemonServer::new(worker);

    let responses = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "env.inspect",
            "params": { "profileId": "by-xz-41-a-2020" }
        })],
    );

    assert_eq!(responses.len(), 1);
    assert!(responses[0].error.is_none());
    let result = responses[0].result.as_ref().unwrap();
    assert_eq!(result["allRequiredFontsInstalled"], false);
    assert_eq!(result["com"]["wpsAvailable"], true);
    assert_eq!(result["fonts"].as_array().unwrap().len(), 5);
}

#[test]
fn txt_ingest_to_docx_export_applies_by_xz_41_a_2020_and_passes_stage_6_5_guard() {
    let dir = temp_test_dir("txt_e2e");
    let src_txt = dir.join("sample.txt");
    let out_docx = dir.join("output.docx");

    let sample = "\
关于开展2026年度安全生产专项检查的通知
　　一、总体要求
（一）压实主体责任
1. 建立隐患排查台账
（1）重点岗位每日巡检
　　各部门需严格落实 ISO 9001 质量与安全要求，确保零遗漏。
";
    std::fs::write(&src_txt, sample).unwrap();

    let server = DaemonServer::new(StubPlatformWorker {
        installed_fonts: vec![],
        wps_available: false,
    });

    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "doc.ingest",
            "params": {
                "sourceType": "txt",
                "filePath": src_txt.to_string_lossy(),
                "profileId": "by-xz-41-a-2020",
                "allowStripLeadingLayoutIndent": true
            }
        })],
    );

    assert!(ingest_res[0].error.is_none());
    let ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir["schemaVersion"], "1.2.0");
    assert_eq!(ir["profileId"], "by-xz-41-a-2020");
    assert_eq!(ir["integrityPolicy"]["strictNoContentMutation"], true);
    assert_eq!(ir["integrityPolicy"]["autoApplyReviewFixes"], false);

    let blocks = ir["bodyBlocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 6);
    assert_eq!(blocks[0]["role"], "main_title");
    assert_eq!(blocks[1]["role"], "h1");
    assert_eq!(blocks[1]["content"], "一、总体要求");
    assert_eq!(blocks[2]["role"], "h2");
    assert_eq!(blocks[3]["role"], "h3");
    assert_eq!(blocks[4]["role"], "h4");
    assert_eq!(blocks[5]["role"], "body");
    assert_eq!(
        blocks[5]["content"],
        "各部门需严格落实 ISO 9001 质量与安全要求，确保零遗漏。"
    );

    let export_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "doc.export",
            "params": {
                "ir": ir,
                "outputPath": out_docx.to_string_lossy()
            }
        })],
    );

    assert!(export_res[0].error.is_none(), "export failed: {:?}", export_res[0].error);
    let report = &export_res[0].result.as_ref().unwrap()["integrityReport"];
    assert_eq!(
        report["visibleCharCount"].as_u64().unwrap(),
        ir["sourceFingerprint"]["visibleCharCount"].as_u64().unwrap()
    );
    assert!(out_docx.exists());

    // Inspect generated OOXML properties
    let mut zip = ZipArchive::new(File::open(&out_docx).unwrap()).unwrap();
    let mut doc_xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc_xml)
        .unwrap();

    // BY/XZ-41-A-2020 margins (3.7cm=2098, 3.5cm=1984, 2.8cm=1587, 2.6cm=1474)
    assert!(doc_xml.contains(r#"w:top="2098""#));
    assert!(doc_xml.contains(r#"w:bottom="1984""#));
    assert!(doc_xml.contains(r#"w:left="1587""#));
    assert!(doc_xml.contains(r#"w:right="1474""#));
    // 28pt exact line spacing (560 twips)
    assert!(doc_xml.contains(r#"w:line="560" w:lineRule="exact""#));
    // CJK + Times New Roman font slots & outline levels
    assert!(doc_xml.contains(r#"w:ascii="Times New Roman""#));
    assert!(doc_xml.contains(r#"w:eastAsia="方正小标宋简体""#));
    assert!(doc_xml.contains(r#"w:eastAsia="黑体""#));
    assert!(doc_xml.contains(r#"w:eastAsia="楷体_GB2312""#));
    assert!(doc_xml.contains(r#"w:eastAsia="仿宋_GB2312""#));
    assert!(doc_xml.contains(r#"<w:outlineLvl w:val="0"/>"#));
    assert!(doc_xml.contains(r#"<w:outlineLvl w:val="1"/>"#));
    assert!(doc_xml.contains(r#"<w:outlineLvl w:val="2"/>"#));
    assert!(doc_xml.contains(r#"<w:outlineLvl w:val="3"/>"#));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stage_6_5_guard_blocks_export_and_preserves_existing_file_on_content_mutation() {
    let dir = temp_test_dir("fail_closed");
    let out_docx = dir.join("protected.docx");
    std::fs::write(&out_docx, b"ORIGINAL_PROTECTED_BYTES").unwrap();

    let server = DaemonServer::new(StubPlatformWorker {
        installed_fonts: vec![],
        wps_available: false,
    });

    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 20,
            "method": "doc.ingest",
            "params": {
                "sourceType": "clipboard",
                "text": "测试公文标题\n第一段完整正文内容。"
            }
        })],
    );

    let mut tampered_ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    // Simulate silent unauthorized mutation (dropped one character without matching sourceFingerprint)
    tampered_ir["bodyBlocks"][1]["content"] = json!("第一段完整正文内容");

    let export_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "doc.export",
            "params": {
                "ir": tampered_ir,
                "outputPath": out_docx.to_string_lossy()
            }
        })],
    );

    let err = export_res[0].error.as_ref().expect("Stage 6.5 must fail closed");
    assert_eq!(err.code, -32065);
    assert_eq!(
        err.data.as_ref().unwrap()["kind"],
        json!("INTEGRITY_VIOLATION")
    );
    // Destination file must remain completely untouched
    assert_eq!(std::fs::read(&out_docx).unwrap(), b"ORIGINAL_PROTECTED_BYTES");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disabling_leading_indent_strip_preserves_exact_leading_spaces_through_stage_6_5() {
    let dir = temp_test_dir("preserve_indent");
    let out_docx = dir.join("preserved.docx");
    let server = DaemonServer::new(StubPlatformWorker {
        installed_fonts: vec![],
        wps_available: false,
    });

    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 30,
            "method": "doc.ingest",
            "params": {
                "sourceType": "clipboard",
                "text": "  标题带前导空格\n　　正文保留全角缩进。",
                "allowStripLeadingLayoutIndent": false
            }
        })],
    );

    let ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir["bodyBlocks"][0]["content"], "  标题带前导空格");
    assert_eq!(ir["bodyBlocks"][1]["content"], "　　正文保留全角缩进。");

    let export_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 31,
            "method": "doc.export",
            "params": {
                "ir": ir,
                "outputPath": out_docx.to_string_lossy()
            }
        })],
    );

    assert!(export_res[0].error.is_none(), "export failed: {:?}", export_res[0].error);
    assert!(out_docx.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn spawned_daemon_binary_serves_ndjson_over_real_stdio_pipes() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = temp_test_dir("real_stdio");
    let out_docx = dir.join("stdio_out.docx");
    let bin = env!("CARGO_BIN_EXE_duanwen-daemon");

    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn duanwen-daemon");

    {
        let mut stdin = child.stdin.take().unwrap();
        let req = json!({
            "jsonrpc": "2.0",
            "id": 100,
            "method": "doc.ingest",
            "params": {
                "sourceType": "clipboard",
                "text": "端文实测标题\n一、核心要求\n确保离线端到端闭环。"
            }
        });
        writeln!(stdin, "{req}").unwrap();
    }

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let stdout_str = String::from_utf8(output.stdout).unwrap();
    let resp: JsonRpcResponse = serde_json::from_str(stdout_str.trim()).unwrap();
    assert!(resp.error.is_none());
    let ir = resp.result.unwrap()["ir"].clone();

    let mut child2 = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn duanwen-daemon for export");
    {
        let mut stdin = child2.stdin.take().unwrap();
        let req = json!({
            "jsonrpc": "2.0",
            "id": 101,
            "method": "doc.export",
            "params": {
                "ir": ir,
                "outputPath": out_docx.to_string_lossy()
            }
        });
        writeln!(stdin, "{req}").unwrap();
    }
    let output2 = child2.wait_with_output().unwrap();
    assert!(output2.status.success());
    let resp2: JsonRpcResponse =
        serde_json::from_str(String::from_utf8(output2.stdout).unwrap().trim()).unwrap();
    assert!(resp2.error.is_none());
    assert!(out_docx.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
