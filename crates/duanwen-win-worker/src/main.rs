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
    let wps_available = prog_id_exists("KWPS.Application")
        || prog_id_exists("Kwps.Application")
        || prog_id_exists("WPS.Application");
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

fn choose_word_prog_ids(preferred_engine: &str) -> [&'static str; 3] {
    if preferred_engine == "office_first" {
        ["Word.Application", "KWPS.Application", "WPS.Application"]
    } else {
        ["KWPS.Application", "WPS.Application", "Word.Application"]
    }
}

fn choose_excel_prog_ids(preferred_engine: &str) -> [&'static str; 3] {
    if preferred_engine == "office_first" {
        ["Excel.Application", "Ket.Application", "ET.Application"]
    } else {
        ["Ket.Application", "ET.Application", "Excel.Application"]
    }
}

struct TempFileGuard(PathBuf);

impl TempFileGuard {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 根据文件头魔数识别 `.doc` 实际内容格式，避免 OA 导出的 HTML/MHT/RTF/XML/DOCX 被 WPS 拒绝打开
fn detect_doc_staging_ext(bytes: &[u8]) -> &'static str {
    // OLE2 Compound Binary (.doc)
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return "doc";
    }
    // ZIP / OOXML (.docx)
    if bytes.starts_with(b"PK\x03\x04") {
        return "docx";
    }

    let trimmed = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let trimmed = match trimmed.iter().position(|b| !b.is_ascii_whitespace()) {
        Some(idx) => &trimmed[idx..],
        None => return "doc",
    };
    let probe_len = trimmed.len().min(512);
    let head = String::from_utf8_lossy(&trimmed[..probe_len]).to_ascii_lowercase();

    if head.starts_with("{\\rtf") {
        return "rtf";
    }
    if head.starts_with("mime-version:")
        || ((head.starts_with("from:") || head.starts_with("date:"))
            && (head.contains("multipart/related") || head.contains("content-location:")))
    {
        return "mht";
    }
    if head.starts_with("<!doctype html")
        || head.starts_with("<html")
        || head.starts_with("<head")
        || head.starts_with("<meta")
        || head.starts_with("<body")
        || head.starts_with("<table")
        || head.starts_with("<div")
        || head.starts_with("<p>")
        || head.starts_with("<p ")
    {
        return "html";
    }
    if head.starts_with("<?xml") {
        return "xml";
    }
    "doc"
}

fn sanitize_ascii_ext(path: &Path, fallback: &str) -> String {
    let raw = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or(fallback);
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

/// 通过读取原始字节并重新写入本地临时文件来剥离 NTFS Zone.Identifier（受保护视图标记）、
/// 只读属性、原文件独占锁、长路径及特殊字符路径对 WPS/Word COM 的干扰
fn stage_clean_temp_copy(src: &Path, forced_ext: Option<&str>) -> Result<TempFileGuard, String> {
    if !src.is_file() {
        return Err(format!("源文件不存在：{}", src.display()));
    }
    let bytes = std::fs::read(src)
        .map_err(|e| format!("无法读取源文件（可能无权限或被其他程序独占锁定）：{e}"))?;
    if bytes.is_empty() {
        return Err("源文件为空（0 字节），无法打开".to_string());
    }
    let ext = match forced_ext {
        Some(e) => e.to_string(),
        None => sanitize_ascii_ext(src, "bin"),
    };
    let staged = std::env::temp_dir().join(format!(
        "duanwen_com_src_{}.{}",
        uuid::Uuid::new_v4(),
        ext
    ));
    std::fs::write(&staged, &bytes)
        .map_err(|e| format!("创建临时转换副本失败：{e}"))?;
    Ok(TempFileGuard(staged))
}

fn stage_doc_temp_copy(doc_path: &Path) -> Result<TempFileGuard, String> {
    if !doc_path.is_file() {
        return Err(format!("源文件不存在：{}", doc_path.display()));
    }
    let bytes = std::fs::read(doc_path)
        .map_err(|e| format!("无法读取源文件（可能无权限或被其他程序独占锁定）：{e}"))?;
    if bytes.is_empty() {
        return Err("源文件为空（0 字节），无法打开".to_string());
    }
    let ext = detect_doc_staging_ext(&bytes);
    let staged = std::env::temp_dir().join(format!(
        "duanwen_com_src_{}.{}",
        uuid::Uuid::new_v4(),
        ext
    ));
    std::fs::write(&staged, &bytes)
        .map_err(|e| format!("创建临时转换副本失败：{e}"))?;
    Ok(TempFileGuard(staged))
}

fn prepare_dest_file(dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建输出目录失败：{e}"))?;
        }
    }
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    Ok(())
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
    let staged = stage_doc_temp_copy(doc_path)?;
    prepare_dest_file(dest_docx_path)?;

    let prog_ids = choose_word_prog_ids(preferred_engine).join(",");
    let script = r#"$src = [System.IO.Path]::GetFullPath($env:DUANWEN_COM_SRC)
$dst = [System.IO.Path]::GetFullPath($env:DUANWEN_COM_DST)
if (-not (Test-Path -LiteralPath $src)) {
  [Console]::Error.WriteLine("DUANWEN_COM_ERR: 临时源文件不存在")
  exit 1
}
try { Unblock-File -LiteralPath $src -ErrorAction SilentlyContinue } catch {}

$progIds = @($env:DUANWEN_COM_PROGIDS -split ',') | Where-Object { $_ }
$engineErrors = New-Object System.Collections.Generic.List[string]
$launchErrors = New-Object System.Collections.Generic.List[string]
$succeeded = $false

foreach ($pidName in $progIds) {
  $app = $null
  $doc = $null
  try {
    $app = New-Object -ComObject $pidName
  } catch {
    $msg = ($_.Exception.Message -replace '\r?\n', ' ').Trim()
    $launchErrors.Add("${pidName}: $msg")
    continue
  }
  try {
    try { $app.Visible = $false } catch {}
    try { $app.DisplayAlerts = 0 } catch {}
    try { $app.AutomationSecurity = 3 } catch {}

    $openErr = $null
    try {
      $doc = $app.Documents.Open($src, $false, $true, $false)
    } catch {
      $openErr = $_.Exception.Message
    }
    if (-not $doc) {
      try {
        $doc = $app.Documents.Open($src)
      } catch {
        if (-not $openErr) { $openErr = $_.Exception.Message }
      }
    }
    if (-not $doc) {
      try {
        $doc = $app.Documents.OpenNoRepairDialog($src, $false, $true)
      } catch {
        if (-not $openErr) { $openErr = $_.Exception.Message }
      }
    }
    if (-not $doc) {
      try {
        $missing = [System.Type]::Missing
        $doc = $app.Documents.Open($src, $false, $true, $false, '', '', $false, '', '', 0, $missing, $false, $true)
      } catch {
        if (-not $openErr) { $openErr = $_.Exception.Message }
      }
    }

    if (-not $doc) {
      $detail = if ($openErr) { ($openErr -replace '\r?\n', ' ').Trim() } else { 'Documents.Open 返回空对象' }
      throw $detail
    }

    $saved = $false
    $saveErr = $null
    foreach ($fmt in @(12, 16)) {
      if ($saved) { break }
      try {
        $doc.SaveAs2($dst, $fmt)
        if (Test-Path -LiteralPath $dst) { $saved = $true; break }
      } catch {
        $saveErr = $_.Exception.Message
      }
      try {
        $doc.SaveAs($dst, $fmt)
        if (Test-Path -LiteralPath $dst) { $saved = $true; break }
      } catch {
        if (-not $saveErr) { $saveErr = $_.Exception.Message }
      }
    }

    if (-not $saved) {
      $detail = if ($saveErr) { ($saveErr -replace '\r?\n', ' ').Trim() } else { 'SaveAs 未生成目标 .docx 文件' }
      throw $detail
    }

    $succeeded = $true
    Write-Output $pidName
    break
  } catch {
    $msg = ($_.Exception.Message -replace '\r?\n', ' ').Trim()
    $engineErrors.Add("${pidName}: $msg")
  } finally {
    if ($doc) {
      try { $doc.Close($false) } catch { try { $doc.Close() } catch {} }
      try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($doc) } catch {}
    }
    if ($app) {
      try { $app.Quit($false) } catch { try { $app.Quit() } catch {} }
      try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) } catch {}
    }
  }
}

if (-not $succeeded) {
  $summary = if ($engineErrors.Count -gt 0) {
    $engineErrors -join '；'
  } elseif ($launchErrors.Count -gt 0) {
    $launchErrors -join '；'
  } else {
    '无法拉起本机 WPS 或 Word COM 组件'
  }
  [Console]::Error.WriteLine("DUANWEN_COM_ERR: $summary")
  exit 1
}"#;

    let src_str = staged.path().to_string_lossy().into_owned();
    let dst_str = dest_docx_path.to_string_lossy().into_owned();
    run_hidden_powershell(
        script,
        &[
            ("DUANWEN_COM_SRC", &src_str),
            ("DUANWEN_COM_DST", &dst_str),
            ("DUANWEN_COM_PROGIDS", &prog_ids),
        ],
    )
    .map_err(|e| {
        format!("{e}（请确认该 .doc 未加密、未损坏，或先在 WPS/Word 中另存为 .docx 后再导入）")
    })?;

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
    let staged = stage_clean_temp_copy(docx_path, Some("docx"))?;
    prepare_dest_file(dest_pdf_path)?;

    let prog_ids = choose_word_prog_ids(preferred_engine).join(",");
    let script = r#"$src = [System.IO.Path]::GetFullPath($env:DUANWEN_COM_SRC)
$dst = [System.IO.Path]::GetFullPath($env:DUANWEN_COM_DST)
if (-not (Test-Path -LiteralPath $src)) {
  [Console]::Error.WriteLine("DUANWEN_COM_ERR: 临时源文档不存在")
  exit 1
}
try { Unblock-File -LiteralPath $src -ErrorAction SilentlyContinue } catch {}

$progIds = @($env:DUANWEN_COM_PROGIDS -split ',') | Where-Object { $_ }
$engineErrors = New-Object System.Collections.Generic.List[string]
$launchErrors = New-Object System.Collections.Generic.List[string]
$succeeded = $false

foreach ($pidName in $progIds) {
  $app = $null
  $doc = $null
  try {
    $app = New-Object -ComObject $pidName
  } catch {
    $msg = ($_.Exception.Message -replace '\r?\n', ' ').Trim()
    $launchErrors.Add("${pidName}: $msg")
    continue
  }
  try {
    try { $app.Visible = $false } catch {}
    try { $app.DisplayAlerts = 0 } catch {}
    try { $app.AutomationSecurity = 3 } catch {}

    $openErr = $null
    try {
      $doc = $app.Documents.Open($src, $false, $true, $false)
    } catch {
      $openErr = $_.Exception.Message
    }
    if (-not $doc) {
      try {
        $doc = $app.Documents.Open($src)
      } catch {
        if (-not $openErr) { $openErr = $_.Exception.Message }
      }
    }
    if (-not $doc) {
      $detail = if ($openErr) { ($openErr -replace '\r?\n', ' ').Trim() } else { 'Documents.Open 返回空对象' }
      throw $detail
    }

    $exported = $false
    $exportErr = $null
    try {
      $doc.ExportAsFixedFormat($dst, 17)
      if (Test-Path -LiteralPath $dst) { $exported = $true }
    } catch {
      $exportErr = $_.Exception.Message
    }
    if (-not $exported) {
      try {
        $doc.SaveAs2($dst, 17)
        if (Test-Path -LiteralPath $dst) { $exported = $true }
      } catch {
        if (-not $exportErr) { $exportErr = $_.Exception.Message }
      }
    }
    if (-not $exported) {
      try {
        $doc.SaveAs($dst, 17)
        if (Test-Path -LiteralPath $dst) { $exported = $true }
      } catch {
        if (-not $exportErr) { $exportErr = $_.Exception.Message }
      }
    }

    if (-not $exported) {
      $detail = if ($exportErr) { ($exportErr -replace '\r?\n', ' ').Trim() } else { '未生成目标 PDF 文件' }
      throw $detail
    }

    $succeeded = $true
    Write-Output $pidName
    break
  } catch {
    $msg = ($_.Exception.Message -replace '\r?\n', ' ').Trim()
    $engineErrors.Add("${pidName}: $msg")
  } finally {
    if ($doc) {
      try { $doc.Close($false) } catch { try { $doc.Close() } catch {} }
      try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($doc) } catch {}
    }
    if ($app) {
      try { $app.Quit($false) } catch { try { $app.Quit() } catch {} }
      try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) } catch {}
    }
  }
}

if (-not $succeeded) {
  $summary = if ($engineErrors.Count -gt 0) {
    $engineErrors -join '；'
  } elseif ($launchErrors.Count -gt 0) {
    $launchErrors -join '；'
  } else {
    '无法拉起本机 WPS 或 Word COM 组件'
  }
  [Console]::Error.WriteLine("DUANWEN_COM_ERR: $summary")
  exit 1
}"#;

    let src_str = staged.path().to_string_lossy().into_owned();
    let dst_str = dest_pdf_path.to_string_lossy().into_owned();
    let engine_used = run_hidden_powershell(
        script,
        &[
            ("DUANWEN_COM_SRC", &src_str),
            ("DUANWEN_COM_DST", &dst_str),
            ("DUANWEN_COM_PROGIDS", &prog_ids),
        ],
    )?
    .trim()
    .to_string();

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
    let ext = sanitize_ascii_ext(excel_path, "xlsx");
    let staged = stage_clean_temp_copy(excel_path, Some(&ext))?;

    let prog_ids = choose_excel_prog_ids(preferred_engine).join(",");
    let script = r#"$src = [System.IO.Path]::GetFullPath($env:DUANWEN_COM_SRC)
$outDir = [System.IO.Path]::GetFullPath($env:DUANWEN_COM_OUT_DIR)
if (-not (Test-Path -LiteralPath $src)) {
  [Console]::Error.WriteLine("DUANWEN_COM_ERR: 临时表格源文件不存在")
  exit 1
}
try { Unblock-File -LiteralPath $src -ErrorAction SilentlyContinue } catch {}

$progIds = @($env:DUANWEN_COM_PROGIDS -split ',') | Where-Object { $_ }
$engineErrors = New-Object System.Collections.Generic.List[string]
$launchErrors = New-Object System.Collections.Generic.List[string]
$succeeded = $false

foreach ($pidName in $progIds) {
  $app = $null
  $wb = $null
  try {
    $app = New-Object -ComObject $pidName
  } catch {
    $msg = ($_.Exception.Message -replace '\r?\n', ' ').Trim()
    $launchErrors.Add("${pidName}: $msg")
    continue
  }
  try {
    try { $app.Visible = $false } catch {}
    try { $app.DisplayAlerts = $false } catch {}
    try { $app.AutomationSecurity = 3 } catch {}

    $openErr = $null
    try {
      $wb = $app.Workbooks.Open($src, 0, $true)
    } catch {
      $openErr = $_.Exception.Message
    }
    if (-not $wb) {
      try {
        $wb = $app.Workbooks.Open($src)
      } catch {
        if (-not $openErr) { $openErr = $_.Exception.Message }
      }
    }
    if (-not $wb) {
      $detail = if ($openErr) { ($openErr -replace '\r?\n', ' ').Trim() } else { 'Workbooks.Open 返回空对象' }
      throw $detail
    }

    $emitted = New-Object System.Collections.Generic.List[string]
    $idx = 0
    foreach ($ws in $wb.Worksheets) {
      $idx++
      $pdfPath = Join-Path $outDir ("sheet_" + $idx + ".pdf")
      $ws.ExportAsFixedFormat(0, $pdfPath)
      $emitted.Add($pdfPath)
    }
    foreach ($p in $emitted) {
      Write-Output $p
    }
    $succeeded = $true
    break
  } catch {
    $msg = ($_.Exception.Message -replace '\r?\n', ' ').Trim()
    $engineErrors.Add("${pidName}: $msg")
  } finally {
    if ($wb) {
      try { $wb.Close($false) } catch { try { $wb.Close() } catch {} }
      try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($wb) } catch {}
    }
    if ($app) {
      try { $app.Quit() } catch {}
      try { [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) } catch {}
    }
  }
}

if (-not $succeeded) {
  $summary = if ($engineErrors.Count -gt 0) {
    $engineErrors -join '；'
  } elseif ($launchErrors.Count -gt 0) {
    $launchErrors -join '；'
  } else {
    '无法拉起本机 WPS 表格或 Excel COM 组件'
  }
  [Console]::Error.WriteLine("DUANWEN_COM_ERR: $summary")
  exit 1
}"#;

    let src_str = staged.path().to_string_lossy().into_owned();
    let out_str = out_dir.to_string_lossy().into_owned();
    let out = run_hidden_powershell(
        script,
        &[
            ("DUANWEN_COM_SRC", &src_str),
            ("DUANWEN_COM_OUT_DIR", &out_str),
            ("DUANWEN_COM_PROGIDS", &prog_ids),
        ],
    )?;

    let files: Vec<String> = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect();
    Ok(files)
}

fn encode_powershell_utf16le_base64(script: &str) -> String {
    let mut utf16le = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        utf16le.extend_from_slice(&unit.to_le_bytes());
    }
    base64_encode(&utf16le)
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn extract_com_error(stderr: &str, stdout: &str) -> String {
    for source in [stderr, stdout] {
        for line in source.lines() {
            let trimmed = line.trim();
            if let Some(msg) = trimmed.strip_prefix("DUANWEN_COM_ERR:") {
                let clean = msg.trim();
                if !clean.is_empty() {
                    return clean.to_string();
                }
            }
        }
    }

    let meaningful: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| {
            !l.is_empty()
                && !l.starts_with("所在位置 ")
                && !l.starts_with("At line:")
                && !l.starts_with("+ ")
                && !l.starts_with("CategoryInfo")
                && !l.starts_with("FullyQualifiedErrorId")
        })
        .collect();
    if !meaningful.is_empty() {
        return meaningful.join(" ");
    }
    let fallback = stderr.trim();
    if fallback.is_empty() {
        "未知 COM 异常".to_string()
    } else {
        fallback.to_string()
    }
}

fn run_hidden_powershell(script: &str, envs: &[(&str, &str)]) -> Result<String, String> {
    let full_script = format!(
        "[Console]::InputEncoding = [System.Text.Encoding]::UTF8\n\
         [Console]::OutputEncoding = [System.Text.Encoding]::UTF8\n\
         $OutputEncoding = [System.Text.Encoding]::UTF8\n\
         $ErrorActionPreference = 'Stop'\n\
         {script}"
    );
    let encoded = encode_powershell_utf16le_base64(&full_script);

    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-EncodedCommand",
        &encoded,
    ]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd
        .output()
        .map_err(|e| format!("启动隔离 COM 执行环境失败：{e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "隔离 COM 执行失败：{}",
            extract_com_error(&stderr, &stdout)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_real_format_behind_doc_extension() {
        assert_eq!(
            detect_doc_staging_ext(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0x00]),
            "doc"
        );
        assert_eq!(detect_doc_staging_ext(b"PK\x03\x04\x14\x00"), "docx");
        assert_eq!(detect_doc_staging_ext(b"{\\rtf1\\ansi hello}"), "rtf");
        assert_eq!(
            detect_doc_staging_ext(b"\xEF\xBB\xBF  <!DOCTYPE html><html><body>hi</body></html>"),
            "html"
        );
        assert_eq!(
            detect_doc_staging_ext(b"MIME-Version: 1.0\r\nContent-Type: multipart/related"),
            "mht"
        );
        assert_eq!(
            detect_doc_staging_ext(b"<?xml version=\"1.0\"?><?mso-application progid=\"Word.Document\"?>"),
            "xml"
        );
    }

    #[test]
    fn encodes_powershell_utf16le_base64_accurately() {
        // "abc" in UTF-16LE is [0x61, 0x00, 0x62, 0x00, 0x63, 0x00] -> "YQBiAGMA"
        assert_eq!(encode_powershell_utf16le_base64("abc"), "YQBiAGMA");
        // Empty string
        assert_eq!(encode_powershell_utf16le_base64(""), "");
    }

    #[test]
    fn extracts_structured_com_error_and_strips_powershell_noise() {
        let structured = "DUANWEN_COM_ERR: KWPS.Application: 打不开文件；Word.Application: 拒绝访问\r\n";
        assert_eq!(
            extract_com_error(structured, ""),
            "KWPS.Application: 打不开文件；Word.Application: 拒绝访问"
        );

        let raw_ps = "打不开文件\r\n所在位置 行:12 字符: 3\r\n+   $doc = $app.Documents.Open($src)\r\n+   ~~~~\r\n    + CategoryInfo : OperationStopped\r\n";
        assert_eq!(extract_com_error(raw_ps, ""), "打不开文件");
    }

    #[test]
    fn stages_clean_temp_copy_and_cleans_up_on_drop() {
        let src = std::env::temp_dir().join(format!("duanwen_test_src_{}.doc", uuid::Uuid::new_v4()));
        std::fs::write(&src, b"{\\rtf1\\ansi test}").unwrap();

        let staged_path = {
            let guard = stage_doc_temp_copy(&src).unwrap();
            let p = guard.path().to_path_buf();
            assert!(p.is_file());
            assert_eq!(p.extension().and_then(|s| s.to_str()), Some("rtf"));
            assert_eq!(std::fs::read(&p).unwrap(), b"{\\rtf1\\ansi test}");
            p
        };

        assert!(!staged_path.exists());
        let _ = std::fs::remove_file(&src);
    }
}
