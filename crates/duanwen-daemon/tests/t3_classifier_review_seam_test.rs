use duanwen_core::platform::FallbackPlatformWorker;
use duanwen_daemon::{DaemonServer, JsonRpcResponse};
use serde_json::{json, Value};
use std::io::Cursor;
use std::path::PathBuf;
use uuid::Uuid;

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
    let d = std::env::temp_dir().join(format!("duanwen_t3_{tag}_{}", Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn classifier_recognizes_all_19_roles_without_mutating_text() {
    let server = DaemonServer::new(FallbackPlatformWorker);
    let doc = "\
内部报告
关于全面推进数字化转型的实施意见
——2026年度工作要点
信息化建设办公室
2026年12月24日
各部门、各车间：
一、总体要求
（一）核心原则
1. 压实责任
（1）建立例会制度
一是强化全员培训，确保制度落地。
— 每周汇总一次推进台账。
本报告依据公司年度经营目标编制，覆盖生产与运营全流程。
图1 系统整体架构示意图
表1 关键里程碑计划表
附件：1. 数字化改造清单
安全生产委员会
2026年12月24日
（此件公开发布）
";

    let res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "doc.ingest",
            "params": { "sourceType": "clipboard", "text": doc }
        })],
    );
    assert!(res[0].error.is_none());
    let blocks = res[0].result.as_ref().unwrap()["ir"]["bodyBlocks"]
        .as_array()
        .unwrap();

    let roles: Vec<&str> = blocks
        .iter()
        .map(|b| b["role"].as_str().unwrap())
        .collect();
    assert_eq!(
        roles,
        vec![
            "doc_type",
            "main_title",
            "subtitle",
            "author_org",
            "doc_date_header",
            "addressee",
            "h1",
            "h2",
            "h3",
            "h4",
            "numbered_point",
            "dash_point",
            "body",
            "figure_caption",
            "table_caption",
            "attachment_list",
            "signature_org",
            "signature_date",
            "postscript",
        ]
    );
}

#[test]
fn diagnostics_and_all_6_review_fixes_are_strictly_readonly_until_opt_in_accept() {
    let dir = temp_dir("opt_in");
    let out_before = dir.join("before_accept.docx");
    let out_after = dir.join("after_accept.docx");
    let server = DaemonServer::new(FallbackPlatformWorker);

    let doc = "\
关于开展专项治理的通知。
（一）跳过一级标题触发层级跳跃
一、工作要求。各部门应严格执行中办发[2026]12号文件(试行)规定。
一、重复一级标题
三、跳号一级标题
本段文字因为手动敲了硬回车在句子中间被截断
继续承接上一行的剩余内容并在此结束。
";

    let ingest_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "doc.ingest",
            "params": { "sourceType": "clipboard", "text": doc }
        })],
    );
    let ir = ingest_res[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir["userExplicitEditsCount"], 0);

    // Original text must remain 100% unmutated!
    assert_eq!(ir["bodyBlocks"][0]["content"], "关于开展专项治理的通知。");
    assert_eq!(
        ir["bodyBlocks"][2]["content"],
        "一、工作要求。各部门应严格执行中办发[2026]12号文件(试行)规定。"
    );

    // Collect all diagnostics and reviewFix rule types
    let diag_codes: Vec<&str> = ir["bodyBlocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|b| b["diagnostics"].as_array().unwrap().iter())
        .map(|d| d["code"].as_str().unwrap())
        .collect();
    assert!(diag_codes.contains(&"HIERARCHY_JUMP"));
    assert!(diag_codes.contains(&"HEADING_BODY_MERGED"));
    assert!(diag_codes.contains(&"DUPLICATE_NUMBERING"));
    assert!(diag_codes.contains(&"SKIPPED_NUMBERING"));

    let fixes = ir["reviewFixes"].as_array().unwrap();
    let rule_types: Vec<&str> = fixes
        .iter()
        .map(|f| f["ruleType"].as_str().unwrap())
        .collect();
    assert!(rule_types.contains(&"doc_year_brackets"));
    assert!(rule_types.contains(&"halfwidth_to_fullwidth_parens"));
    assert!(rule_types.contains(&"split_heading_and_body"));
    assert!(rule_types.contains(&"renumber_sequence"));
    assert!(rule_types.contains(&"merge_hard_wrap_line"));
    for f in fixes {
        assert_eq!(f["status"], "pending");
    }

    // Export BEFORE accepting any fix -> must pass Stage 6.5 with 0 explicit edits
    let exp1 = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "doc.export",
            "params": { "ir": ir, "outputPath": out_before.to_string_lossy() }
        })],
    );
    assert!(exp1[0].error.is_none());

    // Explicitly accept doc_year_brackets fix & ignore another
    let year_fix_id = fixes
        .iter()
        .find(|f| f["ruleType"] == "doc_year_brackets")
        .unwrap()["fixId"]
        .as_str()
        .unwrap();
    let paren_fix_id = fixes
        .iter()
        .find(|f| f["ruleType"] == "halfwidth_to_fullwidth_parens")
        .unwrap()["fixId"]
        .as_str()
        .unwrap();

    let accepted = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "doc.apply_review_fix",
            "params": { "ir": ir, "fixId": year_fix_id, "action": "accept" }
        })],
    );
    assert!(accepted[0].error.is_none());
    let ir2 = accepted[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir2["userExplicitEditsCount"], 1);
    assert!(ir2["bodyBlocks"][2]["content"]
        .as_str()
        .unwrap()
        .contains("中办发〔2026〕12号"));

    let ignored = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "doc.apply_review_fix",
            "params": { "ir": ir2, "fixId": paren_fix_id, "action": "ignore" }
        })],
    );
    let ir3 = ignored[0].result.as_ref().unwrap()["ir"].clone();
    assert_eq!(ir3["userExplicitEditsCount"], 1);
    assert!(ir3["bodyBlocks"][2]["content"]
        .as_str()
        .unwrap()
        .contains("(试行)"));

    // Export AFTER explicit accept -> Stage 6.5 recognizes explicit edit and passes!
    let exp2 = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 14,
            "method": "doc.export",
            "params": { "ir": ir3, "outputPath": out_after.to_string_lossy() }
        })],
    );
    assert!(exp2[0].error.is_none(), "export after opt-in failed: {:?}", exp2[0].error);
    assert!(out_after.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn batch_accept_review_fixes_handles_same_block_chained_fixes_and_exports() {
    let dir = std::env::temp_dir().join(format!(
        "duanwen_batch_review_{}",
        uuid::Uuid::new_v4()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let out_docx = dir.join("batch_after.docx");

    let server = DaemonServer::new(FallbackPlatformWorker);
    // 同一段落同时触发“半角括号转全角”与“移除标题末尾标点”，另有一段触发“发文字号六角括号”
    let raw = "\
关于开展年度检查的通知
(一)各级标题格式要求。
请按中办发[2026]18号要求落实。";

    let res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 31,
            "method": "doc.ingest",
            "params": { "sourceType": "clipboard", "text": raw }
        })],
    );
    assert!(res[0].error.is_none());
    let ir = res[0].result.as_ref().unwrap()["ir"].clone();
    let fix_ids: Vec<String> = ir["reviewFixes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| {
            matches!(
                f["ruleType"].as_str(),
                Some("halfwidth_to_fullwidth_parens" | "strip_heading_trailing_punct" | "doc_year_brackets")
            )
        })
        .map(|f| f["fixId"].as_str().unwrap().to_string())
        .collect();
    assert!(fix_ids.len() >= 3, "expected at least 3 punctuation fixes, got {:?}", fix_ids);

    let batch_res = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 32,
            "method": "doc.apply_review_fixes_batch",
            "params": {
                "ir": ir,
                "fixIds": fix_ids,
                "action": "accept"
            }
        })],
    );
    assert!(batch_res[0].error.is_none(), "{:?}", batch_res[0].error);
    let payload = batch_res[0].result.as_ref().unwrap();
    assert_eq!(payload["appliedCount"].as_u64().unwrap(), fix_ids.len() as u64);
    let updated_ir = &payload["ir"];
    assert_eq!(updated_ir["bodyBlocks"][1]["content"], "（一）各级标题格式要求");
    assert_eq!(updated_ir["bodyBlocks"][2]["content"], "请按中办发〔2026〕18号要求落实。");

    let exp = send_ndjson(
        &server,
        &[json!({
            "jsonrpc": "2.0",
            "id": 33,
            "method": "doc.export",
            "params": { "ir": updated_ir, "outputPath": out_docx.to_string_lossy() }
        })],
    );
    assert!(exp[0].error.is_none(), "batch export failed: {:?}", exp[0].error);
    assert!(out_docx.exists());

    let _ = std::fs::remove_dir_all(&dir);
}
