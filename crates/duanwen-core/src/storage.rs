use crate::ingest::default_session_dir;
use crate::ir::OfficialDocumentIR;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("文件系统错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("工程包压缩或解压失败：{0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("清单数据格式无效：{0}")]
    Json(#[from] serde_json::Error),
    #[error("不支持的工程包清单版本：{0}")]
    UnsupportedSchemaVersion(String),
    #[error("工程包包含非法路径：{0}")]
    UnsafePath(String),
}

pub struct GdocOpenResult {
    pub ir: OfficialDocumentIR,
    pub session_dir: PathBuf,
}

/// 将 IR 与会话目录中的 assets/、fragments/ 打包为自包含 .gdoc ZIP 快照（原子写入）
pub fn save_gdoc_snapshot(
    ir: &OfficialDocumentIR,
    session_dir: Option<&Path>,
    dest_path: &Path,
) -> Result<(), StorageError> {
    let parent = dest_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;

    let temp_path = parent.join(format!(".duanwen_snap_{}.gdoc", Uuid::new_v4()));
    let write_res = write_gdoc_zip(ir, session_dir, &temp_path);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&temp_path);
        return Err(e);
    }

    if dest_path.exists() {
        let _ = std::fs::remove_file(dest_path);
    }
    if let Err(e) = std::fs::rename(&temp_path, dest_path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(StorageError::Io(e));
    }
    Ok(())
}

fn write_gdoc_zip(
    ir: &OfficialDocumentIR,
    session_dir: Option<&Path>,
    dest: &Path,
) -> Result<(), StorageError> {
    let file = File::create(dest)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let manifest_json = serde_json::to_string_pretty(ir)?;
    zip.start_file("manifest.json", opts)?;
    zip.write_all(manifest_json.as_bytes())?;

    if let Some(base) = session_dir {
        for sub in ["assets", "fragments"] {
            let sub_dir = base.join(sub);
            if sub_dir.is_dir() {
                add_dir_recursive(&mut zip, base, &sub_dir, opts)?;
            }
        }
    }

    zip.finish()?;
    Ok(())
}

fn add_dir_recursive(
    zip: &mut ZipWriter<File>,
    root: &Path,
    dir: &Path,
    opts: SimpleFileOptions,
) -> Result<(), StorageError> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            add_dir_recursive(zip, root, &path, opts)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|_| StorageError::UnsafePath(path.to_string_lossy().into_owned()))?;
            let zip_name = rel.to_string_lossy().replace('\\', "/");
            let bytes = std::fs::read(&path)?;
            zip.start_file(zip_name, opts)?;
            zip.write_all(&bytes)?;
        }
    }
    Ok(())
}

/// 打开自包含 .gdoc ZIP 快照并解压 assets/ 与 fragments/ 到独立会话目录
pub fn open_gdoc_snapshot(
    gdoc_path: &Path,
    session_dir_override: Option<PathBuf>,
) -> Result<GdocOpenResult, StorageError> {
    let file = File::open(gdoc_path)?;
    let mut archive = ZipArchive::new(file)?;

    let mut manifest_str = String::new();
    archive
        .by_name("manifest.json")?
        .read_to_string(&mut manifest_str)?;
    let ir: OfficialDocumentIR = serde_json::from_str(&manifest_str)?;
    if ir.schema_version != "1.2.0" {
        return Err(StorageError::UnsupportedSchemaVersion(ir.schema_version));
    }

    let session_dir = session_dir_override.unwrap_or_else(|| default_session_dir(&ir.doc_id));
    std::fs::create_dir_all(&session_dir)?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if name == "manifest.json" || entry.is_dir() {
            continue;
        }
        let rel = Path::new(&name);
        if rel
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
        {
            return Err(StorageError::UnsafePath(name));
        }
        let out_path = session_dir.join(rel);
        if let Some(p) = out_path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        std::fs::write(&out_path, &buf)?;
    }

    Ok(GdocOpenResult { ir, session_dir })
}
