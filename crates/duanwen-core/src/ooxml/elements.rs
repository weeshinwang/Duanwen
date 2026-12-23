use crate::ingest::docx::PassthroughRelMeta;
use crate::ir::{
    EmbeddedFormulaBlock, EmbeddedImageBlock, EmbeddedTableBlock, InlineSpan, InlineSpanKind,
    RawPassthroughBlock,
};
use crate::ooxml::ExportError;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use quick_xml::Reader;
use quick_xml::Writer;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;

const MAX_TEXT_WIDTH_EMU: u64 = 5_616_000; // 15.6 cm * 360000 EMU/cm
const MAX_TEXT_WIDTH_DXA: &str = "8844"; // 15.6 cm * 566.929 dxa/cm

#[derive(Debug, Clone)]
pub struct ExtraRel {
    pub id: String,
    pub rel_type: String,
    pub target: String,
    pub target_mode: Option<String>,
}

#[derive(Debug, Default)]
pub struct PackageResources {
    next_rid: u32,
    next_img_id: u32,
    pub extra_rels: Vec<ExtraRel>,
    pub extra_files: Vec<(String, Vec<u8>)>,
    pub extensions: Vec<String>,
}

impl PackageResources {
    pub fn new(start_rid: u32) -> Self {
        Self {
            next_rid: start_rid,
            next_img_id: 1,
            extra_rels: Vec::new(),
            extra_files: Vec::new(),
            extensions: Vec::new(),
        }
    }

    pub fn alloc_rid(&mut self) -> String {
        let id = format!("rId{}", self.next_rid);
        self.next_rid += 1;
        id
    }

    pub fn alloc_img_id(&mut self) -> u32 {
        let id = self.next_img_id;
        self.next_img_id += 1;
        id
    }

    pub fn register_extension(&mut self, ext: &str) {
        let lower = ext.to_ascii_lowercase();
        if !lower.is_empty() && !self.extensions.contains(&lower) {
            self.extensions.push(lower);
        }
    }
}

#[derive(Debug, Clone)]
pub struct StyledRunSlice {
    pub text: String,
    pub bold: bool,
    pub vert_align: Option<&'static str>,
}

/// 将段落文本按受限语义 Span 切分为保序、零字符丢失的 Run 片段
pub fn split_text_by_spans(
    content: &str,
    spans: &[InlineSpan],
    base_bold: bool,
) -> Vec<StyledRunSlice> {
    let chars: Vec<char> = content.chars().collect();
    let len = chars.len();
    if len == 0 {
        return vec![StyledRunSlice {
            text: String::new(),
            bold: base_bold,
            vert_align: None,
        }];
    }
    if spans.is_empty() {
        return vec![StyledRunSlice {
            text: content.to_string(),
            bold: base_bold,
            vert_align: None,
        }];
    }

    let mut boundaries = vec![0usize, len];
    for sp in spans {
        let s = sp.start.min(len);
        let e = sp.end.min(len);
        if s < e {
            boundaries.push(s);
            boundaries.push(e);
        }
    }
    boundaries.sort_unstable();
    boundaries.dedup();

    let mut slices = Vec::new();
    for pair in boundaries.windows(2) {
        let (s, e) = (pair[0], pair[1]);
        if s >= e {
            continue;
        }
        let mut bold = base_bold;
        let mut vert_align = None;
        for sp in spans {
            if sp.start <= s && e <= sp.end {
                match sp.kind {
                    InlineSpanKind::LeadBold | InlineSpanKind::InlineBold => bold = true,
                    InlineSpanKind::Sup => vert_align = Some("superscript"),
                    InlineSpanKind::Sub => vert_align = Some("subscript"),
                }
            }
        }
        let text: String = chars[s..e].iter().collect();
        slices.push(StyledRunSlice {
            text,
            bold,
            vert_align,
        });
    }
    slices
}

/// 安全规范化内嵌表格 XML：限制 15.6cm 版心居中，首行加 w:tblHeader，每行加 w:cantSplit；绝不改动单元格文本
pub fn render_embedded_table(
    block: &EmbeddedTableBlock,
    session_dir: Option<&Path>,
) -> Result<String, ExportError> {
    let base = session_dir.ok_or_else(|| ExportError::PassthroughFailure {
        block_id: block.id.clone(),
        reason: "缺少会话目录，无法读取内嵌表格片段".to_string(),
    })?;
    let raw_xml = std::fs::read_to_string(base.join(&block.fragment_path)).map_err(|e| {
        ExportError::PassthroughFailure {
            block_id: block.id.clone(),
            reason: format!("读取表格片段 {} 失败：{e}", block.fragment_path),
        }
    })?;

    if !block.normalize_style {
        return Ok(raw_xml);
    }

    normalize_table_xml(&raw_xml)
}

fn normalize_table_xml(xml: &str) -> Result<String, ExportError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    let mut tbl_depth: usize = 0;
    let mut top_row_idx: usize = 0;
    let mut saw_tbl_pr = false;
    let mut in_top_tbl_pr = false;
    let mut saw_tbl_w = false;
    let mut saw_tbl_jc = false;
    let mut in_top_tr = false;
    let mut saw_tr_pr = false;
    let mut in_top_tr_pr = false;
    let mut saw_cant_split = false;
    let mut saw_tbl_header = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                if loc == b"tbl" {
                    tbl_depth += 1;
                    if tbl_depth == 1 {
                        saw_tbl_pr = false;
                        top_row_idx = 0;
                    }
                    writer.write_event(Event::Start(e)).map_err(xml_err)?;
                } else if tbl_depth == 1 && loc == b"tblPr" {
                    saw_tbl_pr = true;
                    in_top_tbl_pr = true;
                    saw_tbl_w = false;
                    saw_tbl_jc = false;
                    writer.write_event(Event::Start(e)).map_err(xml_err)?;
                } else if tbl_depth == 1 && loc == b"tr" {
                    if !saw_tbl_pr {
                        write_default_tbl_pr(&mut writer)?;
                        saw_tbl_pr = true;
                    }
                    top_row_idx += 1;
                    in_top_tr = true;
                    saw_tr_pr = false;
                    writer.write_event(Event::Start(e)).map_err(xml_err)?;
                } else if tbl_depth == 1 && in_top_tr && loc == b"trPr" {
                    saw_tr_pr = true;
                    in_top_tr_pr = true;
                    saw_cant_split = false;
                    saw_tbl_header = false;
                    writer.write_event(Event::Start(e)).map_err(xml_err)?;
                } else if tbl_depth == 1 && in_top_tr && loc == b"tc" {
                    if !saw_tr_pr {
                        write_default_tr_pr(&mut writer, top_row_idx == 1)?;
                        saw_tr_pr = true;
                    }
                    writer.write_event(Event::Start(e)).map_err(xml_err)?;
                } else {
                    writer.write_event(Event::Start(e)).map_err(xml_err)?;
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                if in_top_tbl_pr && loc == b"tblW" {
                    saw_tbl_w = true;
                    let mut tbl_w = BytesStart::new("w:tblW");
                    tbl_w.push_attribute(("w:w", MAX_TEXT_WIDTH_DXA));
                    tbl_w.push_attribute(("w:type", "dxa"));
                    writer.write_event(Event::Empty(tbl_w)).map_err(xml_err)?;
                } else if in_top_tbl_pr && loc == b"jc" {
                    saw_tbl_jc = true;
                    let mut jc = BytesStart::new("w:jc");
                    jc.push_attribute(("w:val", "center"));
                    writer.write_event(Event::Empty(jc)).map_err(xml_err)?;
                } else if in_top_tr_pr && loc == b"cantSplit" {
                    saw_cant_split = true;
                    writer.write_event(Event::Empty(e)).map_err(xml_err)?;
                } else if in_top_tr_pr && loc == b"tblHeader" {
                    saw_tbl_header = true;
                    writer.write_event(Event::Empty(e)).map_err(xml_err)?;
                } else {
                    writer.write_event(Event::Empty(e)).map_err(xml_err)?;
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                let loc = local_name(name.as_ref());
                if tbl_depth == 1 && in_top_tbl_pr && loc == b"tblPr" {
                    if !saw_tbl_w {
                        let mut tbl_w = BytesStart::new("w:tblW");
                        tbl_w.push_attribute(("w:w", MAX_TEXT_WIDTH_DXA));
                        tbl_w.push_attribute(("w:type", "dxa"));
                        writer.write_event(Event::Empty(tbl_w)).map_err(xml_err)?;
                    }
                    if !saw_tbl_jc {
                        let mut jc = BytesStart::new("w:jc");
                        jc.push_attribute(("w:val", "center"));
                        writer.write_event(Event::Empty(jc)).map_err(xml_err)?;
                    }
                    in_top_tbl_pr = false;
                    writer.write_event(Event::End(e)).map_err(xml_err)?;
                } else if tbl_depth == 1 && in_top_tr_pr && loc == b"trPr" {
                    if !saw_cant_split {
                        writer
                            .write_event(Event::Empty(BytesStart::new("w:cantSplit")))
                            .map_err(xml_err)?;
                    }
                    if top_row_idx == 1 && !saw_tbl_header {
                        writer
                            .write_event(Event::Empty(BytesStart::new("w:tblHeader")))
                            .map_err(xml_err)?;
                    }
                    in_top_tr_pr = false;
                    writer.write_event(Event::End(e)).map_err(xml_err)?;
                } else if tbl_depth == 1 && loc == b"tr" {
                    in_top_tr = false;
                    writer.write_event(Event::End(e)).map_err(xml_err)?;
                } else if loc == b"tbl" {
                    tbl_depth = tbl_depth.saturating_sub(1);
                    writer.write_event(Event::End(e)).map_err(xml_err)?;
                } else {
                    writer.write_event(Event::End(e)).map_err(xml_err)?;
                }
            }
            Ok(Event::Eof) => break,
            Ok(other) => writer.write_event(other).map_err(xml_err)?,
            Err(e) => return Err(ExportError::Xml(e.to_string())),
        }
    }

    String::from_utf8(writer.into_inner().into_inner()).map_err(|e| ExportError::Xml(e.to_string()))
}

fn write_default_tbl_pr(writer: &mut Writer<Cursor<Vec<u8>>>) -> Result<(), ExportError> {
    writer
        .write_event(Event::Start(BytesStart::new("w:tblPr")))
        .map_err(xml_err)?;
    let mut tbl_w = BytesStart::new("w:tblW");
    tbl_w.push_attribute(("w:w", MAX_TEXT_WIDTH_DXA));
    tbl_w.push_attribute(("w:type", "dxa"));
    writer.write_event(Event::Empty(tbl_w)).map_err(xml_err)?;
    let mut jc = BytesStart::new("w:jc");
    jc.push_attribute(("w:val", "center"));
    writer.write_event(Event::Empty(jc)).map_err(xml_err)?;
    writer
        .write_event(Event::End(BytesEnd::new("w:tblPr")))
        .map_err(xml_err)?;
    Ok(())
}

fn write_default_tr_pr(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    is_header: bool,
) -> Result<(), ExportError> {
    writer
        .write_event(Event::Start(BytesStart::new("w:trPr")))
        .map_err(xml_err)?;
    writer
        .write_event(Event::Empty(BytesStart::new("w:cantSplit")))
        .map_err(xml_err)?;
    if is_header {
        writer
            .write_event(Event::Empty(BytesStart::new("w:tblHeader")))
            .map_err(xml_err)?;
    }
    writer
        .write_event(Event::End(BytesEnd::new("w:trPr")))
        .map_err(xml_err)?;
    Ok(())
}

pub fn render_embedded_image(
    block: &EmbeddedImageBlock,
    session_dir: Option<&Path>,
    resources: &mut PackageResources,
) -> Result<String, ExportError> {
    let base = session_dir.ok_or_else(|| ExportError::PassthroughFailure {
        block_id: block.id.clone(),
        reason: "缺少会话目录，无法读取内嵌插图".to_string(),
    })?;
    let bytes = std::fs::read(base.join(&block.asset_path)).map_err(|e| {
        ExportError::PassthroughFailure {
            block_id: block.id.clone(),
            reason: format!("读取插图 {} 失败：{e}", block.asset_path),
        }
    })?;

    let ext = Path::new(&block.asset_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png");
    resources.register_extension(ext);

    let img_idx = resources.next_img_id;
    resources.next_img_id += 1;
    let media_target = format!("media/image_{img_idx}.{ext}");
    let rid = resources.alloc_rid();

    resources.extra_files.push((format!("word/{media_target}"), bytes));
    resources.extra_rels.push(ExtraRel {
        id: rid.clone(),
        rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
            .to_string(),
        target: media_target,
        target_mode: None,
    });

    let mut cx = (block.width_px as u64) * 9525;
    let mut cy = (block.height_px as u64) * 9525;
    if block.fit_to_text_width && cx > MAX_TEXT_WIDTH_EMU {
        cy = (cy as u128 * MAX_TEXT_WIDTH_EMU as u128 / cx as u128) as u64;
        cx = MAX_TEXT_WIDTH_EMU;
    }

    let keep_next = if block.caption_block_id.is_some() {
        "<w:keepNext/>"
    } else {
        ""
    };

    Ok(format!(
        r#"<w:p><w:pPr><w:jc w:val="center"/>{keep_next}</w:pPr><w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{img_idx}" name="Picture {img_idx}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{img_idx}" name="image_{img_idx}.{ext}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#
    ))
}

pub fn render_embedded_formula(
    block: &EmbeddedFormulaBlock,
    session_dir: Option<&Path>,
) -> Result<String, ExportError> {
    let base = session_dir.ok_or_else(|| ExportError::PassthroughFailure {
        block_id: block.id.clone(),
        reason: "缺少会话目录，无法读取公式片段".to_string(),
    })?;
    let omml = std::fs::read_to_string(base.join(&block.fragment_path)).map_err(|e| {
        ExportError::PassthroughFailure {
            block_id: block.id.clone(),
            reason: format!("读取公式片段 {} 失败：{e}", block.fragment_path),
        }
    })?;
    Ok(format!(
        r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr>{omml}</w:p>"#
    ))
}

pub fn render_raw_passthrough(
    block: &RawPassthroughBlock,
    session_dir: Option<&Path>,
    resources: &mut PackageResources,
) -> Result<String, ExportError> {
    let base = session_dir.ok_or_else(|| ExportError::PassthroughFailure {
        block_id: block.id.clone(),
        reason: "缺少会话目录，无法读取透传节点片段".to_string(),
    })?;
    let frag_path = base.join(&block.fragment_path);
    let raw_xml = std::fs::read_to_string(&frag_path).map_err(|e| {
        ExportError::PassthroughFailure {
            block_id: block.id.clone(),
            reason: format!("读取透传片段 {} 失败：{e}", block.fragment_path),
        }
    })?;

    let rels_path = base.join(format!("fragments/raw_{}.rels.json", block.id));
    let rel_metas: Vec<PassthroughRelMeta> = if rels_path.exists() {
        let s = std::fs::read_to_string(&rels_path).map_err(|e| {
            ExportError::PassthroughFailure {
                block_id: block.id.clone(),
                reason: format!("读取透传关系表失败：{e}"),
            }
        })?;
        serde_json::from_str(&s).map_err(|e| ExportError::PassthroughFailure {
            block_id: block.id.clone(),
            reason: format!("解析透传关系表失败：{e}"),
        })?
    } else {
        Vec::new()
    };

    let mut rid_map: HashMap<String, String> = HashMap::new();
    for meta in rel_metas {
        let new_rid = resources.alloc_rid();
        let target = if let Some(asset_rel) = meta.session_asset_path {
            let bytes = std::fs::read(base.join(&asset_rel)).map_err(|e| {
                ExportError::PassthroughFailure {
                    block_id: block.id.clone(),
                    reason: format!("读取透传关联资产 {asset_rel} 失败：{e}"),
                }
            })?;
            let ext = Path::new(&meta.original_target)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            resources.register_extension(ext);
            let clean_target = meta.original_target.trim_start_matches('/');
            let zip_path = if clean_target.starts_with("word/") {
                clean_target.to_string()
            } else {
                format!("word/{clean_target}")
            };
            if !resources.extra_files.iter().any(|(p, _)| p == &zip_path) {
                resources.extra_files.push((zip_path, bytes));
            }
            meta.original_target
        } else {
            meta.original_target
        };

        resources.extra_rels.push(ExtraRel {
            id: new_rid.clone(),
            rel_type: meta.rel_type,
            target,
            target_mode: meta.target_mode,
        });
        rid_map.insert(meta.old_rid, new_rid);
    }

    remap_xml_rids(&raw_xml, &rid_map)
}

fn remap_xml_rids(xml: &str, rid_map: &HashMap<String, String>) -> Result<String, ExportError> {
    if rid_map.is_empty() {
        return Ok(xml.to_string());
    }
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Cursor::new(Vec::new()));

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let mut rebuilt = BytesStart::new(String::from_utf8_lossy(e.name().as_ref()).into_owned());
                for attr in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
                    let v = String::from_utf8_lossy(&attr.value).into_owned();
                    let mapped = if matches!(k.as_str(), "r:id" | "r:embed" | "r:link") {
                        rid_map.get(&v).cloned().unwrap_or(v)
                    } else {
                        v
                    };
                    rebuilt.push_attribute((k.as_str(), mapped.as_str()));
                }
                writer.write_event(Event::Start(rebuilt)).map_err(xml_err)?;
            }
            Ok(Event::Empty(e)) => {
                let mut rebuilt = BytesStart::new(String::from_utf8_lossy(e.name().as_ref()).into_owned());
                for attr in e.attributes().flatten() {
                    let k = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
                    let v = String::from_utf8_lossy(&attr.value).into_owned();
                    let mapped = if matches!(k.as_str(), "r:id" | "r:embed" | "r:link") {
                        rid_map.get(&v).cloned().unwrap_or(v)
                    } else {
                        v
                    };
                    rebuilt.push_attribute((k.as_str(), mapped.as_str()));
                }
                writer.write_event(Event::Empty(rebuilt)).map_err(xml_err)?;
            }
            Ok(Event::Eof) => break,
            Ok(other) => writer.write_event(other).map_err(xml_err)?,
            Err(e) => return Err(ExportError::Xml(e.to_string())),
        }
    }

    String::from_utf8(writer.into_inner().into_inner()).map_err(|e| ExportError::Xml(e.to_string()))
}

fn local_name(full: &[u8]) -> &[u8] {
    match full.iter().rposition(|&b| b == b':') {
        Some(pos) => &full[pos + 1..],
        None => full,
    }
}

fn xml_err<E: std::fmt::Display>(e: E) -> ExportError {
    ExportError::Xml(e.to_string())
}
