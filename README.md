# 端文（Duanwen）

> **面向企事业单位 Windows 离线办公环境的公文自动化排版桌面软件。**
> 拖入源文件 → 语义精校少量异常项 → 一键输出合规 `.docx` / PDF / 规范附件包，严守「**内容零增删**」与「**零网络外联**」两条底线。

![端文标准横版图文组合](assets/brand/duanwen-lockup-light-16x9.png)

## 基础信息

| 字段 | 定稿内容 |
| :--- | :--- |
| **中文名称** | 端文 |
| **英文名称** | Duanwen |
| **安装包与工程包命名** | `Duanwen-Setup.exe` / `Duanwen-Portable.zip` / `*.gdoc` |
| **基准规范预设** | `BY/XZ-41-A-2020`（公司公文处理工作细则）、`GB/T 9704-2012`（党政机关公文格式）、`中办发〔2012〕14号` |
| **目标运行环境** | 企业内网 Windows 办公机（断网可用、免管理员权限安装、默认 WPS 验收） |
| **核心技术栈** | Tauri 2 + Rust 原生解析/OOXML 引擎 + React / TypeScript / Tailwind CSS |
| **架构归档版本** | `ADR-0001 v1.1`（2026-12-23，已合入 AMD-01 内容零增删原则） |

## 核心设计原则

1. **P0 内容零增删不变量（Zero Content Mutation Invariant）**：自动排版仅修改版面与样式属性，严禁在未经用户显式操作的前提下删除、新增、截断或篡改源文档中的任何实质内容；阶段 6.5 内容完整性守卫以 Fail-Closed 机制强制校验 SHA-256 字符流、图片资产、表格、公式与透传节点。
2. **100% 本地离线与确定性输出**：纯 Rust 原生解析与 OOXML 拼装，零 AI 幻觉、零网络外联、结果可复现；安装包零商业字体、免管理员权限安装，按需通过 30 秒超时隔离 COM Worker 调用本机 WPS/Office。
3. **极简三步流与规范数据驱动**：导入源文件 → 语义精校低置信度项 → 一键导出合规 `.docx` / PDF / 规范附件包；规范预设通过 JSON/TOML Profile 与核心引擎解耦。

## 仓库目录结构

```text
Duanwen/
├── README.md                                  # 项目总览
├── docs/
│   ├── adr/
│   │   └── ADR-0001-global-architecture.md    # ADR-0001 v1.1 全局架构决策记录（Q1–Q19、七阶段管线与风险矩阵）
│   ├── BRAND.md                               # 品牌视觉规范、标准色板与标识使用准则
│   └── DATA_MODEL.md                          # .gdoc 工程包结构、核心 IR Schema 与内置规范预设文档
├── schemas/
│   ├── manifest.v1.1.schema.json              # .gdoc manifest.json v1.1 JSON Schema
│   └── profiles.builtin.json                  # 内置规范预设（BY/XZ-41-A-2020 与 GB/T 9704-2012）
└── assets/
    └── brand/
        ├── duanwen-logo-icon.png              # 主应用图标（1:1 透明底）
        ├── duanwen-lockup-light-16x9.png      # 标准横版图文组合（16:9 浅色底）
        ├── duanwen-splash-dark-16x9.png       # 桌面启动页与内网横幅（16:9 深色底）
        ├── duanwen-manual-cover-3x4.png       # 使用手册与讲义封面（3:4 竖版）
        └── duanwen.ico                        # Windows 多分辨率桌面图标（16–256px）
```

## 权威文档索引

* **架构决策记录**：[`docs/adr/ADR-0001-global-architecture.md`](docs/adr/ADR-0001-global-architecture.md)
* **品牌视觉规范**：[`docs/BRAND.md`](docs/BRAND.md)
* **数据模型与规范预设**：[`docs/DATA_MODEL.md`](docs/DATA_MODEL.md)
* **JSON Schema / Profile 源文件**：[`schemas/manifest.v1.1.schema.json`](schemas/manifest.v1.1.schema.json)、[`schemas/profiles.builtin.json`](schemas/profiles.builtin.json)
