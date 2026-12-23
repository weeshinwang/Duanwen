use duanwen_core::platform::FallbackPlatformWorker;
use duanwen_daemon::{DaemonServer, JsonRpcResponse};
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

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
    let d = std::env::temp_dir().join(format!("duanwen_t6_{tag}_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn build_fixture_docx(dest: &Path) {
    let mut zip = ZipWriter::new(File::create(dest).unwrap());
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
  <Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/pic1.png"/>
</Relationships>"#;
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
  xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
  xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
  xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture">
  <w:body>
    <w:p><w:r><w:t>跨机迁移工程快照测试</w:t></w:r></w:p>
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>项目</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>达标</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
    <w:p><w:r><w:drawing><wp:inline><wp:extent cx="3000000" cy="2000000"/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip r:embed="rId7"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#;

    for (name, bytes) in [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/document.xml", doc_xml.as_bytes()),
        ("word/media/pic1.png", b"\x89PNG\r\n\x1a\nSNAPSHOT_IMG"),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn self_contained_gdoc_snapshot_roundtrips_assets_and_passes_stage_6_5_after_original_session_deleted()
{
    let dir = temp_dir("roundtrip");
    let src_docx = dir.join("source.docx");
    let orig_session = dir.join("session_machine_a");
    let snapshot_gdoc = dir.join("handoff.gdoc");
    let new_session = dir.join("session_machine_b");
    let out_docx = dir.join("exported_on_machine_b.docx");
    build_fixture_docx(&src_docx);

    let server = DaemonServer::new(FallbackPlatformWorker);

    // Machine A: ingest rich docx and save self-contained .gdoc snapshot
    let ingest = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "doc.ingest",
            "params": {
                "sourceType": "docx",
                "filePath": src_docx.to_string_lossy(),
                "sessionDir": orig_session.to_string_lossy()
            }
        })],
    );
    let ir_a = ingest[0].result.as_ref().unwrap()["ir"].clone();

    let saved = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "doc.save_snapshot",
            "params": {
                "ir": ir_a,
                "outputPath": snapshot_gdoc.to_string_lossy(),
                "sessionDir": orig_session.to_string_lossy()
            }
        })],
    );
    assert!(saved[0].error.is_none(), "{:?}", saved[0].error);
    assert!(snapshot_gdoc.exists());

    // Delete original source & Machine A session completely to prove .gdoc is 100% self-contained!
    std::fs::remove_file(&src_docx).unwrap();
    std::fs::remove_dir_all(&orig_session).unwrap();

    // Machine B: open snapshot into brand new session dir and export .docx
    let reopened = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "doc.open_snapshot",
            "params": {
                "filePath": snapshot_gdoc.to_string_lossy(),
                "sessionDir": new_session.to_string_lossy()
            }
        })],
    );
    assert!(reopened[0].error.is_none(), "{:?}", reopened[0].error);
    let ir_b = reopened[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir_b["sourceFingerprint"], ir_a["sourceFingerprint"]);
    assert_eq!(ir_b["bodyBlocks"], ir_a["bodyBlocks"]);

    let exported = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "doc.export",
            "params": {
                "ir": ir_b,
                "outputPath": out_docx.to_string_lossy(),
                "sessionDir": new_session.to_string_lossy()
            }
        })],
    );
    assert!(exported[0].error.is_none(), "{:?}", exported[0].error);
    let report = &exported[0].result.as_ref().unwrap()["integrityReport"];
    assert_eq!(report["verifiedImages"], 1);
    assert_eq!(report["verifiedTables"], 1);

    let _ = std::fs::remove_dir_all(&dir);
}
