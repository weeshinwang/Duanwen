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

#[test]
fn regulation_writing_spec_formats_chapters_sections_articles_items_toc_and_review_fixes() {
    let dir = std::env::temp_dir().join(format!("duanwen_reg_spec_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let out_docx = dir.join("regulation.docx");
    let server = DaemonServer::new(FallbackPlatformWorker);

    let reg_text = concat!(
        "端文科技制度管理暂行办法\n",
        "（2026年12月08日总经理办公会审议通过）\n",
        "目录\n",
        "第一章　总　则\n",
        "第一节　职责分工\n",
        "第二章　附　则\n",
        "第一章 总则\n",
        "第一节　职责分工\n",
        "第一条　为规范制度编写工作，制定本办法。\n",
        "本办法适用于公司各部门及相关直属单位。\n",
        "（一）负责制度起草与合法合规审查；\n",
        "1. 统筹制定年度制度建设计划；\n",
        "2. 组织开展制度执行评估。\n",
        "（二）负责制度发布归档与定期修订。\n",
        "第二章　附　则\n",
        "第一条　本办法参照第一章第一条执行，自发布之日起施行。\n",
        "附件：1. 制度起草审批表。\n",
        "端文科技有限公司\n",
        "2026年12月28日\n",
    );

    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "doc.ingest",
            "params": {
                "sourceType": "clipboard",
                "text": reg_text,
                "profileId": "regulation-writing-spec"
            }
        })],
    );
    assert!(ingest_res[0].error.is_none(), "{:?}", ingest_res[0].error);
    let ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir["profileId"], "regulation-writing-spec");

    let blocks = ir["bodyBlocks"].as_array().unwrap();
    assert_eq!(blocks[0]["role"], "main_title");
    assert_eq!(blocks[1]["role"], "subtitle");
    assert_eq!(blocks[2]["role"], "doc_type"); // 目录
    assert_eq!(blocks[3]["role"], "body"); // 目录条目-章
    assert_eq!(blocks[4]["role"], "body"); // 目录条目-节
    assert_eq!(blocks[5]["role"], "body"); // 目录条目-章
    assert_eq!(blocks[6]["role"], "h1"); // 第一章 总则
    assert_eq!(blocks[7]["role"], "h2"); // 第一节　职责分工
    assert_eq!(blocks[8]["role"], "numbered_point"); // 第一条
    assert_eq!(blocks[9]["role"], "body"); // 款
    assert_eq!(blocks[10]["role"], "h3"); // （一）
    assert_eq!(blocks[11]["role"], "h4"); // 1.
    assert_eq!(blocks[12]["role"], "h4"); // 2.
    assert_eq!(blocks[13]["role"], "h3"); // （二）
    assert_eq!(blocks[14]["role"], "h1"); // 第二章　附　则
    assert_eq!(blocks[15]["role"], "numbered_point"); // 跨章重起的第一条
    assert_eq!(blocks[16]["role"], "attachment_list");
    assert_eq!(blocks[17]["role"], "signature_org");
    assert_eq!(blocks[18]["role"], "signature_date");

    // 校验制度体例只读体检建议：两字章名空一格、跨章条号重起修正为第二条、日期去虚位零、附件去末尾标点
    let fixes = ir["reviewFixes"].as_array().unwrap();
    assert!(
        fixes
            .iter()
            .any(|f| f["ruleType"] == "regulation_chapter_spacing" && f["afterText"] == "第一章\u{3000}总\u{3000}则"),
        "missing chapter spacing fix: {fixes:?}"
    );
    assert!(
        fixes
            .iter()
            .any(|f| f["ruleType"] == "renumber_sequence"
                && f["afterText"].as_str().unwrap().starts_with("第二条")),
        "missing continuous article renumber fix: {fixes:?}"
    );
    assert!(
        fixes
            .iter()
            .any(|f| f["ruleType"] == "regulation_date_leading_zero"
                && f["afterText"] == "（2026年12月8日总经理办公会审议通过）"),
        "missing leading zero date fix: {fixes:?}"
    );
    assert!(
        fixes
            .iter()
            .any(|f| f["ruleType"] == "strip_attachment_trailing_punct"
                && f["afterText"] == "附件：1. 制度起草审批表"),
        "missing attachment trailing punct fix: {fixes:?}"
    );
    // 校验违规跨章引用提示（“第一章第一条”）
    assert!(blocks[15]["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["message"].as_str().unwrap().contains("不写章号")));

    // 导出 DOCX 并校验阶段 6.5 内容零增删与 OOXML 严格版式
    let export_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 22,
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
    let mut footer1_xml = String::new();
    zip.by_name("word/footer1.xml")
        .unwrap()
        .read_to_string(&mut footer1_xml)
        .unwrap();
    let mut footer2_xml = String::new();
    zip.by_name("word/footer2.xml")
        .unwrap()
        .read_to_string(&mut footer2_xml)
        .unwrap();

    // 固定值 29 磅 (580 twips)、全黑文字、章段前空一行 (580)、节段前段后 0.5 行 (290)
    assert!(doc_xml.contains(r#"w:line="580" w:lineRule="exact""#));
    assert!(doc_xml.contains(r#"w:linePitch="580""#));
    assert!(doc_xml.contains(r#"w:before="580" w:after="0" w:line="580""#));
    assert!(doc_xml.contains(r#"w:before="290" w:after="290" w:line="580""#));
    assert!(doc_xml.contains(r#"w:color w:val="000000""#));
    // 条号“第一条”使用黑体，条文正文使用仿宋_GB2312
    assert!(doc_xml.contains(r#"w:eastAsia="黑体" w:cs="Times New Roman"/><w:color w:val="000000"/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr><w:t xml:space="preserve">第一条</w:t>"#));
    assert!(doc_xml.contains(r#"w:eastAsia="仿宋_GB2312" w:cs="Times New Roman"/><w:color w:val="000000"/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr><w:t xml:space="preserve">　为规范制度编写工作，制定本办法。</w:t>"#));
    // 只有章（outlineLvl=0）和节（outlineLvl=1）列入目录，项/目无 outlineLvl=2/3
    assert!(doc_xml.contains(r#"w:outlineLvl w:val="0""#));
    assert!(doc_xml.contains(r#"w:outlineLvl w:val="1""#));
    assert!(!doc_xml.contains(r#"w:outlineLvl w:val="2""#));
    assert!(!doc_xml.contains(r#"w:outlineLvl w:val="3""#));
    // 单页居右空一字、双页居左空一字
    assert!(footer1_xml.contains(r#"w:rightChars="100""#));
    assert!(footer2_xml.contains(r#"w:leftChars="100""#));

    // 验证 doc.reclassify 将已按 9704 导入的制度文档切换为“制度编写规范”后立即识别章/条
    let gbt_ingest = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 23,
            "method": "doc.ingest",
            "params": {
                "sourceType": "clipboard",
                "text": "测试制度办法\n第一章　总　则\n第一条　为测试切换规范，制定本办法。",
                "profileId": "gbt-9704-2012"
            }
        })],
    );
    let gbt_ir = gbt_ingest[0].result.as_ref().unwrap()["ir"].clone();
    let reclass_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 24,
            "method": "doc.reclassify",
            "params": {
                "ir": gbt_ir,
                "profileId": "regulation-writing-spec"
            }
        })],
    );
    assert!(reclass_res[0].error.is_none(), "{:?}", reclass_res[0].error);
    let re_ir = &reclass_res[0].result.as_ref().unwrap()["ir"];
    assert_eq!(re_ir["profileId"], "regulation-writing-spec");
    assert_eq!(re_ir["bodyBlocks"][1]["role"], "h1");
    assert_eq!(re_ir["bodyBlocks"][2]["role"], "numbered_point");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn custom_profile_ai_fence_persistence_structure_mode_and_delete_roundtrip() {
    let dir = std::env::temp_dir().join(format!(
        "duanwen_custom_profile_persist_{}",
        uuid::Uuid::new_v4()
    ));
    let profiles_dir = dir.join("custom-profiles");
    std::fs::create_dir_all(&dir).unwrap();

    let server = DaemonServer::with_profiles_dir(
        FallbackPlatformWorker,
        Some(profiles_dir.clone()),
    );

    // 1. 模拟 AI 回复：带有中文说明文字与 ```json 代码块围栏，且启用 structureMode: "regulation"
    let ai_reply = r#"已确认全部参数，以下是为您生成的规范配置：
```json
{
  "profileId": "acme-regulation-2026",
  "displayName": "博云内部制度排版规范",
  "structureMode": "regulation",
  "page": {
    "size": "A4",
    "marginsCm": { "top": 3.7, "bottom": 3.5, "left": 2.8, "right": 2.6 },
    "footerDistanceCm": 2.8,
    "layoutGridMode": "strictDocGrid",
    "linesPerPage": 22,
    "charsPerLine": 28,
    "lineSpacingPt": 29.0
  },
  "requiredFonts": ["方正小标宋简体", "仿宋_GB2312", "楷体_GB2312", "黑体", "宋体"],
  "latinFont": "Times New Roman",
  "typography": {
    "main_title": { "font": "方正小标宋简体", "sizePt": 22, "bold": false, "align": "center", "firstLineIndentChars": 0 },
    "body": { "font": "仿宋_GB2312", "sizePt": 16, "bold": false, "align": "justify", "firstLineIndentChars": 2 },
    "numbered_point": { "font": "仿宋_GB2312", "sizePt": 16, "bold": false, "align": "justify", "firstLineIndentChars": 2 }
  },
  "headingStyles": {
    "h1": { "font": "黑体", "sizePt": 16, "bold": false, "outlineLvl": 0, "firstLineIndentChars": 0, "align": "center", "spaceBeforeLines": 1.0, "spaceAfterLines": 0.0 },
    "h2": { "font": "楷体_GB2312", "sizePt": 16, "bold": false, "outlineLvl": 1, "firstLineIndentChars": 0, "align": "center", "spaceBeforeLines": 0.5, "spaceAfterLines": 0.5 },
    "h3": { "font": "楷体_GB2312", "sizePt": 16, "bold": false, "outlineLvl": null, "firstLineIndentChars": 2, "align": "justify" },
    "h4": { "font": "仿宋_GB2312", "sizePt": 16, "bold": false, "outlineLvl": null, "firstLineIndentChars": 2, "align": "justify" }
  },
  "headerBlockDefaultEnabled": false,
  "footerStampDefaultEnabled": false,
  "landscapePageNumberMode": "gbt_rotated_90_margin",
  "pageNumber": { "font": "宋体", "sizePt": 14, "format": "— {n} —", "mirrorOddEvenOuter": true }
}
```
直接粘贴导入端文即可生效。"#;

    let import_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 101,
            "method": "profile.import",
            "params": { "content": ai_reply }
        })],
    );
    assert!(import_res[0].error.is_none(), "{:?}", import_res[0].error);
    let imported = &import_res[0].result.as_ref().unwrap()["profile"];
    assert_eq!(imported["profileId"], "acme-regulation-2026");
    assert_eq!(imported["isBuiltin"], false);
    assert_eq!(imported["structureMode"], "regulation");
    assert!(profiles_dir.join("acme-regulation-2026.json").is_file());

    // 2. 不允许覆盖内置规范 ID
    let overwrite_builtin = ai_reply.replace("acme-regulation-2026", "gbt-9704-2012");
    let err_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 102,
            "method": "profile.import",
            "params": { "content": overwrite_builtin }
        })],
    );
    assert!(err_res[0].error.is_some());

    // 3. 模拟重启进程：重新构造 DaemonServer，自动从目录恢复自定义规范
    let restarted = DaemonServer::with_profiles_dir(
        FallbackPlatformWorker,
        Some(profiles_dir.clone()),
    );
    let list_res = send_ndjson(
        &restarted,
        &[json!({
            "jsonrpc": "2.0",
            "id": 103,
            "method": "profile.list",
            "params": {}
        })],
    );
    let presets = list_res[0].result.as_ref().unwrap()["presets"]
        .as_array()
        .unwrap();
    assert!(presets.iter().any(|p| p["profileId"] == "acme-regulation-2026"
        && p["isBuiltin"] == false
        && p["structureMode"] == "regulation"));

    // 4. 使用自定义制度体例规范直接导入正文并导出 DOCX，验证按制度体例识别且条号黑体
    let ingest_res = send_ndjson(
        &restarted,
        &[json!({
            "jsonrpc": "2.0",
            "id": 104,
            "method": "doc.ingest",
            "params": {
                "sourceType": "clipboard",
                "text": "博云设备运维管理办法\n第一章　总　则\n第一条　为保障公司信息系统安全运行，制定本办法。",
                "profileId": "acme-regulation-2026"
            }
        })],
    );
    assert!(ingest_res[0].error.is_none(), "{:?}", ingest_res[0].error);
    let ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir["bodyBlocks"][1]["role"], "h1");
    assert_eq!(ir["bodyBlocks"][2]["role"], "numbered_point");

    let out_docx = dir.join("acme-out.docx");
    let export_res = send_ndjson(
        &restarted,
        &[json!({
            "jsonrpc": "2.0",
            "id": 105,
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
    assert!(doc_xml.contains(r#"w:eastAsia="黑体" w:cs="Times New Roman"/><w:color w:val="000000"/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr><w:t xml:space="preserve">第一条</w:t>"#));

    // 5. 内置规范不可删除；自定义规范可删除且磁盘文件同步清除
    let del_builtin = send_ndjson(
        &restarted,
        &[json!({
            "jsonrpc": "2.0",
            "id": 106,
            "method": "profile.delete",
            "params": { "profileId": "gbt-9704-2012" }
        })],
    );
    assert!(del_builtin[0].error.is_some());

    let del_custom = send_ndjson(
        &restarted,
        &[json!({
            "jsonrpc": "2.0",
            "id": 107,
            "method": "profile.delete",
            "params": { "profileId": "acme-regulation-2026" }
        })],
    );
    assert!(del_custom[0].error.is_none(), "{:?}", del_custom[0].error);
    assert_eq!(del_custom[0].result.as_ref().unwrap()["deleted"], true);
    assert!(!profiles_dir.join("acme-regulation-2026.json").exists());

    let _ = std::fs::remove_dir_all(&dir);
}
