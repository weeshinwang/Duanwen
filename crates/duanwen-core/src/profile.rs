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
    if profile.profile_id.trim().is_empty() {
        return Err(ProfileError::ValidationError("profileId 不能为空".into()));
    }
    if profile.display_name.trim().is_empty() {
        return Err(ProfileError::ValidationError("displayName 不能为空".into()));
    }
    if !matches!(
        profile.page.layout_grid_mode.as_str(),
        "fixedLineSpacing" | "strictDocGrid"
    ) {
        return Err(ProfileError::ValidationError(format!(
            "不支持的网格模式：{}",
            profile.page.layout_grid_mode
        )));
    }
    if profile.page.line_spacing_pt <= 0.0 {
        return Err(ProfileError::ValidationError("lineSpacingPt 必须大于 0".into()));
    }
    if profile.required_fonts.is_empty() {
        return Err(ProfileError::ValidationError("requiredFonts 不能为空".into()));
    }
    Ok(())
}

pub fn parse_custom_profile_str(
    raw: &str,
    hint_ext: Option<&str>,
) -> Result<RegulationProfile, ProfileError> {
    let trimmed = raw.trim();
    let is_json = matches!(hint_ext, Some("json" | "JSON")) || trimmed.starts_with('{');
    let profile: RegulationProfile = if is_json {
        serde_json::from_str(trimmed).map_err(|e| ProfileError::ParseError(e.to_string()))?
    } else {
        toml::from_str(trimmed).map_err(|e| ProfileError::ParseError(e.to_string()))?
    };
    validate_profile(&profile)?;
    Ok(profile)
}

pub fn load_custom_profile_file(path: &Path) -> Result<RegulationProfile, ProfileError> {
    let raw = std::fs::read_to_string(path)?;
    let ext = path.extension().and_then(|s| s.to_str());
    parse_custom_profile_str(&raw, ext)
}
