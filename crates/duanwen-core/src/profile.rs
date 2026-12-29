use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

const BUILTIN_PROFILES_JSON: &str = include_str!("../../../schemas/profiles.builtin.json");

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("内置规范预设解析失败：{0}")]
    ParseError(String),
    #[error("自定义规范预设校验失败：{0}")]
    ValidationError(String),
    #[error("读取规范文件失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("未找到规范预设：{0}")]
    NotFound(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltinProfiles {
    pub schema_version: String,
    pub presets: Vec<RegulationProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegulationProfile {
    pub profile_id: String,
    pub display_name: String,
    /// 体例模式：`"official"`（公文体例，默认）或 `"regulation"`（制度体例：章/节/条/款/项/目）
    #[serde(default)]
    pub structure_mode: Option<String>,
    pub page: PageProfile,
    pub required_fonts: Vec<String>,
    pub latin_font: String,
    pub typography: HashMap<String, TypographyRule>,
    pub heading_styles: HashMap<String, HeadingStyleRule>,
    pub header_block_default_enabled: bool,
    pub footer_stamp_default_enabled: bool,
    pub landscape_page_number_mode: String,
    pub page_number: PageNumberRule,
}

impl RegulationProfile {
    pub fn effective_structure_mode(&self) -> &str {
        match self.structure_mode.as_deref() {
            Some("regulation") => "regulation",
            Some("official") => "official",
            _ if self.profile_id == REGULATION_PROFILE_ID => "regulation",
            _ => "official",
        }
    }

    pub fn is_regulation_mode(&self) -> bool {
        self.effective_structure_mode() == "regulation"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageProfile {
    pub size: String,
    pub margins_cm: MarginsCm,
    pub footer_distance_cm: f64,
    pub layout_grid_mode: String,
    pub lines_per_page: Option<u32>,
    pub chars_per_line: Option<u32>,
    pub line_spacing_pt: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarginsCm {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypographyRule {
    pub font: String,
    pub size_pt: f64,
    pub bold: bool,
    pub align: String,
    pub first_line_indent_chars: u32,
}

pub const REGULATION_PROFILE_ID: &str = "regulation-writing-spec";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadingStyleRule {
    pub font: String,
    pub size_pt: f64,
    pub bold: bool,
    #[serde(default)]
    pub outline_lvl: Option<u8>,
    pub first_line_indent_chars: u32,
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub space_before_lines: Option<f64>,
    #[serde(default)]
    pub space_after_lines: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageNumberRule {
    pub font: String,
    pub size_pt: f64,
    pub format: String,
    pub mirror_odd_even_outer: bool,
}

pub fn load_builtin_profiles() -> Result<BuiltinProfiles, ProfileError> {
    serde_json::from_str(BUILTIN_PROFILES_JSON)
        .map_err(|e| ProfileError::ParseError(e.to_string()))
}

pub fn is_builtin_profile_id(profile_id: &str) -> bool {
    load_builtin_profiles()
        .map(|b| b.presets.iter().any(|p| p.profile_id == profile_id))
        .unwrap_or(false)
}

pub fn get_builtin_profile(profile_id: &str) -> Result<RegulationProfile, ProfileError> {
    let all = load_builtin_profiles()?;
    let target_id = if profile_id == "by-xz-41-a-2020" {
        "gbt-9704-2012"
    } else {
        profile_id
    };
    all.presets
        .into_iter()
        .find(|p| p.profile_id == target_id)
        .ok_or_else(|| ProfileError::NotFound(profile_id.to_string()))
}

pub fn validate_profile(profile: &RegulationProfile) -> Result<(), ProfileError> {
    let pid = profile.profile_id.trim();
    if pid.is_empty() {
        return Err(ProfileError::ValidationError("profileId 不能为空".into()));
    }
    if pid.contains('/') || pid.contains('\\') || pid.contains("..") {
        return Err(ProfileError::ValidationError(
            "profileId 仅允许字母、数字、短横线或下划线，不能包含路径字符".into(),
        ));
    }
    if profile.display_name.trim().is_empty() {
        return Err(ProfileError::ValidationError("displayName 不能为空".into()));
    }
    if let Some(ref mode) = profile.structure_mode {
        if !matches!(mode.as_str(), "official" | "regulation") {
            return Err(ProfileError::ValidationError(format!(
                "不支持的体例模式 structureMode：{mode}（仅支持 official 或 regulation）"
            )));
        }
    }
    if !matches!(
        profile.page.layout_grid_mode.as_str(),
        "fixedLineSpacing" | "strictDocGrid"
    ) {
        return Err(ProfileError::ValidationError(format!(
            "不支持的网格模式：{}（仅支持 strictDocGrid 或 fixedLineSpacing）",
            profile.page.layout_grid_mode
        )));
    }
    let m = &profile.page.margins_cm;
    if m.top < 0.0 || m.bottom < 0.0 || m.left < 0.0 || m.right < 0.0 {
        return Err(ProfileError::ValidationError("页边距 marginsCm 不能为负数".into()));
    }
    if profile.page.line_spacing_pt <= 0.0 {
        return Err(ProfileError::ValidationError("lineSpacingPt 必须大于 0".into()));
    }
    if profile.required_fonts.is_empty() {
        return Err(ProfileError::ValidationError("requiredFonts 不能为空".into()));
    }
    if !matches!(
        profile.landscape_page_number_mode.as_str(),
        "gbt_rotated_90_margin" | "standard_bottom_outer"
    ) {
        return Err(ProfileError::ValidationError(format!(
            "不支持的横向页码模式 landscapePageNumberMode：{}",
            profile.landscape_page_number_mode
        )));
    }
    Ok(())
}

/// 从可能包含 Markdown 代码块围栏（如 ```json ... ```）的 AI 回复文本中提取纯配置内容
fn extract_profile_payload(raw: &str) -> (&str, Option<&str>) {
    let trimmed = raw.trim();
    if let Some(start_fence) = trimmed.find("```") {
        let after_open = &trimmed[start_fence + 3..];
        if let Some(newline_idx) = after_open.find('\n') {
            let lang = after_open[..newline_idx].trim();
            let body_rest = &after_open[newline_idx + 1..];
            if let Some(end_fence) = body_rest.rfind("```") {
                let payload = body_rest[..end_fence].trim();
                let lang_hint = match lang.to_ascii_lowercase().as_str() {
                    "json" | "jsonc" => Some("json"),
                    "toml" => Some("toml"),
                    _ => None,
                };
                return (payload, lang_hint);
            }
        }
    }
    (trimmed, None)
}

pub fn parse_custom_profile_str(
    raw: &str,
    hint_ext: Option<&str>,
) -> Result<RegulationProfile, ProfileError> {
    let (cleaned, fence_hint) = extract_profile_payload(raw);
    let effective_hint = hint_ext.or(fence_hint);
    let is_json = matches!(effective_hint, Some("json" | "JSON")) || cleaned.starts_with('{');
    let profile: RegulationProfile = if is_json {
        serde_json::from_str(cleaned).map_err(|e| ProfileError::ParseError(e.to_string()))?
    } else {
        toml::from_str(cleaned).map_err(|e| ProfileError::ParseError(e.to_string()))?
    };
    validate_profile(&profile)?;
    Ok(profile)
}

pub fn load_custom_profile_file(path: &Path) -> Result<RegulationProfile, ProfileError> {
    let raw = std::fs::read_to_string(path)?;
    let ext = path.extension().and_then(|s| s.to_str());
    parse_custom_profile_str(&raw, ext)
}
