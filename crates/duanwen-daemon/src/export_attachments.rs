use duanwen_core::attachments::{excel_to_word_table_xml, sha256_file};
use duanwen_core::ir::{AttachmentEmbedMode, AttachmentItem, OfficialDocumentIR};
use duanwen_core::ooxml::attachments_render::{
    resolve_attachment_layout, PreparedAttachment, PreparedAttachmentContent, PreparedImage,
};
use duanwen_core::packaging::{write_delivery_zip, write_renamed_attachment_folder};
use duanwen_core::platform::PlatformWorker;
use duanwen_core::profile::RegulationProfile;
use std::path::{Path, PathBuf};

pub struct PreparedExportAttachments {
    pub embedded: Vec<PreparedAttachment>,
    pub standalone_items: Vec<AttachmentItem>,
    pub warnings: Vec<String>,
}

/// 根据 packageMode 与每条附件的 embedMode 准备合并附件或降级独立附件
pub fn prepare_attachments_for_merged_export<W: PlatformWorker>(
    worker: &W,
    ir: &OfficialDocumentIR,
    profile: &RegulationProfile,
    session_dir: Option<&Path>,
) -> PreparedExportAttachments {
    let mut embedded = Vec::new();
    let mut standalone_items = Vec::new();
    let mut warnings = Vec::new();

    if ir.export_options.package_mode != "merged_single_doc" || ir.attachments.is_empty() {
        return PreparedExportAttachments {
            embedded,
            standalone_items,
            warnings,
        };
    }

    let Some(sdir) = session_dir else {
        warnings.push("缺少会话目录，附件已跳过合并并保留在独立列表中".to_string());
        return PreparedExportAttachments {
            embedded,
            standalone_items: ir.attachments.clone(),
            warnings,
        };
    };

    let preferred = ir.export_options.com_engine_priority.as_str();
    for item in &ir.attachments {
        let src_path = sdir.join(&item.asset_path);
        if !src_path.is_file() {
            warnings.push(format!("附件「{}」源文件缺失，已跳过合并", item.title));
            continue;
        }
        let (landscape, use_rotated_90_margin) = resolve_attachment_layout(item, profile);

        match item.embed_mode {
            AttachmentEmbedMode::NativeWordTable
                if matches!(item.file_type.as_str(), "xlsx" | "xls") =>
            {
                match excel_to_word_table_xml(&src_path) {
                    Ok((table_xml, cell_texts)) => {
                        embedded.push(PreparedAttachment {
                            order_index: item.order_index,
                            title: item.title.clone(),
                            landscape,
                            use_rotated_90_margin,
                            content: PreparedAttachmentContent::NativeWordTable {
                                table_xml,
                                cell_texts,
                            },
                        });
                    }
                    Err(err) => {
                        warnings.push(format!(
                            "附件「{}」转原生表格失败，已自动降级为独立规范命名附件：{err}",
                            item.title
                        ));
                        standalone_items.push(item.clone());
                    }
                }
            }
            AttachmentEmbedMode::ComHdImage if item.file_type == "image" => {
                match build_prepared_image(&src_path) {
                    Ok(img) => {
                        embedded.push(PreparedAttachment {
                            order_index: item.order_index,
                            title: item.title.clone(),
                            landscape,
                            use_rotated_90_margin,
                            content: PreparedAttachmentContent::Images(vec![img]),
                        });
                    }
                    Err(err) => {
                        warnings.push(format!("附件「{}」读取图片失败，已降级为独立文件：{err}", item.title));
                        standalone_items.push(item.clone());
                    }
                }
            }
            AttachmentEmbedMode::ComHdImage
                if matches!(item.file_type.as_str(), "xlsx" | "xls") =>
            {
                let tmp_dir = std::env::temp_dir()
                    .join(format!("duanwen_excel_img_{}", uuid::Uuid::new_v4()));
                let _ = std::fs::create_dir_all(&tmp_dir);
                match worker.render_excel_to_images(&src_path, &tmp_dir, preferred) {
                    Ok(paths) if !paths.is_empty() => {
                        let mut imgs = Vec::new();
                        for p in paths {
                            if let Ok(im) = build_prepared_image(&p) {
                                imgs.push(im);
                            }
                        }
                        let _ = std::fs::remove_dir_all(&tmp_dir);
                        if imgs.is_empty() {
                            warnings.push(format!(
                                "附件「{}」高清图渲染结果为空，已自动降级为独立规范命名附件",
                                item.title
                            ));
                            standalone_items.push(item.clone());
                        } else {
                            embedded.push(PreparedAttachment {
                                order_index: item.order_index,
                                title: item.title.clone(),
                                landscape,
                                use_rotated_90_margin,
                                content: PreparedAttachmentContent::Images(imgs),
                            });
                        }
                    }
                    Ok(_) => {
                        let _ = std::fs::remove_dir_all(&tmp_dir);
                        warnings.push(format!(
                            "附件「{}」未生成高清图，已自动降级为独立规范命名附件",
                            item.title
                        ));
                        standalone_items.push(item.clone());
                    }
                    Err(err) => {
                        let _ = std::fs::remove_dir_all(&tmp_dir);
                        warnings.push(format!(
                            "附件「{}」转高清图失败，已自动降级为独立规范命名附件：{err}",
                            item.title
                        ));
                        standalone_items.push(item.clone());
                    }
                }
            }
            _ => {
                standalone_items.push(item.clone());
            }
        }
    }

    PreparedExportAttachments {
        embedded,
        standalone_items,
        warnings,
    }
}

/// 按 packageMode 生成同级规范命名附件目录或交付 ZIP
pub fn finalize_package_artifacts(
    ir: &OfficialDocumentIR,
    main_docx: &Path,
    session_dir: Option<&Path>,
    standalone_from_merged: &[AttachmentItem],
) -> Result<Option<PathBuf>, std::io::Error> {
    let Some(sdir) = session_dir else {
        return Ok(None);
    };
    match ir.export_options.package_mode.as_str() {
        "main_doc_plus_renamed_folder" => {
            if ir.attachments.is_empty() {
                return Ok(None);
            }
            write_renamed_attachment_folder(main_docx, &ir.attachments, sdir).map(Some)
        }
        "main_doc_plus_zip" => write_delivery_zip(main_docx, &ir.attachments, sdir).map(Some),
        _ => {
            if standalone_from_merged.is_empty() {
                Ok(None)
            } else {
                write_renamed_attachment_folder(main_docx, standalone_from_merged, sdir).map(Some)
            }
        }
    }
}

fn build_prepared_image(path: &Path) -> Result<PreparedImage, std::io::Error> {
    let bytes = std::fs::read(path)?;
    let sha256 = sha256_file(path)?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    Ok(PreparedImage { bytes, ext, sha256 })
}
