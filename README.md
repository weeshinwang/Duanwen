# 端文（Duanwen）

> **面向企事业单位离线办公环境的公文自动化排版桌面软件。**
> 采用 **Electron + Rust Sidecar** 跨环境高适配架构，提供「左控（纯净四栏）+ 右纸（流式 A4 / 真实分页双视图）」交互体验，严守「**内容零增删**」与「**零网络外联**」两条底线。

![端文标准横版图文组合](assets/brand/duanwen-lockup-light-16x9.png)

## 基础信息

| 字段 | 定稿内容 |
| :--- | :--- |
| **中文名称** | 端文 |
| **英文名称** | Duanwen |
| **安装包与工程包命名** | `Duanwen-Setup.exe` / `Duanwen-Portable.zip` / `*.gdoc` |
| **基准规范预设** | `BY/XZ-41-A-2020`（公司公文处理工作细则）、`GB/T 9704-2012`（党政机关公文格式）、`中办发〔2012〕14号` |
| **目标运行环境** | 企事业单位杂牌内网机（精简 Win10 LTSC / Win11 / 云桌面 VDI / 国产信创麒麟与统信，免管理员权限、断网可用、默认适配 WPS 验收） |
| **核心技术栈** | **Electron（桌面外壳与 React/TS/Tailwind 界面）+ Rust（`duanwen-core` Sidecar 无头核心与平台 Worker）** |
| **架构归档版本** | `ADR-0001 v1.2`（2026-12-23，Electron + Rust Sidecar / 纯净四栏 / 可移动版记 / 内容零增删） |

## v1.2 核心设计原则与演进

1. **Electron + Rust Sidecar 跨环境架构**：规避老旧内网 Win10 缺 WebView2、信创 `WebKitGTK` 碎片化及云桌面白屏风险；内置 `disableHardwareAcceleration` 退避与 `onBeforeRequest` 零外联拦截；Stdio NDJSON 协议零 ABI 耦合。
2. **P0 内容零增删不变量（Zero Content Mutation Invariant）**：自动排版仅修改版面与样式属性，严禁在未经用户显式操作的前提下删除、新增、截断或篡改源文档中的任何实质内容；阶段 6.5 内容完整性守卫以 Fail-Closed 机制强制校验 SHA-256 字符流、图片资产、表格、公式与透传节点。
3. **左控纯净四栏 + 右纸双视图 & 可移动版记**：左侧拆分「大纲」「体检」「版式」「附件」四栏；右侧默认流式 A4 公文纸 + 纸外分组角色下拉胶囊，支持一键切换本机 COM 真实分页预览；版记建模为可自由移动结构块 `FooterStampBlock`，支持置于“通知末尾/文档中部”并自动衔接下一页分节符。

## 仓库目录结构

```text
Duanwen/
├── README.md                                  # 项目总览（v1.2）
├── Cargo.toml                                 # Rust Workspace 配置（初始骨架）
├── crates/
│   └── duanwen-core/
│       └── src/
│           ├── ir.rs                          # v1.2 语义 IR（含 RawPassthroughBlock 与 FooterStampBlock）
│           ├── classifier.rs                  # BlockClassifier Trait 扩展契约
│           └── integrity.rs                   # 阶段 6.5 内容完整性守卫骨架
├── docs/
│   ├── adr/
│   │   └── ADR-0001-global-architecture.md    # ADR-0001 v1.2 全局架构决策记录
│   ├── BRAND.md                               # 品牌视觉规范、标准色板与标识使用准则
│   ├── DATA_MODEL.md                          # .gdoc 工程包结构、v1.2 IR Schema、规范预设与 NDJSON IPC 协议
│   └── MONOREPO_ARCHITECTURE.md               # Monorepo 目录规划与 Rust 核心骨架文档
├── schemas/
│   ├── manifest.v1.2.schema.json              # .gdoc manifest.json v1.2 JSON Schema（当前生效）
│   ├── manifest.v1.1.schema.json              # .gdoc manifest.json v1.1 JSON Schema（历史归档）
│   └── profiles.builtin.json                  # 内置规范预设 v1.2（BY/XZ-41-A-2020 与 GB/T 9704-2012）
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
* **数据模型与 IPC 协议**：[`docs/DATA_MODEL.md`](docs/DATA_MODEL.md)
* **Monorepo 与 Rust 骨架**：[`docs/MONOREPO_ARCHITECTURE.md`](docs/MONOREPO_ARCHITECTURE.md)
* **JSON Schema / Profile 源文件**：[`schemas/manifest.v1.2.schema.json`](schemas/manifest.v1.2.schema.json)、[`schemas/profiles.builtin.json`](schemas/profiles.builtin.json)
