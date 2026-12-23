use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

const BUILTIN_PROFILES_JSON: &str = include_str!("../../../schemas/profiles.builtin.json");

#[derive(Debug, Error)]
pub enum ProfileError {
    #[error("内置规范预设解析失败：{0}")]
    ParseError(String),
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadingStyleRule {
    pub font: String,
    pub size_pt: f64,
    pub bold: bool,
    pub outline_lvl: u8,
    pub first_line_indent_chars: u32,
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
    all.presets
        .into_iter()
        .find(|p| p.profile_id == profile_id)
        .ok_or_else(|| ProfileError::NotFound(profile_id.to_string()))
}
