use duanwen_core::platform::{
    EnvInspectResult, FontInstallResult, PdfExportMeta, PlatformWorker,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DEFAULT_WORKER_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Deserialize)]
struct WorkerResponse {
    ok: bool,
    data: Option<Value>,
    error: Option<String>,
}

/// 隔离短生命周期平台 Worker 适配器：每次请求独立拉起子进程，超时强杀整棵进程树
#[derive(Debug, Clone)]
pub struct SubprocessPlatformWorker {
    worker_bin: PathBuf,
    timeout: Duration,
}

impl SubprocessPlatformWorker {
    pub fn new(worker_bin: PathBuf) -> Self {
        Self {
            worker_bin,
            timeout: Duration::from_secs(DEFAULT_WORKER_TIMEOUT_SECS),
        }
    }

    pub fn with_timeout(worker_bin: PathBuf, timeout: Duration) -> Self {
        Self {
            worker_bin,
            timeout,
        }
    }

    pub fn resolve_default() -> Option<Self> {
        let exe_name = if cfg!(windows) {
            "duanwen-win-worker.exe"
        } else {
            "duanwen-linux-worker"
        };
        if let Ok(curr) = std::env::current_exe() {
            if let Some(dir) = curr.parent() {
                let sibling = dir.join(exe_name);
                if sibling.is_file() {
                    return Some(Self::new(sibling));
                }
            }
        }
        None
    }

    pub fn invoke_raw(&self, request: &Value) -> Result<Value, String> {
        let mut cmd = Command::new(&self.worker_bin);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("拉起平台 Worker 失败：{e}"))?;

        let pid = child.id();
        if let Some(mut stdin) = child.stdin.take() {
            let payload = serde_json::to_string(request).map_err(|e| e.to_string())?;
            let _ = stdin.write_all(payload.as_bytes());
            let _ = stdin.flush();
        }

        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_status)) => {
                    let output = child
                        .wait_with_output()
                        .map_err(|e| format!("读取平台 Worker 输出失败：{e}"))?;
                    let stdout_str = String::from_utf8_lossy(&output.stdout);
                    let resp: WorkerResponse = serde_json::from_str(stdout_str.trim())
                        .map_err(|e| format!("解析平台 Worker 响应失败：{e} ({stdout_str})"))?;
                    return if resp.ok {
                        Ok(resp.data.unwrap_or(Value::Null))
                    } else {
                        Err(resp
                            .error
                            .unwrap_or_else(|| "平台 Worker 返回未知错误".to_string()))
                    };
                }
                Ok(None) => {
                    if start.elapsed() >= self.timeout {
                        kill_process_tree(pid, &mut child);
                        return Err(format!(
                            "平台 Worker 执行超过 {} 秒已强杀进程树，避免挂起或僵尸进程残留",
                            self.timeout.as_secs()
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => {
                    kill_process_tree(pid, &mut child);
                    return Err(format!("轮询平台 Worker 状态失败：{e}"));
                }
            }
        }
    }
}

fn kill_process_tree(_pid: u32, child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &_pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

impl PlatformWorker for SubprocessPlatformWorker {
    fn inspect_env(
        &self,
        required_fonts: &[String],
        preferred_engine: &str,
    ) -> Result<EnvInspectResult, String> {
        let val = self.invoke_raw(&json!({
            "cmd": "inspect_env",
            "required_fonts": required_fonts,
            "preferred_engine": preferred_engine
        }))?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    fn install_user_fonts(
        &self,
        source_dir: &Path,
        required_fonts: &[String],
    ) -> Result<FontInstallResult, String> {
        let val = self.invoke_raw(&json!({
            "cmd": "install_user_fonts",
            "source_dir": source_dir.to_string_lossy(),
            "required_fonts": required_fonts
        }))?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    fn convert_doc_to_docx(
        &self,
        doc_path: &Path,
        dest_docx_path: &Path,
        preferred_engine: &str,
    ) -> Result<(), String> {
        self.invoke_raw(&json!({
            "cmd": "convert_doc_to_docx",
            "doc_path": doc_path.to_string_lossy(),
            "dest_docx_path": dest_docx_path.to_string_lossy(),
            "preferred_engine": preferred_engine
        }))?;
        Ok(())
    }

    fn export_docx_to_pdf(
        &self,
        docx_path: &Path,
        dest_pdf_path: &Path,
        preferred_engine: &str,
    ) -> Result<PdfExportMeta, String> {
        let val = self.invoke_raw(&json!({
            "cmd": "export_docx_to_pdf",
            "docx_path": docx_path.to_string_lossy(),
            "dest_pdf_path": dest_pdf_path.to_string_lossy(),
            "preferred_engine": preferred_engine
        }))?;
        serde_json::from_value(val).map_err(|e| e.to_string())
    }

    fn render_excel_to_images(
        &self,
        excel_path: &Path,
        out_dir: &Path,
        preferred_engine: &str,
    ) -> Result<Vec<PathBuf>, String> {
        let val = self.invoke_raw(&json!({
            "cmd": "render_excel_to_images",
            "excel_path": excel_path.to_string_lossy(),
            "out_dir": out_dir.to_string_lossy(),
            "preferred_engine": preferred_engine
        }))?;
        let paths: Vec<String> = serde_json::from_value(val["images"].clone())
            .map_err(|e| e.to_string())?;
        Ok(paths.into_iter().map(PathBuf::from).collect())
    }
}
