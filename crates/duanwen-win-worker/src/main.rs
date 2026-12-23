use duanwen_core::platform::{
    evaluate_required_fonts, ComEngineStatus, EnvInspectResult, FontInstallResult, PdfExportMeta,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum WorkerRequest {
    InspectEnv {
        required_fonts: Vec<String>,
        preferred_engine: String,
    },
    InstallUserFonts {
        source_dir: String,
        required_fonts: Vec<String>,
    },
    ConvertDocToDocx {
        doc_path: String,
        dest_docx_path: String,
        preferred_engine: String,
    },
    ExportDocxToPdf {
        docx_path: String,
        dest_pdf_path: String,
        preferred_engine: String,
    },
    RenderExcelToImages {
        excel_path: String,
        out_dir: String,
        preferred_engine: String,
    },
    SleepHang {
        millis: u64,
    },
}

#[derive(Debug, Serialize)]
struct WorkerResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn main() {
    let mut input = String::new();
    if let Err(e) = io::stdin().read_to_string(&mut input) {
        emit_err(&format!("读取 Worker 请求失败：{e}"));
        return;
    }

    let req: WorkerRequest = match serde_json::from_str(input.trim()) {
        Ok(r) => r,
        Err(e) => {
            emit_err(&format!("解析 Worker 请求失败：{e}"));
            return;
        }
    };

    match handle(req) {
        Ok(val) => {
            let resp = WorkerResponse {
                ok: true,
                data: Some(val),
                error: None,
            };
            println!("{}", serde_json::to_string(&resp).unwrap());
        }
        Err(err) => emit_err(&err),
    }
}

fn emit_err(msg: &str) {
    let resp = WorkerResponse {
        ok: false,
        data: None,
        error: Some(msg.to_string()),
    };
    println!("{}", serde_json::to_string(&resp).unwrap());
}

fn handle(req: WorkerRequest) -> Result<serde_json::Value, String> {
    match req {
        WorkerRequest::InspectEnv {
            required_fonts,
            preferred_engine,
        } => {
            let res = inspect_env_windows(&required_fonts, &preferred_engine)?;
            Ok(serde_json::to_value(res).unwrap())
        }
        WorkerRequest::InstallUserFonts {
            source_dir,
            required_fonts,
        } => {
            let res = install_user_fonts_windows(Path::new(&source_dir), &required_fonts)?;
            Ok(serde_json::to_value(res).unwrap())
        }
        WorkerRequest::ConvertDocToDocx {
            doc_path,
            dest_docx_path,
            preferred_engine,
        } => {
            convert_doc_via_com(
                Path::new(&doc_path),
                Path::new(&dest_docx_path),
                &preferred_engine,
            )?;
            Ok(serde_json::json!({ "destDocxPath": dest_docx_path }))
        }
        WorkerRequest::ExportDocxToPdf {
            docx_path,
            dest_pdf_path,
            preferred_engine,
        } => {
            let meta = export_pdf_via_com(
                Path::new(&docx_path),
                Path::new(&dest_pdf_path),
                &preferred_engine,
            )?;
            Ok(serde_json::to_value(meta).unwrap())
        }
        WorkerRequest::RenderExcelToImages {
            excel_path,
            out_dir,
            preferred_engine,
        } => {
            let imgs = render_excel_via_com(
                Path::new(&excel_path),
                Path::new(&out_dir),
                &preferred_engine,
            )?;
            Ok(serde_json::json!({ "images": imgs }))
        }
        WorkerRequest::SleepHang { millis } => {
            std::thread::sleep(std::time::Duration::from_millis(millis));
            Ok(serde_json::json!({ "slept": millis }))
        }
    }
}

fn inspect_env_windows(
    required_fonts: &[String],
    preferred_engine: &str,
) -> Result<EnvInspectResult, String> {
    let families = enumerate_directwrite_families()?;
    let fonts = evaluate_required_fonts(&families, required_fonts);
    let all_installed = fonts.iter().all(|f| f.installed);
    let com = detect_com_engines(preferred_engine);
    Ok(EnvInspectResult {
        fonts,
        all_required_fonts_installed: all_installed,
        com,
    })
}

#[cfg(windows)]
fn enumerate_directwrite_families() -> Result<HashSet<String>, String> {
    use windows::Win32::Graphics::DirectWrite::{
        DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, DWRITE_FACTORY_TYPE_SHARED,
    };

    let mut families = HashSet::new();
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
            .map_err(|e| format!("DirectWrite 初始化失败：{e}"))?;
        let mut collection: Option<IDWriteFontCollection> = None;
        factory
            .GetSystemFontCollection(&mut collection, true)
            .map_err(|e| format!("DirectWrite 获取字体集合失败：{e}"))?;
        let collection = collection.ok_or_else(|| "DirectWrite 返回空字体集合".to_string())?;
        let count = collection.GetFontFamilyCount();

        for i in 0..count {
            if let Ok(family) = collection.GetFontFamily(i) {
                if let Ok(names) = family.GetFamilyNames() {
                    let name_count = names.GetCount();
                    for j in 0..name_count {
                        if let Ok(len) = names.GetStringLength(j) {
                            let mut buf = vec![0u16; (len + 1) as usize];
                            if names.GetString(j, &mut buf).is_ok() {
                                let s = String::from_utf16_lossy(&buf[..len as usize]);
                                if !s.trim().is_empty() {
                                    families.insert(s);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(families)
}

#[cfg(not(windows))]
fn enumerate_directwrite_families() -> Result<HashSet<String>, String> {
    Ok(HashSet::new())
}

#[cfg(windows)]
fn detect_com_engines(preferred_engine: &str) -> ComEngineStatus {
    let wps_available = prog_id_exists("KWPS.Application") || prog_id_exists("Kwps.Application");
    let office_available = prog_id_exists("Word.Application");
    ComEngineStatus {
        wps_available,
        office_available,
        preferred_engine: preferred_engine.to_string(),
    }
}

#[cfg(not(windows))]
fn detect_com_engines(preferred_engine: &str) -> ComEngineStatus {
    ComEngineStatus {
        wps_available: false,
        office_available: false,
        preferred_engine: preferred_engine.to_string(),
    }
}

#[cfg(windows)]
fn prog_id_exists(prog_id: &str) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, KEY_READ,
    };
    let mut hkey = HKEY::default();
    let wide = HSTRING::from(prog_id);
    let ok = unsafe { RegOpenKeyExW(HKEY_CLASSES_ROOT, &wide, 0, KEY_READ, &mut hkey).is_ok() };
    if ok {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
    }
    ok
}

#[cfg(windows)]
fn install_user_fonts_windows(
    source_dir: &Path,
    required_fonts: &[String],
) -> Result<FontInstallResult, String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::Graphics::Gdi::AddFontResourceW;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SendNotifyMessageW, HWND_BROADCAST, WM_FONTCHANGE,
    };

    if !source_dir.is_dir() {
        return Err(format!("字体目录不存在：{}", source_dir.display()));
    }
    let local_app_data = std::env::var("LOCALAPPDATA")
        .map_err(|_| "未找到当前用户 LOCALAPPDATA 目录".to_string())?;
    let user_fonts_dir = PathBuf::from(local_app_data)
        .join("Microsoft")
        .join("Windows")
        .join("Fonts");
    std::fs::create_dir_all(&user_fonts_dir)
        .map_err(|e| format!("创建用户字体目录失败：{e}"))?;

    let mut installed_files = Vec::new();
    let entries = std::fs::read_dir(source_dir)
        .map_err(|e| format!("扫描外置字体目录失败：{e}"))?;

    let mut hkey = HKEY::default();
    let reg_subkey = HSTRING::from(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts");
    let reg_open_ok = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &reg_subkey,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_ok()
    };

    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "ttf" | "otf" | "ttc") {
            continue;
        }
        let file_name = match p.file_name().and_then(|s| s.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        let dest = user_fonts_dir.join(&file_name);
        std::fs::copy(&p, &dest).map_err(|e| format!("复制字体 {file_name} 失败：{e}"))?;

        let dest_str = dest.to_string_lossy().into_owned();
        let wide_dest = HSTRING::from(dest_str.as_str());
        unsafe {
            AddFontResourceW(&wide_dest);
        }

        if reg_open_ok {
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&file_name);
            let value_name = HSTRING::from(format!("{stem} (TrueType)"));
            let wide_val: Vec<u16> = dest_str.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = unsafe {
                std::slice::from_raw_parts(wide_val.as_ptr() as *const u8, wide_val.len() * 2)
            };
            unsafe {
                let _ = RegSetValueExW(hkey, &value_name, 0, REG_SZ, Some(bytes));
            }
        }
        installed_files.push(file_name);
    }

    if reg_open_ok {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
    }
    if !installed_files.is_empty() {
        unsafe {
            let _ = SendNotifyMessageW(HWND_BROADCAST, WM_FONTCHANGE, WPARAM(0), LPARAM(0));
        }
    }

    let inspect_after = inspect_env_windows(required_fonts, "wps_first")?;
    Ok(FontInstallResult {
        installed_files,
        inspect_after,
    })
}

#[cfg(not(windows))]
fn install_user_fonts_windows(
    _source_dir: &Path,
    required_fonts: &[String],
) -> Result<FontInstallResult, String> {
    let inspect_after = inspect_env_windows(required_fonts, "wps_first")?;
    Ok(FontInstallResult {
        installed_files: Vec::new(),
        inspect_after,
    })
}

fn choose_prog_ids(preferred_engine: &str) -> [&'static str; 2] {
    if preferred_engine == "office_first" {
        ["Word.Application", "KWPS.Application"]
    } else {
        ["KWPS.Application", "Word.Application"]
    }
}

fn convert_doc_via_com(
    doc_path: &Path,
    dest_docx_path: &Path,
    preferred_engine: &str,
) -> Result<(), String> {
    let com = detect_com_engines(preferred_engine);
    if !com.wps_available && !com.office_available {
        return Err("本机未检测到 WPS 或 Microsoft Office，无法转换旧版 .doc 文档".to_string());
    }
    let prog_ids = choose_prog_ids(preferred_engine);
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$src = '{}'
$dst = '{}'
$app = $null
foreach ($pidName in @('{}', '{}')) {{
  try {{ $app = New-Object -ComObject $pidName; break }} catch {{}}
}}
if (-not $app) {{ throw '无法拉起本机 WPS 或 Word COM 组件' }}
try {{
  $app.Visible = $false
  $app.DisplayAlerts = 0
  $doc = $app.Documents.Open($src, $false, $true)
  try {{
    $doc.SaveAs2($dst, 16)
  }} catch {{
    $doc.SaveAs($dst, 16)
  }}
  $doc.Close($false)
}} finally {{
  try {{ $app.Quit($false) }} catch {{}}
}}"#,
        escape_ps(doc_path),
        escape_ps(dest_docx_path),
        prog_ids[0],
        prog_ids[1]
    );
    run_hidden_powershell(&script)?;
    if !dest_docx_path.exists() {
        return Err("COM 转换未生成目标 .docx 文件".to_string());
    }
    Ok(())
}

fn export_pdf_via_com(
    docx_path: &Path,
    dest_pdf_path: &Path,
    preferred_engine: &str,
) -> Result<PdfExportMeta, String> {
    let com = detect_com_engines(preferred_engine);
    if !com.wps_available && !com.office_available {
        return Err("本机未检测到 WPS 或 Microsoft Office，无法导出 PDF".to_string());
    }
    let prog_ids = choose_prog_ids(preferred_engine);
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$src = '{}'
$dst = '{}'
$app = $null
$used = ''
foreach ($pidName in @('{}', '{}')) {{
  try {{ $app = New-Object -ComObject $pidName; $used = $pidName; break }} catch {{}}
}}
if (-not $app) {{ throw '无法拉起本机 WPS 或 Word COM 组件' }}
try {{
  $app.Visible = $false
  $app.DisplayAlerts = 0
  $doc = $app.Documents.Open($src, $false, $true)
  $doc.ExportAsFixedFormat($dst, 17)
  $doc.Close($false)
  Write-Output $used
}} finally {{
  try {{ $app.Quit($false) }} catch {{}}
}}"#,
        escape_ps(docx_path),
        escape_ps(dest_pdf_path),
        prog_ids[0],
        prog_ids[1]
    );
    let engine_used = run_hidden_powershell(&script)?.trim().to_string();
    let pdf_bytes = std::fs::read(dest_pdf_path)
        .map_err(|e| format!("读取导出 PDF 失败：{e}"))?;
    let page_count = count_pdf_pages(&pdf_bytes).max(1);
    Ok(PdfExportMeta {
        pdf_path: dest_pdf_path.to_string_lossy().into_owned(),
        page_count,
        is_odd_pages: page_count % 2 == 1,
        engine_used,
    })
}

fn render_excel_via_com(
    excel_path: &Path,
    out_dir: &Path,
    preferred_engine: &str,
) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let prog_ids = if preferred_engine == "office_first" {
        ["Excel.Application", "Ket.Application"]
    } else {
        ["Ket.Application", "Excel.Application"]
    };
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$src = '{}'
$outDir = '{}'
$app = $null
foreach ($pidName in @('{}', '{}')) {{
  try {{ $app = New-Object -ComObject $pidName; break }} catch {{}}
}}
if (-not $app) {{ throw '无法拉起本机 WPS 表格或 Excel COM 组件' }}
try {{
  $app.Visible = $false
  $app.DisplayAlerts = $false
  $wb = $app.Workbooks.Open($src, $false, $true)
  $idx = 0
  foreach ($ws in $wb.Worksheets) {{
    $idx++
    $pdfPath = Join-Path $outDir ("sheet_" + $idx + ".pdf")
    $ws.ExportAsFixedFormat(0, $pdfPath)
    Write-Output $pdfPath
  }}
  $wb.Close($false)
}} finally {{
  try {{ $app.Quit() }} catch {{}}
}}"#,
        escape_ps(excel_path),
        escape_ps(out_dir),
        prog_ids[0],
        prog_ids[1]
    );
    let out = run_hidden_powershell(&script)?;
    let files: Vec<String> = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect();
    Ok(files)
}

fn run_hidden_powershell(script: &str) -> Result<String, String> {
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script])
        .output()
        .map_err(|e| format!("启动隔离 COM 执行环境失败：{e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("隔离 COM 执行失败：{}", stderr.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn escape_ps(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

/// 确定性统计 PDF 真实页数（兼容 /Type /Page 标记，不依赖第三方 PDF 进程）
pub fn count_pdf_pages(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    let mut count = 0usize;
    let needle = "/Type";
    let mut search_from = 0;
    while let Some(pos) = text[search_from..].find(needle) {
        let idx = search_from + pos + needle.len();
        let rest = text[idx..].trim_start();
        if let Some(after) = rest.strip_prefix("/Page") {
            let next_is_alpha = after
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic());
            if !next_is_alpha {
                count += 1;
            }
        }
        search_from = idx;
    }
    count
}
