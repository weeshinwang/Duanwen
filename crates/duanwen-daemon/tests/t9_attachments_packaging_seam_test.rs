use duanwen_core::platform::{ComEngineStatus, EnvInspectResult, PlatformWorker};
use duanwen_daemon::DaemonServer;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MINIMAL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

struct StubExcelWorker {
    render_ok: bool,
}

impl PlatformWorker for StubExcelWorker {
    fn inspect_env(&self, _: &[String], preferred: &str) -> Result<EnvInspectResult, String> {
        Ok(EnvInspectResult {
            fonts: Vec::new(),
            all_required_fonts_installed: true,
            com: ComEngineStatus {
                wps_available: self.render_ok,
                office_available: false,
                preferred_engine: preferred.to_string(),
            },
        })
    }

    fn render_excel_to_images(
        &self,
        _excel_path: &Path,
        out_dir: &Path,
        _preferred_engine: &str,
    ) -> Result<Vec<PathBuf>, String> {
        if !self.render_ok {
            return Err("COM 渲染超时（已终止进程）".to_string());
        }
        let img = out_dir.join("sheet1.png");
        std::fs::write(&img, MINIMAL_PNG).map_err(|e| e.to_string())?;
        Ok(vec![img])
    }
}

fn create_test_xlsx(path: &Path, cols: usize, include_chart: bool, uncached_formula: bool) {
    let file = File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
    let wb = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="汇总表" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;
    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#;

    let mut row1 = String::from(r#"<row r="1">"#);
    let mut row2 = String::from(r#"<row r="2">"#);
    for c in 0..cols {
        let col_letter = ((b'A' + (c as u8)) as char).to_string();
        row1.push_str(&format!(
            r#"<c r="{col_letter}1" t="inlineStr"><is><t>列{}</t></is></c>"#,
            c + 1
        ));
        if uncached_formula && c == 0 {
            row2.push_str(&format!(r#"<c r="{col_letter}2"><f>SUM(B2:C2)</f></c>"#));
        } else {
            row2.push_str(&format!(r#"<c r="{col_letter}2"><v>{}</v></c>"#, (c + 1) * 10));
        }
    }
    row1.push_str("</row>");
    row2.push_str("</row>");
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>{row1}{row2}</sheetData>
</worksheet>"#
    );

    for (name, content) in [
        ("[Content_Types].xml", ct),
        ("_rels/.rels", rels),
        ("xl/workbook.xml", wb),
        ("xl/_rels/workbook.xml.rels", wb_rels),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    if include_chart {
        zip.start_file("xl/charts/chart1.xml", opts).unwrap();
        zip.write_all(b"<chartSpace/>").unwrap();
    }
    zip.finish().unwrap();
}

fn rpc(server: &DaemonServer<StubExcelWorker>, method: &str, params: Value) -> Value {
    let req = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let resp = server.handle_line(&req.to_string());
    serde_json::to_value(resp).unwrap()
}

fn read_zip_text(path: &Path, name: &str) -> Option<String> {
    let mut zip = ZipArchive::new(File::open(path).unwrap()).unwrap();
    let mut entry = zip.by_name(name).ok()?;
    let mut buf = String::new();
    entry.read_to_string(&mut buf).ok()?;
    Some(buf)
}

#[test]
fn simple_excel_routes_to_native_table_and_passes_stage_6_5_in_merged_doc() {
    let tmp = std::env::temp_dir().join(format!("duanwen_t9_simple_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let xlsx = tmp.join("季度台账.xlsx");
    create_test_xlsx(&xlsx, 3, false, false);

    let server = DaemonServer::new(StubExcelWorker { render_ok: true });
    let ingest = rpc(
        &server,
        "doc.ingest",
        json!({
            "sourceType": "clipboard",
            "text": "关于报送季度台账的通知\n各部门：\n一、工作要求\n请按期报送台账。",
            "profileId": "by-xz-41-a-2020"
        }),
    );
    let ir = ingest["result"]["ir"].clone();
    let sdir = tmp.join("session");

    let added = rpc(
        &server,
        "attachment.add",
        json!({
            "ir": ir,
            "filePath": xlsx.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert_eq!(added["result"]["item"]["embedMode"], "native_word_table");
    assert_eq!(added["result"]["diagnostics"].as_array().unwrap().len(), 0);
    let updated_ir = added["result"]["ir"].clone();

    let out_docx = tmp.join("merged.docx");
    let exp = rpc(
        &server,
        "doc.export",
        json!({
            "ir": updated_ir,
            "outputPath": out_docx.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert!(exp["error"].is_null(), "export error: {exp}");
    assert_eq!(exp["result"]["integrityReport"]["verifiedTables"], 1);
    let doc_xml = read_zip_text(&out_docx, "word/document.xml").unwrap();
    assert!(doc_xml.contains("附件1：季度台账"));
    assert!(doc_xml.contains("<w:tbl>"));
    assert!(doc_xml.contains("列1"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn wide_chart_excel_uncached_formula_and_landscape_90_deg_vs_standard_footer() {
    let tmp = std::env::temp_dir().join(format!("duanwen_t9_land_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let xlsx = tmp.join("经营指标宽表.xlsx");
    create_test_xlsx(&xlsx, 10, true, true);

    let server = DaemonServer::new(StubExcelWorker { render_ok: true });
    let ingest = rpc(
        &server,
        "doc.ingest",
        json!({
            "sourceType": "clipboard",
            "text": "关于印发经营指标的通知\n一、总体安排\n具体指标见附件。",
            "profileId": "gbt-9704-2012"
        }),
    );
    let sdir = tmp.join("session");
    let added = rpc(
        &server,
        "attachment.add",
        json!({
            "ir": ingest["result"]["ir"],
            "filePath": xlsx.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert_eq!(added["result"]["item"]["embedMode"], "com_hd_image");
    assert_eq!(added["result"]["item"]["orientation"], "landscape");
    assert_eq!(added["result"]["diagnostics"][0]["code"], "UNCACHED_EXCEL_FORMULA");

    // 1. GB/T 9704-2012 默认启用横向侧边旋转 90° 页码框
    let gbt_docx = tmp.join("gbt_landscape.docx");
    let exp_gbt = rpc(
        &server,
        "doc.export",
        json!({
            "ir": added["result"]["ir"],
            "outputPath": gbt_docx.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert!(exp_gbt["error"].is_null(), "gbt export error: {exp_gbt}");
    let doc_xml = read_zip_text(&gbt_docx, "word/document.xml").unwrap();
    assert!(doc_xml.contains(r#"w:orient="landscape""#));
    let rot_footer = read_zip_text(&gbt_docx, "word/footer_land_odd.xml")
        .expect("GB/T landscape must generate dedicated rotated 90° footer");
    assert!(rot_footer.contains(r#"rot="5400000""#));
    assert!(rot_footer.contains("PAGE"));

    // 2. 单项覆盖为标准底部外侧页码时不生成旋转页码框
    let mut std_ir = added["result"]["ir"].clone();
    std_ir["attachments"][0]["landscapePageNumberMode"] = json!("standard_bottom_outer");
    let std_docx = tmp.join("std_landscape.docx");
    let exp_std = rpc(
        &server,
        "doc.export",
        json!({
            "ir": std_ir,
            "outputPath": std_docx.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert!(exp_std["error"].is_null(), "std export error: {exp_std}");
    assert!(read_zip_text(&std_docx, "word/footer_land_odd.xml").is_none());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn com_failure_degrades_gracefully_and_folder_and_zip_package_modes_work() {
    let tmp = std::env::temp_dir().join(format!("duanwen_t9_pkg_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let xlsx = tmp.join("预算明细.xlsx");
    create_test_xlsx(&xlsx, 9, false, false);

    let failing_server = DaemonServer::new(StubExcelWorker { render_ok: false });
    let ingest = rpc(
        &failing_server,
        "doc.ingest",
        json!({
            "sourceType": "clipboard",
            "text": "预算通知\n正文内容见附件。",
            "profileId": "by-xz-41-a-2020"
        }),
    );
    let sdir = tmp.join("session");
    let added = rpc(
        &failing_server,
        "attachment.add",
        json!({
            "ir": ingest["result"]["ir"],
            "filePath": xlsx.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    let base_ir = added["result"]["ir"].clone();

    // 1. merged_single_doc 下 COM 失败时自动降级为独立规范命名附件，且主文档仍通过阶段 6.5
    let merged_out = tmp.join("预算正文.docx");
    let exp_degraded = rpc(
        &failing_server,
        "doc.export",
        json!({
            "ir": base_ir,
            "outputPath": merged_out.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert!(exp_degraded["error"].is_null(), "degraded export failed: {exp_degraded}");
    assert!(!exp_degraded["result"]["attachmentWarnings"].as_array().unwrap().is_empty());
    assert!(tmp.join("预算正文_附件").join("附件1_预算明细.xlsx").is_file());

    // 2. main_doc_plus_renamed_folder
    let mut folder_ir = base_ir.clone();
    folder_ir["exportOptions"]["packageMode"] = json!("main_doc_plus_renamed_folder");
    let folder_out = tmp.join("通知目录版.docx");
    let exp_folder = rpc(
        &failing_server,
        "doc.export",
        json!({
            "ir": folder_ir,
            "outputPath": folder_out.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert!(exp_folder["error"].is_null());
    assert!(tmp.join("通知目录版_附件").join("附件1_预算明细.xlsx").is_file());

    // 3. main_doc_plus_zip
    let mut zip_ir = base_ir;
    zip_ir["exportOptions"]["packageMode"] = json!("main_doc_plus_zip");
    let zip_out = tmp.join("通知打包版.docx");
    let exp_zip = rpc(
        &failing_server,
        "doc.export",
        json!({
            "ir": zip_ir,
            "outputPath": zip_out.to_string_lossy(),
            "sessionDir": sdir.to_string_lossy()
        }),
    );
    assert!(exp_zip["error"].is_null());
    let zip_artifact = PathBuf::from(exp_zip["result"]["packageArtifactPath"].as_str().unwrap());
    assert!(zip_artifact.is_file());
    let archive = ZipArchive::new(File::open(&zip_artifact).unwrap()).unwrap();
    let names: Vec<String> = archive.file_names().map(ToString::to_string).collect();
    assert!(names.iter().any(|n| n == "通知打包版.docx"));
    assert!(names.iter().any(|n| n == "附件1_预算明细.xlsx"));

    let _ = std::fs::remove_dir_all(&tmp);
}
