use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FontCheckItem {
    pub family_name: String,
    pub installed: bool,
    pub substituted_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ComEngineStatus {
    pub wps_available: bool,
    pub office_available: bool,
    pub preferred_engine: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnvInspectResult {
    pub fonts: Vec<FontCheckItem>,
    pub all_required_fonts_installed: bool,
    pub com: ComEngineStatus,
}

/// 操作系统强相关能力端口（Windows DirectWrite / COM Worker 均通过此边界注入）
pub trait PlatformWorker: Send + Sync {
    fn inspect_env(&self, required_fonts: &[String]) -> Result<EnvInspectResult, String>;
}

/// 默认无头占位实现（T7 落地真实 DirectWrite/COM Worker 前的安全降级端口）
#[derive(Debug, Default)]
pub struct FallbackPlatformWorker;

impl PlatformWorker for FallbackPlatformWorker {
    fn inspect_env(&self, required_fonts: &[String]) -> Result<EnvInspectResult, String> {
        let fonts = required_fonts
            .iter()
            .map(|name| FontCheckItem {
                family_name: name.clone(),
                installed: false,
                substituted_warning: None,
            })
            .collect();
        Ok(EnvInspectResult {
            fonts,
            all_required_fonts_installed: false,
            com: ComEngineStatus {
                wps_available: false,
                office_available: false,
                preferred_engine: "wps_first".to_string(),
            },
        })
    }
}
