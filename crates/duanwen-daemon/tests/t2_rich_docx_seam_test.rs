use duanwen_core::integrity::{verify_no_dangling_rids, IntegrityViolation};
use duanwen_core::platform::FallbackPlatformWorker;
use duanwen_daemon::{DaemonServer, JsonRpcResponse};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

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
    let d = std::env::temp_dir().join(format!("duanwen_t2_{tag}_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn build_rich_fixture_docx(dest: &Path) {
    let file = File::create(dest).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
</Types>"#;

    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>
  <Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/pic1.png"/>
  <Relationship Id="rId9" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/tbx.png"/>
</Relationships>"#;

    let numbering_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/>
      <w:numFmt w:val="chineseCounting"/>
      <w:lvlText w:val="%1、"/>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1">
    <w:abstractNumId w:val="1"/>
  </w:num>
</w:numbering>"#;

    let document_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
  xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"
  xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
  xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"
  xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">
  <w:body>
    <w:p><w:r><w:t>关于开展设备改造评估的报告</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>总体进展</w:t></w:r></w:p>
    <w:p>
      <w:r><w:rPr><w:b/></w:rPr><w:t>一是严格落实指标。</w:t></w:r>
      <w:r><w:t>单位面积能耗降至 12m</w:t></w:r>
      <w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:t>2</w:t></w:r>
      <w:r><w:t>（含 CO</w:t></w:r>
      <w:r><w:rPr><w:vertAlign w:val="subscript"/></w:rPr><w:t>2</w:t></w:r>
      <w:r><w:t> 指标）</w:t></w:r>
      <w:ins w:id="1" w:author="Test"><w:r><w:t>并完成复核。</w:t></w:r></w:ins>
      <w:del w:id="2" w:author="Test"><w:r><w:delText>旧草稿</w:delText></w:r></w:del>
    </w:p>
    <w:tbl>
      <w:tr><w:tc><w:p><w:r><w:t>车间</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>完成率</w:t></w:r></w:p></w:tc></w:tr>
      <w:tr><w:tc><w:p><w:r><w:t>一车间</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>98%</w:t></w:r></w:p></w:tc></w:tr>
    </w:tbl>
    <w:p>
      <w:r><w:drawing><wp:inline><wp:extent cx="6858000" cy="3429000"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>
    </w:p>
    <w:p>
      <m:oMathPara><m:oMath><m:r><m:t>E=mc^2</m:t></m:r></m:oMath></m:oMathPara>
    </w:p>
    <w:p>
      <mc:AlternateContent><mc:Choice><w:drawing><a:blip r:embed="rId9"/><w:txbxContent><w:p><w:r><w:t>文本框标注</w:t></w:r></w:p></w:txbxContent></w:drawing></mc:Choice></mc:AlternateContent>
    </w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#;

    for (name, bytes) in [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/numbering.xml", numbering_xml.as_bytes()),
        ("word/document.xml", document_xml.as_bytes()),
        ("word/media/pic1.png", b"\x89PNG\r\n\x1a\nFAKEPNG_MAIN_IMAGE"),
        ("word/media/tbx.png", b"\x89PNG\r\n\x1a\nFAKEPNG_TEXTBOX_ASSET"),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn docx_rich_ingest_and_export_preserves_spans_numpr_tables_images_formulas_and_passthrough() {
    let dir = temp_dir("rich_e2e");
    let src_docx = dir.join("rich_input.docx");
    let out_docx = dir.join("rich_output.docx");
    build_rich_fixture_docx(&src_docx);

    let server = DaemonServer::new(FallbackPlatformWorker);
    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "doc.ingest",
            "params": {
                "sourceType": "docx",
                "filePath": src_docx.to_string_lossy(),
                "sessionDir": dir.join("session").to_string_lossy()
            }
        })],
    );

    assert!(ingest_res[0].error.is_none(), "ingest error: {:?}", ingest_res[0].error);
    let payload = ingest_res[0].result.as_ref().unwrap();
    let ir = payload["ir"].clone();
    let session_dir = payload["sessionDir"].as_str().unwrap().to_string();

    let blocks = ir["bodyBlocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 7);
    assert_eq!(blocks[0]["role"], "main_title");
    assert_eq!(blocks[1]["role"], "h1");
    assert_eq!(blocks[1]["content"], "一、总体进展");
    assert_eq!(blocks[1]["numbering"]["sourceFormat"], "word_numPr");
    assert_eq!(blocks[2]["spans"].as_array().unwrap().len(), 3);
    assert_eq!(blocks[2]["spans"][0]["kind"], "leadBold");
    assert_eq!(blocks[2]["spans"][1]["kind"], "sup");
    assert_eq!(blocks[2]["spans"][2]["kind"], "sub");
    assert_eq!(blocks[2]["diagnostics"][0]["code"], "UNACCEPTED_TRACK_CHANGES");
    assert_eq!(blocks[3]["kind"], "embedded_table");
    assert_eq!(blocks[3]["rows"], 2);
    assert_eq!(blocks[3]["cols"], 2);
    assert_eq!(blocks[4]["kind"], "embedded_image");
    assert_eq!(blocks[5]["kind"], "embedded_formula");
    assert_eq!(blocks[6]["kind"], "raw_passthrough");

    let export_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "doc.export",
            "params": {
                "ir": ir,
                "outputPath": out_docx.to_string_lossy(),
                "sessionDir": session_dir
            }
        })],
    );

    assert!(export_res[0].error.is_none(), "export error: {:?}", export_res[0].error);
    let report = &export_res[0].result.as_ref().unwrap()["integrityReport"];
    assert_eq!(report["verifiedImages"], 2);
    assert_eq!(report["verifiedTables"], 1);
    assert_eq!(report["verifiedFormulas"], 1);
    assert_eq!(report["verifiedPassthroughNodes"], 1);

    // Verify table normalization & image 15.6cm clamping in exported XML
    let mut out_zip = ZipArchive::new(File::open(&out_docx).unwrap()).unwrap();
    let mut out_xml = String::new();
    out_zip
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut out_xml)
        .unwrap();
    assert!(out_xml.contains(r#"w:tblW w:w="8844" w:type="dxa""#));
    assert!(out_xml.contains("<w:tblHeader/>"));
    assert!(out_xml.contains("<w:cantSplit/>"));
    assert!(out_xml.contains(r#"cx="5616000""#));
    assert!(out_xml.contains("E=mc^2"));
    assert!(out_xml.contains("文本框标注"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn markdown_ingest_preserves_restricted_inline_spans_and_passes_stage_6_5() {
    let dir = temp_dir("md_e2e");
    let out_docx = dir.join("md_out.docx");
    let server = DaemonServer::new(FallbackPlatformWorker);

    let md = "# 关于能耗统计的说明\n\n## 一、核心指标\n\n**一是单位指标。**厂区面积 100m<sup>2</sup>，含 CO<sub>2</sub> 与 **重点监测** 数据。\n";
    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "doc.ingest",
            "params": {
                "sourceType": "md",
                "text": md
            }
        })],
    );
    assert!(ingest_res[0].error.is_none());
    let ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    let spans = ir["bodyBlocks"][2]["spans"].as_array().unwrap();
    assert_eq!(spans.len(), 4);
    assert_eq!(spans[0]["kind"], "leadBold");
    assert_eq!(spans[1]["kind"], "sup");
    assert_eq!(spans[2]["kind"], "sub");
    assert_eq!(spans[3]["kind"], "inlineBold");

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
    assert!(export_res[0].error.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stage_6_5_blocks_image_table_and_dangling_rid_violations() {
    let dir = temp_dir("violations");
    let src_docx = dir.join("rich_input.docx");
    let out_docx = dir.join("protected.docx");
    std::fs::write(&out_docx, b"KEEP_ME").unwrap();
    build_rich_fixture_docx(&src_docx);

    let server = DaemonServer::new(FallbackPlatformWorker);
    let session_dir = dir.join("session");
    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 20,
            "method": "doc.ingest",
            "params": {
                "sourceType": "docx",
                "filePath": src_docx.to_string_lossy(),
                "sessionDir": session_dir.to_string_lossy()
            }
        })],
    );
    let ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();

    // 1. Corrupt table cell text in session fragment -> must fail closed (-32065)
    let tbl_frag = session_dir.join(ir["bodyBlocks"][3]["fragmentPath"].as_str().unwrap());
    let orig_tbl = std::fs::read_to_string(&tbl_frag).unwrap();
    std::fs::write(&tbl_frag, orig_tbl.replace("98%", "99%")).unwrap();
    let res1 = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_docx.to_string_lossy(), "sessionDir": session_dir.to_string_lossy() }
        })],
    );
    assert_eq!(res1[0].error.as_ref().unwrap().code, -32065);
    assert_eq!(std::fs::read(&out_docx).unwrap(), b"KEEP_ME");
    std::fs::write(&tbl_frag, orig_tbl).unwrap();

    // 2. Corrupt image bytes in session assets -> ImageMultisetMismatch (-32065)
    let img_asset = session_dir.join(ir["bodyBlocks"][4]["assetPath"].as_str().unwrap());
    let orig_img = std::fs::read(&img_asset).unwrap();
    std::fs::write(&img_asset, b"TAMPERED_IMAGE").unwrap();
    let res2 = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 22,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_docx.to_string_lossy(), "sessionDir": session_dir.to_string_lossy() }
        })],
    );
    assert_eq!(res2[0].error.as_ref().unwrap().code, -32065);
    assert_eq!(std::fs::read(&out_docx).unwrap(), b"KEEP_ME");
    std::fs::write(&img_asset, orig_img).unwrap();

    // 3. Remove passthrough fragment -> PASSTHROUGH_BLOCKED (-32066)
    let raw_frag = session_dir.join(ir["bodyBlocks"][6]["fragmentPath"].as_str().unwrap());
    std::fs::remove_file(&raw_frag).unwrap();
    let res3 = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 23,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_docx.to_string_lossy(), "sessionDir": session_dir.to_string_lossy() }
        })],
    );
    assert_eq!(res3[0].error.as_ref().unwrap().code, -32066);
    assert_eq!(std::fs::read(&out_docx).unwrap(), b"KEEP_ME");

    // 4. Dangling rId check detects broken relationship
    let bad_zip = dir.join("dangling.docx");
    {
        let mut z = ZipWriter::new(File::create(&bad_zip).unwrap());
        let opts = SimpleFileOptions::default();
        z.start_file("word/document.xml", opts).unwrap();
        z.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><w:body><w:p><w:r><a:blip r:embed="rId999"/></w:r></w:p></w:body></w:document>"#).unwrap();
        z.start_file("word/_rels/document.xml.rels", opts).unwrap();
        z.write_all(br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#).unwrap();
        z.finish().unwrap();
    }
    let err = verify_no_dangling_rids(&bad_zip).unwrap_err();
    assert!(matches!(err, IntegrityViolation::DanglingRelationship { .. }));

    let _ = std::fs::remove_dir_all(&dir);
}
