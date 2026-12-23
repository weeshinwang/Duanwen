# 端文（Duanwen）· 数据模型、规范预设与 IPC 协议（v1.2）

> 本页同步收录 `.gdoc` 自包含工程包结构、核心 IR Schema（`schemas/manifest.v1.2.schema.json`，已包含可移动版记块 `FooterStampBlock`）、内置规范预设（`schemas/profiles.builtin.json`）及 Electron ↔ Rust Sidecar 通信契约。

## 一、自包含 `.gdoc` ZIP 工程包结构

```text
<document>.gdoc (ZIP)
├── manifest.json                 # 符合下方 v1.2 Schema 的完整语义 IR
├── assets/
│   ├── images/<sha256>.<ext>     # 正文内嵌插图与图片类文后附件副本
│   └── attachments/<id>_<name>   # Excel / PDF 等原始文后附件副本
└── fragments/
    ├── tbl_<block_id>.xml        # 正文原生表格 XML 片段
    ├── omml_<block_id>.xml       # OMML 数学公式 XML 片段
    └── raw_<block_id>.xml        # RawPassthroughBlock 未建模节点原样透传片段
```

## 二、Electron ↔ Rust Sidecar 最小 NDJSON IPC 协议

Electron 主进程启动时拉起 `duanwen-daemon`，双方通过 `stdin/stdout` 逐行传输 JSON-RPC 2.0：

| Method | 方向 | 职责 |
| :--- | :--- | :--- |
| `env.inspect` | Main → Daemon | 调平台 Worker 执行 DirectWrite 精确查字 + WPS/Office COM 探测 |
| `doc.ingest` | Main → Daemon | 解析 `.docx`/`.txt`/`.md`/剪贴板，落盘 `.gdoc` 会话包，计算 `sourceFingerprint` 并返回初始 IR |
| `doc.save_snapshot` | Main → Daemon | 将前端精校后的 IR 写回会话草稿或打包导出 `.gdoc` |
| `doc.export` | Main → Daemon | 执行阶段 6 OOXML 拼装 + **阶段 6.5 完整性守卫** + 按需拉起 30s 超时 COM Worker 输出 PDF/高清表图 |
| `doc.preview_pages` | Main → Daemon | 触发隔离 COM Worker 输出临时 PDF 供「真实分页预览」渲染并回传总页数（含奇数页提示） |
| `font.install_user` | Main → Daemon | 从企业外置目录免管理员安装缺失国标字体至当前用户字库并复检 |

## 三、核心 IR Schema（`manifest.v1.2.schema.json`）

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://local.duanwen/schemas/manifest.v1.2.json",
  "title": "DuanwenOfficialDocumentIR",
  "type": "object",
  "required": [
    "schemaVersion",
    "docId",
    "profileId",
    "integrityPolicy",
    "sourceFingerprint",
    "userExplicitEditsCount",
    "metadata",
    "headerBlock",
    "bodyBlocks",
    "reviewFixes",
    "attachments",
    "exportOptions"
  ],
  "properties": {
    "schemaVersion": {
      "type": "string",
      "const": "1.2.0"
    },
    "docId": {
      "type": "string",
      "format": "uuid"
    },
    "profileId": {
      "type": "string",
      "description": "引用的规范预设 ID，例如 by-xz-41-a-2020 或 gbt-9704-2012"
    },
    "incognito": {
      "type": "boolean",
      "default": false
    },
    "integrityPolicy": {
      "type": "object",
      "description": "P0 内容零增删强制不变量配置",
      "required": [
        "strictNoContentMutation",
        "allowStripLeadingLayoutIndent",
        "autoApplyReviewFixes",
        "onUnrecognizedNode"
      ],
      "properties": {
        "strictNoContentMutation": {
          "type": "boolean",
          "const": true
        },
        "allowStripLeadingLayoutIndent": {
          "type": "boolean",
          "default": true
        },
        "autoApplyReviewFixes": {
          "type": "boolean",
          "const": false
        },
        "onUnrecognizedNode": {
          "type": "string",
          "enum": [
            "passthrough_or_block"
          ],
          "default": "passthrough_or_block"
        }
      }
    },
    "sourceFingerprint": {
      "type": "object",
      "description": "源文档导入瞬间计算的内容指纹，供阶段 6.5 内容完整性守卫强制核验",
      "required": [
        "visibleCharSha256",
        "visibleCharCount",
        "imageAssetHashes",
        "tableCellTextSha256",
        "tableCount",
        "formulaCount",
        "passthroughNodeCount"
      ],
      "properties": {
        "visibleCharSha256": {
          "type": "string"
        },
        "visibleCharCount": {
          "type": "integer",
          "minimum": 0
        },
        "imageAssetHashes": {
          "type": "array",
          "items": {
            "type": "string"
          }
        },
        "tableCellTextSha256": {
          "type": "string"
        },
        "tableCount": {
          "type": "integer",
          "minimum": 0
        },
        "formulaCount": {
          "type": "integer",
          "minimum": 0
        },
        "passthroughNodeCount": {
          "type": "integer",
          "minimum": 0
        }
      }
    },
    "userExplicitEditsCount": {
      "type": "integer",
      "minimum": 0,
      "default": 0,
      "description": "用户手动显式改动字面/附件/表单的次数；为 0 时要求与源指纹 100% 严格零差异"
    },
    "metadata": {
      "type": "object",
      "required": [
        "sourceType",
        "createdAt",
        "updatedAt"
      ],
      "properties": {
        "sourceType": {
          "type": "string",
          "enum": [
            "docx",
            "doc_converted",
            "txt",
            "md",
            "clipboard"
          ]
        },
        "originalFileName": {
          "type": [
            "string",
            "null"
          ]
        },
        "createdAt": {
          "type": "string",
          "format": "date-time"
        },
        "updatedAt": {
          "type": "string",
          "format": "date-time"
        }
      }
    },
    "headerBlock": {
      "type": "object",
      "description": "结构化版头元数据表单（GB/T 9704-2012 启用，未经用户主动开启与填写绝不自动插入文本）",
      "required": [
        "enabled"
      ],
      "properties": {
        "enabled": {
          "type": "boolean",
          "default": false
        },
        "templateId": {
          "type": [
            "string",
            "null"
          ],
          "description": "复用的单位红头预设 ID"
        },
        "copyNumber": {
          "type": [
            "string",
            "null"
          ],
          "description": "份号，如 000001"
        },
        "securityLevel": {
          "type": [
            "string",
            "null"
          ],
          "description": "密级和保密期限，如 秘密★1年"
        },
        "urgency": {
          "type": [
            "string",
            "null"
          ],
          "description": "紧急程度，如 特急 / 加急"
        },
        "issuingOrgBanner": {
          "type": [
            "string",
            "null"
          ],
          "description": "发文机关标志（红头字样）"
        },
        "docNumber": {
          "type": [
            "string",
            "null"
          ],
          "description": "发文字号，如 ××发〔2026〕12号"
        },
        "signatory": {
          "type": [
            "string",
            "null"
          ],
          "description": "签发人（上行文用）"
        }
      }
    },
    "bodyBlocks": {
      "type": "array",
      "description": "文档主体流：支持正文段落、内嵌非文本元素、未知节点原样透传以及可自由移动的版记块",
      "items": {
        "oneOf": [
          {
            "$ref": "#/$defs/TextBlock"
          },
          {
            "$ref": "#/$defs/EmbeddedTableBlock"
          },
          {
            "$ref": "#/$defs/EmbeddedImageBlock"
          },
          {
            "$ref": "#/$defs/EmbeddedFormulaBlock"
          },
          {
            "$ref": "#/$defs/RawPassthroughBlock"
          },
          {
            "$ref": "#/$defs/FooterStampBlock"
          }
        ]
      }
    },
    "reviewFixes": {
      "type": "array",
      "description": "只读规范体检建议；绝不静默应用，仅用户显式逐条点击采纳后生效",
      "items": {
        "$ref": "#/$defs/ReviewFix"
      }
    },
    "attachments": {
      "type": "array",
      "description": "独立文后附件池；仅在用户主动添加/编辑时与正文附件说明同步",
      "items": {
        "$ref": "#/$defs/AttachmentItem"
      }
    },
    "exportOptions": {
      "type": "object",
      "required": [
        "packageMode",
        "emitNativeNumbering",
        "generatePdf",
        "comEnginePriority"
      ],
      "properties": {
        "packageMode": {
          "type": "string",
          "enum": [
            "merged_single_doc",
            "main_doc_plus_renamed_folder",
            "main_doc_plus_zip"
          ]
        },
        "emitNativeNumbering": {
          "type": "boolean",
          "default": false
        },
        "generatePdf": {
          "type": "boolean",
          "default": false
        },
        "comEnginePriority": {
          "type": "string",
          "enum": [
            "wps_first",
            "office_first"
          ],
          "default": "wps_first"
        }
      }
    }
  },
  "$defs": {
    "InlineSpan": {
      "type": "object",
      "required": [
        "start",
        "end",
        "kind"
      ],
      "properties": {
        "start": {
          "type": "integer",
          "minimum": 0
        },
        "end": {
          "type": "integer",
          "minimum": 1
        },
        "kind": {
          "type": "string",
          "enum": [
            "leadBold",
            "inlineBold",
            "sup",
            "sub"
          ]
        }
      }
    },
    "BlockDiagnostic": {
      "type": "object",
      "required": [
        "code",
        "severity",
        "message"
      ],
      "properties": {
        "code": {
          "type": "string",
          "enum": [
            "LOW_CONFIDENCE_ROLE",
            "SKIPPED_NUMBERING",
            "DUPLICATE_NUMBERING",
            "HIERARCHY_JUMP",
            "HEADING_BODY_MERGED",
            "TRAILING_PUNCTUATION_ON_HEADING",
            "UNCACHED_EXCEL_FORMULA",
            "UNACCEPTED_TRACK_CHANGES"
          ]
        },
        "severity": {
          "type": "string",
          "enum": [
            "warning",
            "info"
          ]
        },
        "message": {
          "type": "string"
        }
      }
    },
    "TextBlock": {
      "type": "object",
      "required": [
        "id",
        "kind",
        "role",
        "content",
        "spans",
        "confidence",
        "userConfirmed"
      ],
      "properties": {
        "id": {
          "type": "string"
        },
        "kind": {
          "const": "text"
        },
        "role": {
          "type": "string",
          "enum": [
            "body",
            "h1",
            "h2",
            "h3",
            "h4",
            "numbered_point",
            "dash_point",
            "attachment_list",
            "figure_caption",
            "table_caption",
            "doc_type",
            "main_title",
            "subtitle",
            "author_org",
            "doc_date_header",
            "addressee",
            "signature_org",
            "signature_date",
            "postscript"
          ]
        },
        "numbering": {
          "type": [
            "object",
            "null"
          ],
          "required": [
            "marker",
            "sequenceIndex",
            "sourceFormat"
          ],
          "properties": {
            "marker": {
              "type": "string"
            },
            "sequenceIndex": {
              "type": [
                "integer",
                "null"
              ],
              "minimum": 1
            },
            "sourceFormat": {
              "type": "string",
              "enum": [
                "plain_text",
                "word_numPr"
              ]
            }
          }
        },
        "content": {
          "type": "string"
        },
        "spans": {
          "type": "array",
          "items": {
            "$ref": "#/$defs/InlineSpan"
          }
        },
        "confidence": {
          "type": "number",
          "minimum": 0,
          "maximum": 1
        },
        "userConfirmed": {
          "type": "boolean",
          "default": false
        },
        "diagnostics": {
          "type": "array",
          "default": [],
          "items": {
            "$ref": "#/$defs/BlockDiagnostic"
          }
        }
      }
    },
    "EmbeddedTableBlock": {
      "type": "object",
      "required": [
        "id",
        "kind",
        "fragmentPath",
        "rows",
        "cols",
        "normalizeStyle"
      ],
      "properties": {
        "id": {
          "type": "string"
        },
        "kind": {
          "const": "embedded_table"
        },
        "fragmentPath": {
          "type": "string"
        },
        "rows": {
          "type": "integer",
          "minimum": 1
        },
        "cols": {
          "type": "integer",
          "minimum": 1
        },
        "previewSummary": {
          "type": "string"
        },
        "normalizeStyle": {
          "type": "boolean",
          "default": true
        },
        "captionBlockId": {
          "type": [
            "string",
            "null"
          ]
        }
      }
    },
    "EmbeddedImageBlock": {
      "type": "object",
      "required": [
        "id",
        "kind",
        "assetPath",
        "widthPx",
        "heightPx",
        "fitToTextWidth"
      ],
      "properties": {
        "id": {
          "type": "string"
        },
        "kind": {
          "const": "embedded_image"
        },
        "assetPath": {
          "type": "string"
        },
        "widthPx": {
          "type": "integer",
          "minimum": 1
        },
        "heightPx": {
          "type": "integer",
          "minimum": 1
        },
        "fitToTextWidth": {
          "type": "boolean",
          "default": true
        },
        "captionBlockId": {
          "type": [
            "string",
            "null"
          ]
        }
      }
    },
    "EmbeddedFormulaBlock": {
      "type": "object",
      "required": [
        "id",
        "kind",
        "fragmentPath"
      ],
      "properties": {
        "id": {
          "type": "string"
        },
        "kind": {
          "const": "embedded_formula"
        },
        "fragmentPath": {
          "type": "string"
        },
        "previewText": {
          "type": "string"
        }
      }
    },
    "RawPassthroughBlock": {
      "type": "object",
      "description": "未专门建模的 OOXML 元素原样透传块，确保内容零丢失",
      "required": [
        "id",
        "kind",
        "ooxmlTag",
        "fragmentPath",
        "relatedAssets"
      ],
      "properties": {
        "id": {
          "type": "string"
        },
        "kind": {
          "const": "raw_passthrough"
        },
        "ooxmlTag": {
          "type": "string"
        },
        "fragmentPath": {
          "type": "string"
        },
        "relatedAssets": {
          "type": "array",
          "items": {
            "type": "string"
          }
        },
        "summary": {
          "type": "string"
        }
      }
    },
    "FooterStampBlock": {
      "type": "object",
      "description": "可随文档流自由移动的版记块，支持置于通知末尾（文档中部）或整篇公文最末页",
      "required": [
        "id",
        "kind",
        "enabled",
        "insertSectionBreakAfter"
      ],
      "properties": {
        "id": {
          "type": "string"
        },
        "kind": {
          "const": "footer_stamp"
        },
        "enabled": {
          "type": "boolean",
          "default": true
        },
        "ccOrg": {
          "type": [
            "string",
            "null"
          ],
          "description": "抄送机关"
        },
        "printingOrg": {
          "type": [
            "string",
            "null"
          ],
          "description": "印发机关"
        },
        "printingDate": {
          "type": [
            "string",
            "null"
          ],
          "description": "印发日期，如 2026年11月15日"
        },
        "insertSectionBreakAfter": {
          "type": "boolean",
          "default": true,
          "description": "版记位于文档中部时，其后自动插入下一页分节符，确保所附细则/文件另起一页"
        }
      }
    },
    "ReviewFix": {
      "type": "object",
      "required": [
        "fixId",
        "blockId",
        "ruleType",
        "beforeText",
        "afterText",
        "status"
      ],
      "properties": {
        "fixId": {
          "type": "string"
        },
        "blockId": {
          "type": "string"
        },
        "ruleType": {
          "type": "string",
          "enum": [
            "halfwidth_to_fullwidth_parens",
            "doc_year_brackets",
            "strip_heading_trailing_punct",
            "merge_hard_wrap_line",
            "split_heading_and_body",
            "renumber_sequence"
          ]
        },
        "beforeText": {
          "type": "string"
        },
        "afterText": {
          "type": "string"
        },
        "status": {
          "type": "string",
          "enum": [
            "pending",
            "accepted",
            "ignored"
          ]
        }
      }
    },
    "AttachmentItem": {
      "type": "object",
      "required": [
        "id",
        "orderIndex",
        "title",
        "fileType",
        "assetPath",
        "embedMode",
        "orientation"
      ],
      "properties": {
        "id": {
          "type": "string"
        },
        "orderIndex": {
          "type": "integer",
          "minimum": 1
        },
        "title": {
          "type": "string"
        },
        "fileType": {
          "type": "string",
          "enum": [
            "xlsx",
            "xls",
            "image",
            "docx",
            "pdf",
            "other"
          ]
        },
        "assetPath": {
          "type": "string"
        },
        "embedMode": {
          "type": "string",
          "enum": [
            "native_word_table",
            "com_hd_image",
            "standalone_renamed_file"
          ]
        },
        "orientation": {
          "type": "string",
          "enum": [
            "auto",
            "portrait",
            "landscape"
          ],
          "default": "auto"
        },
        "excelMeta": {
          "type": [
            "object",
            "null"
          ],
          "properties": {
            "selectedSheets": {
              "type": "array",
              "items": {
                "type": "string"
              }
            },
            "maxCols": {
              "type": "integer"
            },
            "hasChartsOrDrawings": {
              "type": "boolean"
            },
            "hasUncachedFormulas": {
              "type": "boolean"
            }
          }
        },
        "landscapePageNumberMode": {
          "type": "string",
          "enum": [
            "profile_default",
            "gbt_rotated_90_margin",
            "standard_bottom_outer"
          ],
          "default": "profile_default"
        }
      }
    }
  }
}
```

## 四、内置规范预设（`profiles.builtin.json`）

```json
{
  "schemaVersion": "1.2.0",
  "presets": [
    {
      "profileId": "by-xz-41-a-2020",
      "displayName": "公司内部报告 / 讲义（BY/XZ-41-A-2020）",
      "page": {
        "size": "A4",
        "marginsCm": {
          "top": 3.7,
          "bottom": 3.5,
          "left": 2.8,
          "right": 2.6
        },
        "footerDistanceCm": 2.8,
        "layoutGridMode": "fixedLineSpacing",
        "lineSpacingPt": 28.0
      },
      "requiredFonts": [
        "方正小标宋简体",
        "仿宋_GB2312",
        "楷体_GB2312",
        "黑体",
        "宋体"
      ],
      "latinFont": "Times New Roman",
      "typography": {
        "doc_type": {
          "font": "楷体_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "left",
          "firstLineIndentChars": 0
        },
        "main_title": {
          "font": "方正小标宋简体",
          "sizePt": 22,
          "bold": false,
          "align": "center",
          "firstLineIndentChars": 0
        },
        "author_org": {
          "font": "楷体_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "center",
          "firstLineIndentChars": 0
        },
        "doc_date_header": {
          "font": "楷体_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "center",
          "firstLineIndentChars": 0
        },
        "body": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "justify",
          "firstLineIndentChars": 2
        },
        "numbered_point": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "justify",
          "firstLineIndentChars": 2
        },
        "dash_point": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "justify",
          "firstLineIndentChars": 2
        }
      },
      "headingStyles": {
        "h1": {
          "font": "黑体",
          "sizePt": 16,
          "bold": false,
          "outlineLvl": 0,
          "firstLineIndentChars": 2
        },
        "h2": {
          "font": "楷体_GB2312",
          "sizePt": 16,
          "bold": true,
          "outlineLvl": 1,
          "firstLineIndentChars": 2
        },
        "h3": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": true,
          "outlineLvl": 2,
          "firstLineIndentChars": 2
        },
        "h4": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": true,
          "outlineLvl": 3,
          "firstLineIndentChars": 2
        }
      },
      "headerBlockDefaultEnabled": false,
      "footerStampDefaultEnabled": false,
      "landscapePageNumberMode": "standard_bottom_outer",
      "pageNumber": {
        "font": "宋体",
        "sizePt": 14,
        "format": "—{n}—",
        "mirrorOddEvenOuter": true
      }
    },
    {
      "profileId": "gbt-9704-2012",
      "displayName": "党政机关公文（GB/T 9704-2012）",
      "page": {
        "size": "A4",
        "marginsCm": {
          "top": 3.7,
          "bottom": 3.5,
          "left": 2.8,
          "right": 2.6
        },
        "footerDistanceCm": 2.8,
        "layoutGridMode": "strictDocGrid",
        "linesPerPage": 22,
        "charsPerLine": 28,
        "lineSpacingPt": 28.95
      },
      "requiredFonts": [
        "方正小标宋简体",
        "仿宋_GB2312",
        "楷体_GB2312",
        "黑体",
        "宋体"
      ],
      "latinFont": "Times New Roman",
      "typography": {
        "main_title": {
          "font": "方正小标宋简体",
          "sizePt": 22,
          "bold": false,
          "align": "center",
          "firstLineIndentChars": 0
        },
        "addressee": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "left",
          "firstLineIndentChars": 0
        },
        "body": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "justify",
          "firstLineIndentChars": 2
        },
        "numbered_point": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "justify",
          "firstLineIndentChars": 2
        },
        "dash_point": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "align": "justify",
          "firstLineIndentChars": 2
        }
      },
      "headingStyles": {
        "h1": {
          "font": "黑体",
          "sizePt": 16,
          "bold": false,
          "outlineLvl": 0,
          "firstLineIndentChars": 2
        },
        "h2": {
          "font": "楷体_GB2312",
          "sizePt": 16,
          "bold": false,
          "outlineLvl": 1,
          "firstLineIndentChars": 2
        },
        "h3": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": true,
          "outlineLvl": 2,
          "firstLineIndentChars": 2
        },
        "h4": {
          "font": "仿宋_GB2312",
          "sizePt": 16,
          "bold": false,
          "outlineLvl": 3,
          "firstLineIndentChars": 2
        }
      },
      "headerBlockDefaultEnabled": true,
      "footerStampDefaultEnabled": true,
      "landscapePageNumberMode": "gbt_rotated_90_margin",
      "pageNumber": {
        "font": "宋体",
        "sizePt": 14,
        "format": "— {n} —",
        "mirrorOddEvenOuter": true
      }
    }
  ]
}
```
