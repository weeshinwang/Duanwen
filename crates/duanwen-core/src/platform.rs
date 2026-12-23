use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FontInstallResult {
    pub installed_files: Vec<String>,
    pub inspect_after: EnvInspectResult,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PdfExportMeta {
    pub pdf_path: String,
    pub page_count: usize,
    pub is_odd_pages: bool,
    pub engine_used: String,
}

/// 严格核验已安装字库家族名称，坚决拒绝将系统默认 FangSong / KaiTi 误判为国标 GB2312 字体
pub fn evaluate_required_fonts(
    installed_families: &HashSet<String>,
    required_fonts: &[String],
) -> Vec<FontCheckItem> {
    let lower_set: HashSet<String> = installed_families
        .iter()
        .map(|f| f.trim().to_ascii_lowercase())
        .collect();

    required_fonts
        .iter()
        .map(|req| {
            let exact = lower_set.contains(&req.trim().to_ascii_lowercase());
            let substituted_warning = if !exact {
                match req.as_str() {
                    "仿宋_GB2312"
                        if lower_set.contains("fangsong") || lower_set.contains("仿宋") =>
                    {
                        Some(
                            "仅检测到系统自带「仿宋（FangSong）」，缺少国标「仿宋_GB2312」，不可替代"
                                .to_string(),
                        )
                    }
                    "楷体_GB2312"
                        if lower_set.contains("kaiti") || lower_set.contains("楷体") =>
                    {
                        Some(
                            "仅检测到系统自带「楷体（KaiTi）」，缺少国标「楷体_GB2312」，不可替代"
                                .to_string(),
                        )
                    }
                    _ => None,
                }
            } else {
                None
            };

            FontCheckItem {
                family_name: req.clone(),
                installed: exact,
                substituted_warning,
            }
        })
        .collect()
}

/// 操作系统强相关能力端口（Windows DirectWrite / COM Worker 均通过此边界注入）
pub trait PlatformWorker: Send + Sync {
    fn inspect_env(
        &self,
        required_fonts: &[String],
        preferred_engine: &str,
    ) -> Result<EnvInspectResult, String>;

    fn install_user_fonts(
        &self,
        _source_dir: &Path,
        _required_fonts: &[String],
    ) -> Result<FontInstallResult, String> {
        Err("当前环境不支持自动安装用户字体".to_string())
    }

    fn convert_doc_to_docx(
        &self,
        _doc_path: &Path,
        _dest_docx_path: &Path,
        _preferred_engine: &str,
    ) -> Result<(), String> {
        Err("未检测到可用的本机 WPS 或 Microsoft Office，无法自动转换旧版 .doc 文档".to_string())
    }

    fn export_docx_to_pdf(
        &self,
        _docx_path: &Path,
        _dest_pdf_path: &Path,
        _preferred_engine: &str,
    ) -> Result<PdfExportMeta, String> {
        Err("未检测到可用的本机 WPS 或 Microsoft Office，已降级为纯 Word 导出".to_string())
    }

    fn render_excel_to_images(
        &self,
        _excel_path: &Path,
        _out_dir: &Path,
        _preferred_engine: &str,
    ) -> Result<Vec<PathBuf>, String> {
        Err("未检测到可用的本机 WPS 或 Microsoft Office，无法将复杂表格转为高清图".to_string())
    }
}

/// 默认无头降级端口
#[derive(Debug, Default)]
pub struct FallbackPlatformWorker;

impl PlatformWorker for FallbackPlatformWorker {
    fn inspect_env(
        &self,
        required_fonts: &[String],
        preferred_engine: &str,
    ) -> Result<EnvInspectResult, String> {
        let fonts = evaluate_required_fonts(&HashSet::new(), required_fonts);
        Ok(EnvInspectResult {
            fonts,
            all_required_fonts_installed: false,
            com: ComEngineStatus {
                wps_available: false,
                office_available: false,
                preferred_engine: preferred_engine.to_string(),
            },
        })
    }
}
