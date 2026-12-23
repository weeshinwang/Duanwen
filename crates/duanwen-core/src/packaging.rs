use crate::ir::AttachmentItem;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// 生成规范命名附件文件名：`附件1_<标题>.<ext>`
pub fn renamed_attachment_filename(item: &AttachmentItem) -> String {
    let ext = Path::new(&item.asset_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("bin");
    let safe_title: String = item
        .title
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    format!("附件{}_{}.{}", item.order_index, safe_title, ext)
}

/// 模式 2：正文 .docx + 同级规范命名附件目录
pub fn write_renamed_attachment_folder(
    main_docx: &Path,
    attachments: &[AttachmentItem],
    session_dir: &Path,
) -> Result<PathBuf, std::io::Error> {
    let stem = main_docx
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("公文");
    let parent = main_docx
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let folder = parent.join(format!("{stem}_附件"));
    std::fs::create_dir_all(&folder)?;

    for item in attachments {
        let src = session_dir.join(&item.asset_path);
        if src.is_file() {
            let dest = folder.join(renamed_attachment_filename(item));
            std::fs::copy(src, dest)?;
        }
    }
    Ok(folder)
}

/// 模式 3：正文 .docx + 全部规范命名附件打包为单个交付 ZIP
pub fn write_delivery_zip(
    main_docx: &Path,
    attachments: &[AttachmentItem],
    session_dir: &Path,
) -> Result<PathBuf, std::io::Error> {
    let stem = main_docx
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("公文");
    let parent = main_docx
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let zip_path = parent.join(format!("{stem}_规范交付包.zip"));

    let file = File::create(&zip_path)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let main_name = main_docx
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("正文.docx");
    zip.start_file(main_name, opts)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    zip.write_all(&std::fs::read(main_docx)?)?;

    for item in attachments {
        let src = session_dir.join(&item.asset_path);
        if src.is_file() {
            let name = renamed_attachment_filename(item);
            zip.start_file(name, opts)
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            zip.write_all(&std::fs::read(src)?)?;
        }
    }

    zip.finish()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(zip_path)
}
