use duanwen_core::platform::FallbackPlatformWorker;
use duanwen_daemon::{DaemonServer, JsonRpcResponse};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use uuid::Uuid;
use zip::ZipArchive;

fn send_ndjson(server: &DaemonServer<FallbackPlatformWorker>, requests: &[Value]) -> Vec<JsonRpcResponse> {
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
    let d = std::env::temp_dir().join(format!("duanwen_t5_{tag}_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn gbt_9704_strict_doc_grid_native_numbering_red_header_and_mid_document_footer_stamp() {
    let dir = temp_dir("gbt9704");
    let out_docx = dir.join("gbt_notice_with_regulation.docx");
    let server = DaemonServer::new(FallbackPlatformWorker);

    let text = "\
关于印发安全生产管理细则的通知
各部门、各车间：
一、工作要求
请各单位认真组织学习并严格落实。
安全生产管理细则
一、总则
第一条 为规范现场安全管理，特制定本细则。
";

    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "doc.ingest",
            "params": {
                "sourceType": "clipboard",
                "text": text,
                "profileId": "gbt-9704-2012"
            }
        })],
    );
    assert!(ingest_res[0].error.is_none());
    let mut ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();

    // Enable red-head header, native Word numbering, and insert movable FooterStampBlock in the middle!
    ir["headerBlock"] = json!({
        "enabled": true,
        "issuingOrgBanner": "端文集团有限责任公司文件",
        "docNumber": "端文发〔2026〕18号"
    });
    ir["exportOptions"]["emitNativeNumbering"] = json!(true);
    let blocks = ir["bodyBlocks"].as_array_mut().unwrap();
    // Insert footer_stamp right after notice body (index 4), BEFORE the attached regulation!
    blocks.insert(
        4,
        json!({
            "id": "blk_footer_stamp",
            "kind": "footer_stamp",
            "enabled": true,
            "ccOrg": "公司领导、各分厂",
            "printingOrg": "综合管理部",
            "printingDate": "2026年12月24日",
            "insertSectionBreakAfter": true
        }),
    );

    let export_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "doc.export",
            "params": {
                "ir": ir,
                "outputPath": out_docx.to_string_lossy()
            }
        })],
    );
    assert!(
        export_res[0].error.is_none(),
        "GB/T 9704 export failed: {:?}",
        export_res[0].error
    );

    let mut zip = ZipArchive::new(File::open(&out_docx).unwrap()).unwrap();
    let mut doc_xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc_xml)
        .unwrap();
    let mut ftr1_xml = String::new();
    zip.by_name("word/footer1.xml")
        .unwrap()
        .read_to_string(&mut ftr1_xml)
        .unwrap();

    // 1. strictDocGrid 22x28 (28.95pt -> 579 twips)
    assert!(doc_xml.contains(r#"w:docGrid w:type="linesAndChars" w:linePitch="579""#));
    // 2. Red-head banner & separator
    assert!(doc_xml.contains("端文集团有限责任公司文件"));
    assert!(doc_xml.contains(r#"w:color w:val="B91C1C""#));
    // 3. Mid-document FooterStampBlock followed by nextPage section break before attached regulation
    assert!(doc_xml.contains("抄送：公司领导、各分厂。"));
    assert!(doc_xml.contains("综合管理部    2026年12月24日印发"));
    assert!(doc_xml.contains(r#"<w:type w:val="nextPage"/>"#));
    // 4. Native w:numPr + word/numbering.xml included
    assert!(doc_xml.contains("<w:numPr>"));
    assert!(zip.by_name("word/numbering.xml").is_ok());
    // 5. GB/T 9704 page number spacing "— {n} —"
    assert!(ftr1_xml.contains("— "));
    assert!(ftr1_xml.contains(" —"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_toml_profile_can_be_imported_and_used_for_export() {
    let dir = temp_dir("custom_toml");
    let out_docx = dir.join("custom.docx");
    let server = DaemonServer::new(FallbackPlatformWorker);

    let toml_profile = r#"
profileId = "corp-custom-2026"
displayName = "自定义企业规范（2026）"
requiredFonts = ["仿宋_GB2312", "黑体"]
latinFont = "Times New Roman"
headerBlockDefaultEnabled = false
footerStampDefaultEnabled = false
landscapePageNumberMode = "standard_bottom_outer"

[page]
size = "A4"
footerDistanceCm = 2.5
layoutGridMode = "fixedLineSpacing"
lineSpacingPt = 30.0

[page.marginsCm]
top = 3.5
bottom = 3.0
left = 2.8
right = 2.6

[typography.body]
font = "仿宋_GB2312"
sizePt = 16
bold = false
align = "justify"
firstLineIndentChars = 2

[typography.main_title]
font = "黑体"
sizePt = 22
bold = false
align = "center"
firstLineIndentChars = 0

[headingStyles.h1]
font = "黑体"
sizePt = 16
bold = false
outlineLvl = 0
firstLineIndentChars = 2

[pageNumber]
font = "宋体"
sizePt = 14
format = "—{n}—"
mirrorOddEvenOuter = true
"#;

    let import_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "profile.import",
            "params": { "content": toml_profile, "format": "toml" }
        })],
    );
    assert!(import_res[0].error.is_none(), "{:?}", import_res[0].error);

    let list_res = send_ndjson(
        &server,
        &[json!({ "jsonrpc": "2.0", "id": 11, "method": "profile.list", "params": {} })],
    );
    let presets = list_res[0].result.as_ref().unwrap()["presets"].as_array().unwrap();
    assert!(presets.iter().any(|p| p["profileId"] == "corp-custom-2026"));

    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "doc.ingest",
            "params": { "sourceType": "clipboard", "text": "自定义预设测试标题\n正文内容。" }
        })],
    );
    let mut ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    ir["profileId"] = json!("corp-custom-2026");

    let export_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_docx.to_string_lossy() }
        })],
    );
    assert!(export_res[0].error.is_none(), "{:?}", export_res[0].error);

    let mut zip = ZipArchive::new(File::open(&out_docx).unwrap()).unwrap();
    let mut doc_xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc_xml)
        .unwrap();
    // 30pt -> 600 twips
    assert!(doc_xml.contains(r#"w:line="600" w:lineRule="exact""#));
    let _ = std::fs::remove_dir_all(&dir);
}
