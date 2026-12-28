use duanwen_core::platform::{ComEngineStatus, EnvInspectResult, PlatformWorker};
use duanwen_daemon::DaemonServer;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MINIMAL_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

struct ReleaseStubWorker;

impl PlatformWorker for ReleaseStubWorker {
    fn inspect_env(&self, _: &[String], preferred: &str) -> Result<EnvInspectResult, String> {
        Ok(EnvInspectResult {
            fonts: Vec::new(),
            all_required_fonts_installed: true,
            com: ComEngineStatus {
                wps_available: true,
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
        let p = out_dir.join("wide.png");
        std::fs::write(&p, MINIMAL_PNG).map_err(|e| e.to_string())?;
        Ok(vec![p])
    }
}

fn create_xlsx(path: &Path, cols: usize) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut row = String::from(r#"<row r="1">"#);
    for c in 0..cols {
        let col = ((b'A' + (c as u8)) as char).to_string();
        row.push_str(&format!(
            r#"<c r="{col}1" t="inlineStr"><is><t>项{}</t></is></c>"#,
            c + 1
        ));
    }
    row.push_str("</row>");
    let sheet = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{row}</sheetData></worksheet>"#
    );
    for (n, c) in [
        (
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
    ] {
        zip.start_file(n, opts).unwrap();
        zip.write_all(c.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn rpc(server: &DaemonServer<ReleaseStubWorker>, method: &str, params: Value) -> Value {
    let req = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    serde_json::to_value(server.handle_line(&req.to_string())).unwrap()
}

#[test]
fn full_v1_release_e2e_gbt_mid_footer_landscape_90_gdoc_roundtrip_and_fail_closed() {
    let tmp = std::env::temp_dir().join(format!("duanwen_t10_e2e_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let simple_xlsx = tmp.join("指标简表.xlsx");
    let wide_xlsx = tmp.join("年度预算宽表.xlsx");
    create_xlsx(&simple_xlsx, 3);
    create_xlsx(&wide_xlsx, 9);

    let server = DaemonServer::new(ReleaseStubWorker);
    let sample_text = concat!(
        "关于印发管理办法的通知\n",
        "各直属单位：\n",
        "一、工作目标\n",
        "严格执行公司公文规范。\n",
        "综合管理部\n",
        "2026年12月24日\n",
        "一、附则总则\n",
        "本办法自印发之日起施行。"
    );

    let sdir_a = tmp.join("session_machine_a");
    let ingested = rpc(
        &server,
        "doc.ingest",
        json!({
            "sourceType": "clipboard",
            "text": sample_text,
            "profileId": "gbt-9704-2012",
            "sessionDir": sdir_a.to_string_lossy()
        }),
    );
    let mut ir = ingested["result"]["ir"].clone();

    // 1. 启用红头、原生编号与中部可移动版记（放在正文与所附细则之间）
    ir["headerBlock"] = json!({
        "enabled": true,
        "issuingOrgBanner": "端文演示集团有限公司文件",
        "docNumber": "端文发〔2026〕1号",
        "signatory": "张明"
    });
    ir["exportOptions"]["emitNativeNumbering"] = json!(true);
    let blocks = ir["bodyBlocks"].as_array_mut().unwrap();
    let insert_idx = blocks.len() - 2; // 插在「一、附则总则」前
    blocks.insert(
        insert_idx,
        json!({
            "id": "blk_footer_mid",
            "kind": "footer_stamp",
            "enabled": true,
            "ccOrg": "公司领导",
            "printingOrg": "端文演示集团办公室",
            "printingDate": "2026年12月24日",
            "insertSectionBreakAfter": true
        }),
    );

    // 2. 添加简单 Excel（原生表）+ 宽表 Excel（横向 90° 页码高清图）
    let add1 = rpc(
        &server,
        "attachment.add",
        json!({
            "ir": ir,
            "filePath": simple_xlsx.to_string_lossy(),
            "sessionDir": sdir_a.to_string_lossy()
        }),
    );
    let add2 = rpc(
        &server,
        "attachment.add",
        json!({
            "ir": add1["result"]["ir"],
            "filePath": wide_xlsx.to_string_lossy(),
            "sessionDir": sdir_a.to_string_lossy()
        }),
    );
    let ready_ir = add2["result"]["ir"].clone();

    // 3. 保存 .gdoc 快照并彻底删除原机器会话目录，再跨机恢复
    let gdoc_path = tmp.join("跨机迁移工程.gdoc");
    let saved = rpc(
        &server,
        "doc.save_snapshot",
        json!({
            "ir": ready_ir,
            "outputPath": gdoc_path.to_string_lossy(),
            "sessionDir": sdir_a.to_string_lossy()
        }),
    );
    assert!(saved["error"].is_null(), "save snapshot failed: {saved}");
    std::fs::remove_dir_all(&sdir_a).unwrap();

    let sdir_b = tmp.join("session_machine_b");
    let opened = rpc(
        &server,
        "doc.open_snapshot",
        json!({
            "filePath": gdoc_path.to_string_lossy(),
            "sessionDir": sdir_b.to_string_lossy()
        }),
    );
    assert!(opened["error"].is_null(), "open snapshot failed: {opened}");

    // 4. 在新机器会话目录导出最终 Word 并通过阶段 6.5 全量校验
    let final_docx = tmp.join("端文发布成品.docx");
    let exported = rpc(
        &server,
        "doc.export",
        json!({
            "ir": opened["result"]["ir"],
            "outputPath": final_docx.to_string_lossy(),
            "sessionDir": sdir_b.to_string_lossy()
        }),
    );
    assert!(exported["error"].is_null(), "release e2e export failed: {exported}");
    assert_eq!(exported["result"]["integrityReport"]["verifiedTables"], 1);

    let mut zip = ZipArchive::new(File::open(&final_docx).unwrap()).unwrap();
    let mut doc_xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc_xml)
        .unwrap();
    assert!(doc_xml.contains(r#"w:type="linesAndChars""#));
    assert!(doc_xml.contains(r#"w:type w:val="nextPage""#));
    assert!(doc_xml.contains(r#"w:orient="landscape""#));
    assert!(doc_xml.contains(r#"<w:jc w:val="right"/>"#));
    assert!(doc_xml.contains(r#"w:right="1280" w:rightChars="400""#));
    assert!(zip.by_name("word/footer_land_odd.xml").is_ok());

    // 5. 阶段 6.5 Fail-Closed 红线：静默篡改正文时阻断落盘且绝不覆盖已有成品
    let sentinel = tmp.join("已有重要成品.docx");
    std::fs::write(&sentinel, b"DO_NOT_OVERWRITE").unwrap();
    let clean_ingest = rpc(
        &server,
        "doc.ingest",
        json!({
            "sourceType": "clipboard",
            "text": "重要红头文件\n正文不得被静默篡改。",
            "profileId": "by-xz-41-a-2020"
        }),
    );
    let mut tampered = clean_ingest["result"]["ir"].clone();
    tampered["bodyBlocks"][1]["content"] = json!("正文已被悄悄篡改。");
    let blocked = rpc(
        &server,
        "doc.export",
        json!({
            "ir": tampered,
            "outputPath": sentinel.to_string_lossy()
        }),
    );
    assert_eq!(blocked["error"]["code"], -32065);
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"DO_NOT_OVERWRITE");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn real_daemon_binary_host_env_inspect_and_profile_list_smoke() {
    let daemon_bin = env!("CARGO_BIN_EXE_duanwen-daemon");
    let mut child = Command::new(daemon_bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn duanwen-daemon");

    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc": "2.0", "id": 1, "method": "profile.list", "params": {}})
    )
    .unwrap();
    writeln!(
        stdin,
        "{}",
        json!({"jsonrpc": "2.0", "id": 2, "method": "env.inspect", "params": {"profileId": "by-xz-41-a-2020"}})
    )
    .unwrap();
    drop(stdin);

    let mut line1 = String::new();
    let mut line2 = String::new();
    reader.read_line(&mut line1).unwrap();
    reader.read_line(&mut line2).unwrap();
    let _ = child.wait();

    let r1: Value = serde_json::from_str(&line1).unwrap();
    let r2: Value = serde_json::from_str(&line2).unwrap();
    assert_eq!(r1["result"]["presets"].as_array().unwrap().len(), 2);
    assert_eq!(r1["result"]["presets"][0]["profileId"], "gbt-9704-2012");
    assert_eq!(r1["result"]["presets"][1]["profileId"], "regulation-writing-spec");
    assert_eq!(r1["result"]["presets"][1]["displayName"], "制度编写规范");
    assert!(r2["error"].is_null(), "env.inspect error: {r2}");
    assert!(r2["result"]["fonts"].is_array());
}

#[test]
fn real_handout_sample_classifies_header_numbered_points_dash_points_and_keeps_ooxml_consistent() {
    let tmp = std::env::temp_dir().join(format!("duanwen_handout_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).unwrap();
    let server = DaemonServer::new(ReleaseStubWorker);

    let handout = concat!(
        "2026年度公文写作培训讲义\n",
        "从零开始排版公文文档\n",
        "党群综合部 李先同\n",
        "2026年11月\n",
        "公文的写作是一份标准化的工作。\n",
        "一、版面设置\n",
        "我们直接打开WPS。\n",
        "（一）注意事项\n",
        "1.所有标题不得含最后一个点号；\n",
        "2.如需要使用带序号的点，可采用与标题相同的式样，一般不加粗；\n",
        "3.如要使用不带序号的点，同样缩进2字符，且一般不加粗。如：\n",
        "——如果每一点都比较短，最后一点用句号，前面用分号；\n",
        "——如果有一些点比较长，就统一用句号；\n"
    );

    let ingested = rpc(
        &server,
        "doc.ingest",
        json!({
            "sourceType": "clipboard",
            "text": handout,
            "profileId": "gbt-9704-2012"
        }),
    );
    let ir = ingested["result"]["ir"].clone();
    let blocks = ir["bodyBlocks"].as_array().unwrap();
    let roles: Vec<&str> = blocks.iter().map(|b| b["role"].as_str().unwrap()).collect();
    assert_eq!(
        roles,
        vec![
            "doc_type",
            "main_title",
            "author_org",
            "doc_date_header",
            "body",
            "h1",
            "body",
            "h2",
            "numbered_point",
            "numbered_point",
            "numbered_point",
            "dash_point",
            "dash_point",
        ]
    );
    // 带序号的点不应误触发“标题末标点”修复建议
    assert_eq!(ir["reviewFixes"].as_array().unwrap().len(), 0);

    let out_docx = tmp.join("handout_gbt.docx");
    let exported = rpc(
        &server,
        "doc.export",
        json!({
            "ir": ir,
            "outputPath": out_docx.to_string_lossy()
        }),
    );
    assert!(exported["error"].is_null(), "handout export failed: {exported}");

    let mut zip = ZipArchive::new(File::open(&out_docx).unwrap()).unwrap();
    let mut doc_xml = String::new();
    zip.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc_xml)
        .unwrap();

    // 验证文头（doc_type / author_org / doc_date_header）未退化为首行缩进正文，且包含文头空一行段后距与标题防孤行 keepNext
    assert!(doc_xml.contains(r#"w:after="579""#));
    assert!(doc_xml.contains(r#"<w:keepNext/>"#));
    assert!(doc_xml.contains(r#"<w:jc w:val="center"/>"#));
    // 确认 党群综合部 李先同 居中、无首行缩进、楷体_GB2312
    let author_pos = doc_xml.find("党群综合部 李先同").unwrap();
    let author_para = &doc_xml[doc_xml[..author_pos].rfind("<w:p>").unwrap()..author_pos];
    assert!(author_para.contains(r#"<w:jc w:val="center"/>"#));
    assert!(author_para.contains("楷体_GB2312"));
    assert!(!author_para.contains("firstLineChars"));
    // 确认 带序号的点 不加粗
    let np_pos = doc_xml.find("1.所有标题不得含最后一个点号；").unwrap();
    let np_para = &doc_xml[doc_xml[..np_pos].rfind("<w:p>").unwrap()..np_pos];
    assert!(!np_para.contains("<w:b/>"));

    let _ = std::fs::remove_dir_all(&tmp);
}
