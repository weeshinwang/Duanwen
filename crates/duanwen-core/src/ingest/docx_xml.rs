use crate::ingest::IngestError;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelEntry {
    pub id: String,
    pub rel_type: String,
    pub target: String,
    pub target_mode: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RawBodyElement {
    pub local_name: String,
    pub full_name: String,
    pub raw_xml: String,
}

pub fn local_name(full: &[u8]) -> &[u8] {
    match full.iter().rposition(|&b| b == b':') {
        Some(pos) => &full[pos + 1..],
        None => full,
    }
}

pub fn parse_relationships(rels_xml: &str) -> Result<HashMap<String, RelEntry>, IngestError> {
    let mut reader = Reader::from_str(rels_xml);
    let mut map = HashMap::new();
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if local_name(e.name().as_ref()) == b"Relationship" {
                    let mut id = String::new();
                    let mut rel_type = String::new();
                    let mut target = String::new();
                    let mut target_mode = None;
                    for attr in e.attributes().flatten() {
                        let val = String::from_utf8_lossy(&attr.value).into_owned();
                        match attr.key.as_ref() {
                            b"Id" => id = val,
                            b"Type" => rel_type = val,
                            b"Target" => target = val,
                            b"TargetMode" => target_mode = Some(val),
                            _ => {}
                        }
                    }
                    if !id.is_empty() {
                        map.insert(
                            id.clone(),
                            RelEntry {
                                id,
                                rel_type,
                                target,
                                target_mode,
                            },
                        );
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::Parse(format!("关系表解析失败：{e}"))),
            _ => {}
        }
    }
    Ok(map)
}

/// 按精确字节切片提取 <w:body> 下所有直接子元素（跳过 <w:sectPr>）
pub fn extract_body_elements(doc_xml: &str) -> Result<Vec<RawBodyElement>, IngestError> {
    let mut reader = Reader::from_str(doc_xml);
    reader.config_mut().trim_text(false);
    let bytes = doc_xml.as_bytes();

    let mut elements = Vec::new();
    let mut in_body = false;
    let mut depth: usize = 0;
    let mut cur_start: usize = 0;
    let mut cur_local = String::new();
    let mut cur_full = String::new();

    loop {
        let pos_before = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let full = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let loc = String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned();
                if !in_body {
                    if loc == "body" {
                        in_body = true;
                        depth = 0;
                    }
                    continue;
                }
                if depth == 0 {
                    cur_start = pos_before;
                    cur_local = loc;
                    cur_full = full;
                }
                depth += 1;
            }
            Ok(Event::Empty(e)) => {
                if in_body && depth == 0 {
                    let full = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    let loc = String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned();
                    if loc != "sectPr" {
                        let pos_after = reader.buffer_position() as usize;
                        let raw_xml = String::from_utf8_lossy(&bytes[pos_before..pos_after]).into_owned();
                        elements.push(RawBodyElement {
                            local_name: loc,
                            full_name: full,
                            raw_xml,
                        });
                    }
                }
            }
            Ok(Event::End(e)) => {
                if !in_body {
                    continue;
                }
                let loc = String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned();
                if depth == 0 && loc == "body" {
                    break;
                }
                if depth > 0 {
                    depth -= 1;
                    if depth == 0 && cur_local != "sectPr" {
                        let pos_after = reader.buffer_position() as usize;
                        let raw_xml = String::from_utf8_lossy(&bytes[cur_start..pos_after]).into_owned();
                        elements.push(RawBodyElement {
                            local_name: std::mem::take(&mut cur_local),
                            full_name: std::mem::take(&mut cur_full),
                            raw_xml,
                        });
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::Parse(format!("document.xml 解析失败：{e}"))),
            _ => {}
        }
    }

    Ok(elements)
}

pub fn collect_xml_rids(xml: &str) -> Result<Vec<String>, IngestError> {
    let mut reader = Reader::from_str(xml);
    let mut rids = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    if key == b"r:id" || key == b"r:embed" || key == b"r:link" {
                        let val = String::from_utf8_lossy(&attr.value).into_owned();
                        if !rids.contains(&val) {
                            rids.push(val);
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(IngestError::Parse(e.to_string())),
            _ => {}
        }
    }
    Ok(rids)
}

#[derive(Debug, Default)]
pub struct NumberingResolver {
    num_to_abstract: HashMap<String, String>,
    levels: HashMap<(String, String), (String, String, u32)>,
    counters: HashMap<(String, String), u32>,
}

impl NumberingResolver {
    pub fn from_xml(xml: &str) -> Self {
        let mut res = Self::default();
        let mut reader = Reader::from_str(xml);
        let mut cur_abstract: Option<String> = None;
        let mut cur_ilvl: Option<String> = None;
        let mut cur_num: Option<String> = None;
        let mut cur_fmt = "decimal".to_string();
        let mut cur_text = "%1.".to_string();
        let mut cur_start: u32 = 1;

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                    let name = e.name();
                    let loc = local_name(name.as_ref());
                    match loc {
                        b"abstractNum" => {
                            cur_abstract = get_attr(&e, b"w:abstractNumId");
                        }
                        b"lvl" => {
                            cur_ilvl = get_attr(&e, b"w:ilvl");
                            cur_fmt = "decimal".to_string();
                            cur_text = "%1.".to_string();
                            cur_start = 1;
                        }
                        b"start" => {
                            if let Some(v) = get_attr(&e, b"w:val").and_then(|s| s.parse().ok()) {
                                cur_start = v;
                            }
                        }
                        b"numFmt" => {
                            if let Some(v) = get_attr(&e, b"w:val") {
                                cur_fmt = v;
                            }
                        }
                        b"lvlText" => {
                            if let Some(v) = get_attr(&e, b"w:val") {
                                cur_text = v;
                            }
                        }
                        b"num" => {
                            cur_num = get_attr(&e, b"w:numId");
                        }
                        b"abstractNumId" => {
                            if let (Some(n), Some(a)) = (cur_num.as_ref(), get_attr(&e, b"w:val")) {
                                res.num_to_abstract.insert(n.clone(), a);
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(e)) => {
                    let name = e.name();
                    let loc = local_name(name.as_ref());
                    if loc == b"lvl" {
                        if let (Some(a), Some(il)) = (cur_abstract.clone(), cur_ilvl.take()) {
                            res.levels.insert((a, il), (cur_fmt.clone(), cur_text.clone(), cur_start));
                        }
                    } else if loc == b"abstractNum" {
                        cur_abstract = None;
                    } else if loc == b"num" {
                        cur_num = None;
                    }
                }
                Ok(Event::Eof) => break,
                _ => {}
            }
        }
        res
    }

    pub fn next_marker(&mut self, num_id: &str, ilvl: &str) -> (String, u32) {
        let abs = self
            .num_to_abstract
            .get(num_id)
            .cloned()
            .unwrap_or_else(|| num_id.to_string());
        let (fmt, lvl_text, start) = self
            .levels
            .get(&(abs, ilvl.to_string()))
            .cloned()
            .unwrap_or_else(|| ("decimal".to_string(), "%1.".to_string(), 1));

        let key = (num_id.to_string(), ilvl.to_string());
        let seq = match self.counters.get_mut(&key) {
            Some(c) => {
                *c += 1;
                *c
            }
            None => {
                self.counters.insert(key, start);
                start
            }
        };

        let formatted_num = match fmt.as_str() {
            "chineseCounting" | "chineseCountingThousand" | "ideographTraditional" => {
                to_cn_numeral(seq)
            }
            _ => seq.to_string(),
        };
        let level_idx = ilvl.parse::<u32>().unwrap_or(0) + 1;
        let placeholder = format!("%{level_idx}");
        let marker = if lvl_text.contains(&placeholder) {
            lvl_text.replace(&placeholder, &formatted_num)
        } else {
            lvl_text.replace("%1", &formatted_num)
        };
        (marker, seq)
    }
}

pub fn get_attr(e: &quick_xml::events::BytesStart<'_>, key: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.as_ref() == key {
            return Some(String::from_utf8_lossy(&attr.value).into_owned());
        }
    }
    None
}

fn to_cn_numeral(n: u32) -> String {
    match n {
        1 => "一".into(),
        2 => "二".into(),
        3 => "三".into(),
        4 => "四".into(),
        5 => "五".into(),
        6 => "六".into(),
        7 => "七".into(),
        8 => "八".into(),
        9 => "九".into(),
        10 => "十".into(),
        _ => n.to_string(),
    }
}
