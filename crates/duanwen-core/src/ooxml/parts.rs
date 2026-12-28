use crate::ooxml::elements::ExtraRel;
use crate::profile::RegulationProfile;

pub fn content_types_xml(
    extra_extensions: &[String],
    include_numbering: bool,
    extra_footer_parts: &[String],
) -> String {
    let mut defaults = String::from(
        r#"  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>"#,
    );
    for ext in extra_extensions {
        if ext == "rels" || ext == "xml" {
            continue;
        }
        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "emf" => "image/x-emf",
            "wmf" => "image/x-wmf",
            _ => "application/octet-stream",
        };
        defaults.push_str(&format!(
            "\n  <Default Extension=\"{ext}\" ContentType=\"{mime}\"/>"
        ));
    }
    let num_override = if include_numbering {
        "\n  <Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>"
    } else {
        ""
    };

    let mut extra_overrides = String::new();
    for part in extra_footer_parts {
        extra_overrides.push_str(&format!(
            "\n  <Override PartName=\"/{part}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>"
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
{defaults}
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>
  <Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>
  <Override PartName="/word/footer2.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>{num_override}{extra_overrides}
</Types>"#
    )
}

pub fn root_rels_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#
        .to_string()
}

pub fn document_rels_xml(extra_rels: &[ExtraRel], include_numbering: bool) -> String {
    let mut rows = String::from(
        r#"  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer2.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
    );
    if include_numbering {
        rows.push_str(
            "\n  <Relationship Id=\"rId5\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>",
        );
    }
    for rel in extra_rels {
        let mode_attr = rel
            .target_mode
            .as_deref()
            .map(|m| format!(r#" TargetMode="{m}""#))
            .unwrap_or_default();
        rows.push_str(&format!(
            "\n  <Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"{}/>",
            rel.id, rel.rel_type, rel.target, mode_attr
        ));
    }

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
{rows}
</Relationships>"#
    )
}

pub fn numbering_xml(section_count: u32) -> String {
    let mut nums = String::new();
    for i in 1..=section_count.max(1) {
        nums.push_str(&format!(
            "  <w:num w:numId=\"{i}\"><w:abstractNumId w:val=\"1\"/></w:num>\n"
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="chineseCounting"/><w:lvlText w:val="%1、"/></w:lvl>
    <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="chineseCounting"/><w:lvlText w:val="（%2）"/></w:lvl>
    <w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%3."/></w:lvl>
    <w:lvl w:ilvl="3"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="（%4）"/></w:lvl>
  </w:abstractNum>
{nums}</w:numbering>"#
    )
}

pub fn styles_xml(profile: &RegulationProfile) -> String {
    let body_font = profile
        .typography
        .get("body")
        .map(|t| t.font.as_str())
        .unwrap_or("仿宋_GB2312");
    let latin_font = &profile.latin_font;
    let line_twips = (profile.page.line_spacing_pt * 20.0).round() as u32;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:rFonts w:ascii="{latin_font}" w:hAnsi="{latin_font}" w:eastAsia="{body_font}" w:cs="{latin_font}"/>
        <w:sz w:val="32"/>
        <w:szCs w:val="32"/>
      </w:rPr>
    </w:rPrDefault>
    <w:pPrDefault>
      <w:pPr>
        <w:spacing w:before="0" w:after="0" w:line="{line_twips}" w:lineRule="exact"/>
      </w:pPr>
    </w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
  </w:style>
</w:styles>"#
    )
}

pub fn settings_xml(profile: &RegulationProfile) -> String {
    let even_odd = if profile.page_number.mirror_odd_even_outer {
        "<w:evenAndOddHeaders/>"
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  {even_odd}
  <w:defaultTabStop w:val="420"/>
</w:settings>"#
    )
}

pub fn page_number_footer_xml(profile: &RegulationProfile, align: &str) -> String {
    let pn = &profile.page_number;
    let half_pt = (pn.size_pt * 2.0).round() as u32;
    let (prefix, suffix) = pn.format.split_once("{n}").unwrap_or(("—", "—"));
    // GB/T 9704-2012 & 制度编写规范：单页居右空一字、双页居左空一字
    let ind_xml = match align {
        "right" => "\n      <w:ind w:rightChars=\"100\"/>",
        "left" => "\n      <w:ind w:leftChars=\"100\"/>",
        _ => "",
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p>
    <w:pPr>
      <w:jc w:val="{align}"/>{ind_xml}
    </w:pPr>
    <w:r>
      <w:rPr>
        <w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{font}" w:cs="{latin}"/>
        <w:color w:val="000000"/>
        <w:sz w:val="{half_pt}"/>
        <w:szCs w:val="{half_pt}"/>
      </w:rPr>
      <w:t xml:space="preserve">{prefix}</w:t>
    </w:r>
    <w:r>
      <w:fldChar w:fldCharType="begin"/>
    </w:r>
    <w:r>
      <w:instrText xml:space="preserve"> PAGE </w:instrText>
    </w:r>
    <w:r>
      <w:fldChar w:fldCharType="separate"/>
    </w:r>
    <w:r>
      <w:rPr>
        <w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{font}" w:cs="{latin}"/>
        <w:color w:val="000000"/>
        <w:sz w:val="{half_pt}"/>
        <w:szCs w:val="{half_pt}"/>
      </w:rPr>
      <w:t>1</w:t>
    </w:r>
    <w:r>
      <w:fldChar w:fldCharType="end"/>
    </w:r>
    <w:r>
      <w:rPr>
        <w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{font}" w:cs="{latin}"/>
        <w:color w:val="000000"/>
        <w:sz w:val="{half_pt}"/>
        <w:szCs w:val="{half_pt}"/>
      </w:rPr>
      <w:t xml:space="preserve">{suffix}</w:t>
    </w:r>
  </w:p>
</w:ftr>"#,
        latin = profile.latin_font,
        font = pn.font,
    )
}

/// GB/T 9704-2012 横向页面侧边旋转 90° 独立页码框（单双面镜像，独立分节不继承纵向页脚）
pub fn rotated_90_landscape_footer_xml(profile: &RegulationProfile, is_even: bool) -> String {
    let pn = &profile.page_number;
    let half_pt = (pn.size_pt * 2.0).round() as u32;
    let (prefix, suffix) = pn.format.split_once("{n}").unwrap_or(("—", "—"));
    // 奇数页置于左侧外沿（装订后居下外侧），偶数页置于右侧外沿镜像；rot="5400000" 表示顺时针 90°
    let align_h = if is_even { "right" } else { "left" };
    let rot_deg_60000 = if is_even { "16200000" } else { "5400000" };
    let doc_pr_id = if is_even { 902 } else { 901 };

    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
  <w:p>
    <w:r>
      <w:drawing>
        <wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="251658240" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">
          <wp:simplePos x="0" y="0"/>
          <wp:positionH relativeFrom="page"><wp:align>{align_h}</wp:align></wp:positionH>
          <wp:positionV relativeFrom="page"><wp:align>bottom</wp:align></wp:positionV>
          <wp:extent cx="914400" cy="365760"/>
          <wp:wrapNone/>
          <wp:docPr id="{doc_pr_id}" name="LandscapeRotatedPageNumber"/>
          <a:graphic>
            <a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
              <wps:wsp>
                <wps:cNvSpPr txBox="1"/>
                <wps:spPr>
                  <a:xfrm rot="{rot_deg_60000}"><a:off x="0" y="0"/><a:ext cx="914400" cy="365760"/></a:xfrm>
                  <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
                  <a:noFill/>
                  <a:ln><a:noFill/></a:ln>
                </wps:spPr>
                <wps:txbx>
                  <w:txbxContent>
                    <w:p>
                      <w:pPr><w:jc w:val="center"/></w:pPr>
                      <w:r>
                        <w:rPr>
                          <w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{font}" w:cs="{latin}"/>
                          <w:sz w:val="{half_pt}"/>
                          <w:szCs w:val="{half_pt}"/>
                        </w:rPr>
                        <w:t xml:space="preserve">{prefix}</w:t>
                      </w:r>
                      <w:r><w:fldChar w:fldCharType="begin"/></w:r>
                      <w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r>
                      <w:r><w:fldChar w:fldCharType="separate"/></w:r>
                      <w:r>
                        <w:rPr>
                          <w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{font}" w:cs="{latin}"/>
                          <w:sz w:val="{half_pt}"/>
                          <w:szCs w:val="{half_pt}"/>
                        </w:rPr>
                        <w:t>1</w:t>
                      </w:r>
                      <w:r><w:fldChar w:fldCharType="end"/></w:r>
                      <w:r>
                        <w:rPr>
                          <w:rFonts w:ascii="{latin}" w:hAnsi="{latin}" w:eastAsia="{font}" w:cs="{latin}"/>
                          <w:sz w:val="{half_pt}"/>
                          <w:szCs w:val="{half_pt}"/>
                        </w:rPr>
                        <w:t xml:space="preserve">{suffix}</w:t>
                      </w:r>
                    </w:p>
                  </w:txbxContent>
                </wps:txbx>
                <wps:bodyPr lIns="0" tIns="0" rIns="0" bIns="0"/>
              </wps:wsp>
            </a:graphicData>
          </a:graphic>
        </wp:anchor>
      </w:drawing>
    </w:r>
  </w:p>
</w:ftr>"#,
        latin = profile.latin_font,
        font = pn.font,
    )
}
