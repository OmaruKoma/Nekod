# Nekod

[English](README.md) | **简体中文** | [日本語](README.ja.md)

**Modding games, together.**  
*源码可见的声明式单机游戏修改与模组管理平台 — 以开放统一的 `.nmod` 标准为核心。*

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-38B788.svg)](LICENSE)
[![Release](https://img.shields.io/badge/Release-v1.0.0-111514.svg)](https://github.com/OmaruKoma/Nekod/releases)
[![Mod Bucket](https://img.shields.io/badge/Official_Mods-Nekod--Mods-38B788.svg)](https://github.com/OmaruKoma/Nekod-Mods)

Nekod 将单机游戏修改器、Cheat Engine `.CT` 表格、Unity（BepInEx Mono / IL2CPP）反射模组与 Unreal Engine（RE-UE4SS）Lua 模组统一到一套开放、可审计、可安全回滚的标准格式——**`.nmod`**。你可以在简洁优雅的桌面工作台里集中管理与叠加模组，也可以**一键把任意 Unity / UE4SS `.nmod` 导出为免客户端的独立 `.dll` / `.zip`** 直接分享给任何人。

---

## 为什么做 Nekod？为什么需要 `.nmod`？

当前的单机 Mod 与修改器生态存在四个长期痛点：
- **格式高度碎片化：** 独立 `.exe` 修改器、CE `.CT` 表格、BepInEx `.dll`、UE4SS `.lua`、零散汉化补丁各玩各的，换个引擎就要重装一套管理器、重学一套热键。
- **黑盒风险与脏目录：** 闭源二进制改了什么完全看不见，游戏一更新就静默失效，卸载后还在游戏目录里留一堆残骸。
- **绑定客户端 vs. 缺乏管理：** 强绑客户端会让没装工具的朋友用不了；而散装插件又缺乏统一的热键、状态面板、版本校验与回滚机制。
- **AI 时代的新断层：** AI 已经能够读懂游戏程序集，但如果每次都让 AI 从零手写几百行底层注入代码，既容易写崩、又无法统一校验与安全分享。

**`.nmod` 用一份开放的声明式契约，一次解决这四个问题：**

| 维度 | 传统修改器 / 散装插件 | Nekod + `.nmod` |
| :--- | :--- | :--- |
| **格式统一性** | 割裂（`.exe` / `.CT` / `.dll` / `.lua` 各不相同） | 跨引擎统一的 `.nmod` 标准包，过 JSON Schema 严格校验 |
| **透明与安全** | 黑盒执行，权限与修改点不透明 | 人类可读清单 + `SHA-256` 校验 + **Default-Deny** 权限绑定 `(id, version, sha256)` |
| **回滚与清理** | 手动删文件，容易残留或改坏状态 | 内存按 LIFO 回滚（`PatchLedger`）+ 桥接/加载器记账无痕卸载（`DeploymentLedger`） |
| **多 Mod 体验** | 热键冲突、界面各自为战 | 同游戏多 `.nmod` 叠加运行 + 统一热键录制 + 点击穿透 **RGB HUD 悬浮窗** |
| **分发自由度** | 要么锁死特定客户端，要么纯散装 | 既可在 Nekod 内集中管理热更，也能**一键导出独立 BepInEx `.dll` / RE-UE4SS `.zip`** |
| **AI 协同创作** | 临时拼代码，难复现、难审计 | `nekod-mcp`（只读探测）+ 6 个 Agent Skills → 锻造可校验、可上架的标准 `.nmod` |

---

## 双生态设计：各自纯粹

### 1. 给普通玩家 — 零 AI、零代码、100% 本地离线隐私
普通玩家不需要任何 AI 账号、API Key、MCP 或命令行。

- **清爽极简工作台（深浅双主题 · 中文 / English / 日本語）：** 基于 Tauri 2 + React + TypeScript，自动扫描 Steam / Epic / GOG 游戏库，并支持一键添加任意绿色版/独立游戏目录或 `.exe`。
- **贴心的本地游戏库体验：**
  - **窗口标题自动捕获 + 备注双字段：** 游戏启动后自动抓取主窗口真实标题并持久化，同时保留你手写的自定义备注，检索互不覆盖。
  - **离线提取 `.exe` 图标 & 自定义封面：** 直接通过 Win32 离线提取 `.exe` 内置 64×64 透明通道图标（零联网、零隐私外泄），并支持点击游戏头像自选本地封面，统一缓存于 Nekod `AppData` 目录，**绝不污染游戏文件夹**。
- **官方 Mod 商店 & 全局拖拽导入：** 默认订阅源头可读的 [`OmaruKoma/Nekod-Mods`](https://github.com/OmaruKoma/Nekod-Mods)，支持添加任意第三方 `registry.json`；也可将本地 `.nmod` / `.zip` / `.ct` 文件直接拖进窗口校验导入。
- **顺滑的运行体验：** 一键 **启动游戏并注入（Play & Inject）**、自动附着、同游戏多 Mod 叠加（如功能 Mod + 运行期汉化同时开启）、点击录制全局热键、系统托盘常驻，以及窗口右上角点击穿透 **RGB ArrayList HUD 悬浮窗**。
- **一键导出免客户端独立 Mod（绝不绑架用户）：**
  - **Unity → 单文件 BepInEx `.dll`：** 将 `unity_bridge_v1` `.nmod`（连同验签贴图资源）直接编译为独立插件 `.dll`，内置 **`Insert` 扁平控制台**、**`End` RGB 悬浮窗**与 `BepInEx/config/*.cfg` 持久化；缺 `.NET SDK` 时优雅回退导出含 `build.ps1` 的源码 `.zip`。
  - **Unreal Engine → 独立 RE-UE4SS `.zip`：** 自动生成含 `enabled.txt`、无 BOM `Scripts/main.lua`、`RegisterKeyBind` 热键与自动运行期汉化的独立压缩包。

### 2. 给创作者与「MCP 许愿造 Mod」（可选）
接入官方可选的 **`nekod-mcp`**（26 个读写严格隔离的 JSON-RPC 2.0 工具）和 6 个模型无关的 **Agent Skills**，即可在 Claude Code、Cursor、Antigravity、Windsurf 等 AI 工具里高效开发或自然语言许愿造 Mod：

- **只读探测工具：** `inspect_game_environment`、`recommend_runtime_adapter`、`inspect_unity_assemblies`（纯 Rust 解析 Mono/IL2CPP 元数据，支持命名空间过滤）、`read_game_logs`、`probe_unity_bridge`、`probe_ue4ss_bridge`、`analyze_ct_file`。
- **受控锻造与打包工具：** `forge_nmod_package`、`pack_nmod_archive`、`verify_forged_mod_package`、`export_standalone_mod`。
- **6 个即插即用 Agent Skills**（[`skills/README.md`](skills/README.md)）：
  `nekod-mod-creator`（想法到 Mod）· `nekod-unity-mod` · `nekod-unreal-mod` · `nekod-localization`（汉化）· `nekod-mod-testing`（验包回滚）· `nekod-mod-repair`（更新失效诊断）。

<details>
<summary><strong>展开查看 MCP 接入配置与许愿示例</strong></summary>

#### 1. 在 AI 客户端中配置 `nekod-mcp.exe`

```json
{
  "mcpServers": {
    "nekod": {
      "command": "D:\\Tools\\Nekod\\nekod-mcp.exe",
      "args": [
        "--data-dir",
        "C:\\Users\\你的用户名\\AppData\\Roaming\\org.nekod.desktop"
      ]
    }
  }
}
```

> 省略 `--data-dir` 时默认运行在系统临时目录的隔离沙箱 `nekod-mcp-dev`。重启 AI 客户端后看到 `nekod` 下的 **26 个工具**即配置成功。

#### 2. 可直接复制的许愿示例

- **给 Unity 单机游戏做 `.nmod`：**
  > “请用 `nekod` 的 MCP 工具（`inspect_game_environment`、`inspect_unity_assemblies`、`probe_unity_bridge`）只读分析 `D:\Games\MyGame`，然后调用 `forge_nmod_package`、`verify_forged_mod_package` 和 `pack_nmod_archive` 生成带无敌（`F5`）、无限弹药（`F6`）与移速倍率的 `.nmod` 包。”
- **安全静态转换 Cheat Engine `.CT` 表格：**
  > “请用 `analyze_ct_file` 检查 `D:\Downloads\Game.CT`，列出可安全转换的静态/AOB 补丁与被拦截的 Lua/alloc 脚本，并把安全项打包成 `.nmod`。”
- **顺手编译成独立 BepInEx `.dll`：**
  > “请调用 `export_standalone_mod`（传入游戏目录 `D:\Games\MyGame`），把刚生成的 `.nmod` 直接编译成单文件独立 `.dll`。”

AI **永远无法**静默写游戏内存、自动提权、篡改信任等级或绕过反作弊；生成的 `.nmod` 拖入 Nekod 时仍必须经过 Schema、SHA-256 与 Default-Deny 人工确认。

</details>

---

## 引擎与伴生桥接支持矩阵

所有加载器与伴生桥接均由 **`DeploymentLedger`** 哈希记账管理，支持一键更新与无痕回滚。

| 引擎 / 运行时 | 适配器 | 桥接版本 | 核心能力 |
| :--- | :--- | :--- | :--- |
| **Unity Mono (BepInEx 5)** | `unity_bridge_v1` | **`v0.5.7`**（`net472`，零 `netstandard.dll` 依赖） | 字段持续锁定与点路径反射、`@hips` LateUpdate 四元数骨骼大陀螺 + 低头 AntiAim、Harmony 静默锁弱点自瞄（`SilentAim`）与极速自动开火（`AutoFire`）、头部/弱点锁敌（自动跳过炸药桶等道具）、`DamageAura`、`HookSetField`（Timeline/Cinemachine 重绑）、验签贴图替换 |
| **Unity IL2CPP (BepInEx 6)** | `unity_bridge_v1` | **`v0.5.7`**（`net6.0`） | 与 Mono 桥接能力完全对齐（IL2CPP 安全反射、场景遍历、Harmony 挂钩与 `Il2CppStructArray` 贴图替换） |
| **Unreal Engine 4 / 5 (RE-UE4SS)** | `ue4ss_bridge_v1` | **`v0.7.3`** | 单线程游戏帧泵调度、纯 Lua File-IPC/TCP、运行期 UMG 文本汉化与字体回退、粘性 UProperty 锁定、世界空间解耦第三人称大陀螺、锁脖自瞄、自动开火、原生 `ApplyDamage` 杀戮光环 |
| **原生内存 / Cheat Engine `.CT`** | `declarative_patch_v1` | 内置 | 静态相对偏移、指针链与 `aobscanmodule` + 字节补丁，LIFO `PatchLedger` 回滚；fail-closed 拦截 `{$lua}` 与 `alloc()` |
| **RE Engine / Godot** | `reframework` / `godot` | `v0.1.0` | 基础脚本桥接能力 |

---

## 快速上手

### 普通玩家（Windows x64）
1. 前往 **Releases** 下载 `nekod-windows-x64-setup.exe`（安装版）或 `nekod-windows-x64-portable.zip`（便携版，内含桌面端、校验器与可选 MCP 服务）。
2. 启动 Nekod：自动扫描 Steam / Epic / GOG 游戏库，点击左上角 `+` 可添加任意绿色版/本地目录或 `.exe`。
3. 在 **「模组商店」** 同步官方 `OmaruKoma/Nekod-Mods` 一键安装，或直接将 `.nmod` / `.ct` 拖入窗口。
4. 若 Unity / Unreal 游戏提示需要桥接，点击一键部署，确认权限后点击 **「启动游戏并注入」** 即可。

### 从源码构建

**环境依赖：** Rust `>= 1.85`、Node.js `>= 20`、Windows Visual Studio Build Tools（C++ 负载）+ WebView2（或 Linux WebKitGTK 4.1）；仅在编译 Unity 桥接或一键导出独立 `.dll` 时需要 `.NET SDK >= 6.0`。

```bash
# 1. 安装前端依赖并验证 TypeScript / Vite 构建
npm --prefix apps/desktop install
npm --prefix apps/desktop run build

# 2. Rust 格式、Clippy 零告警与全量测试
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. 校验仓内最小示例包
cargo run -p nekod-validator -- package examples/sample-singleplayer-rpg
cargo run -p nekod-validator -- nmod examples/unity-standalone-starter

# 4. 启动开发模式，或打包内嵌前端的 Release 桌面端
cd apps/desktop && npm run tauri dev
# 发布版编译（自动内嵌 dist/）：
./apps/desktop/node_modules/.bin/tauri build --no-bundle
```

---

## 安全模型与单机红线

- **严格仅限单机：** Nekod **明令禁止并拒绝**任何反作弊绕过、隐身注入、内核逃逸或线上多人作弊；检测到受保护的反作弊标记将立即 fail-closed 拒绝注入。
- **Default-Deny 权限体系：** 每个 `.nmod` 必须显式声明权限范围（如 `process.discover`、`process.write_memory`），授权与 `(trainer_id, version, manifest_sha256)` 强绑定，文件变更即需重新确认。
- **可审计回滚：** `PatchLedger` 按 LIFO 顺序校验冲突并恢复内存，`DeploymentLedger` 对每个桥接/加载器文件记账以便干净卸载。
- **全离线隐私：** 游戏封面、`.exe` 图标提取、备注与窗口标题全部保存在本地 SQLite / `AppData`，不向任何外部服务器上报本地游戏库。

详见 [`SECURITY.md`](SECURITY.md) 与 [`docs/security-and-permission-model.md`](docs/security-and-permission-model.md)。

---

## 六层架构与仓库生态

| 层级 | 职责 | 主要位置 |
| :--- | :--- | :--- |
| **L1 — Desktop** | 玩家桌面端（Tauri 2 + React + TypeScript）与 RGB HUD 悬浮窗（零 AI / 零 MCP） | [`apps/desktop/`](apps/desktop/README.md) |
| **L2 — Core** | 模块化 Rust 应用核心（游戏库、模组、配置、Default-Deny 权限、仓库客户端） | [`crates/nekod-core/`](crates/nekod-core/Cargo.toml) |
| **L3 — Runtime** | 多引擎运行时路由、Unity & UE4SS 桥接、`PatchLedger`、`DeploymentLedger`、独立 Mod 导出器 | [`crates/trainer-runtime/`](crates/trainer-runtime/Cargo.toml) |
| **L4 — SDK & Protocol** | Draft 2020-12 JSON Schemas、Rust 清单类型、Runtime API、Trainer SDK | [`sdk/`](sdk/manifest/Cargo.toml), [`schemas/`](schemas/README.md) |
| **L5 — Community Registry** | 去中心化源头可读 GitHub 模组桶（[`OmaruKoma/Nekod-Mods`](https://github.com/OmaruKoma/Nekod-Mods)）与 CLI 校验器 | [`community/`](community/README.md), [`tools/trainer-validator/`](tools/trainer-validator/Cargo.toml) |
| **L6 — AI Tooling（可选）** | `nekod-mcp` stdio JSON-RPC 2.0 服务、6 个 Agent Skills 与提示词模板 | [`crates/nekod-mcp/`](crates/nekod-mcp/Cargo.toml), [`skills/`](skills/README.md) |

### 文档导航
- 架构与设计决策：[`ARCHITECTURE.md`](ARCHITECTURE.md) · [`TECHNICAL_DECISIONS.md`](TECHNICAL_DECISIONS.md)
- 路线图与引擎生态：[`ROADMAP.md`](ROADMAP.md) · [`docs/v1.1-roadmap.md`](docs/v1.1-roadmap.md) · [`docs/runtime-engine-ecosystem.md`](docs/runtime-engine-ecosystem.md)
- 协议规范与贡献指南：[`schemas/`](schemas/README.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md)

## License

本项目采用 [MIT + NO CLAUDE (MITNC-1.0)](LICENSE) 源码可见许可。第 2 条排除了 Anthropic 及该条定义的其他主体。再分发时须保留许可声明及排除条款。第三方组件沿用各自的许可证。
