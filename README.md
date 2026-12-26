# Nekod

**English** | [简体中文](README.zh-CN.md) | [日本語](README.ja.md)

**Modding games, together.**  
*A source-available, declarative singleplayer mod & trainer platform — built around the unified `.nmod` standard.*

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-38B788.svg)](LICENSE)
[![Release](https://img.shields.io/badge/Release-v1.0.0-111514.svg)](https://github.com/OmaruKoma/Nekod/releases)
[![Mod Bucket](https://img.shields.io/badge/Official_Mods-Nekod--Mods-38B788.svg)](https://github.com/OmaruKoma/Nekod-Mods)

Nekod unifies singleplayer game trainers, Cheat Engine `.CT` tables, Unity (BepInEx Mono / IL2CPP) reflection mods, and Unreal Engine (RE-UE4SS) Lua mods under one open, auditable, rollback-safe package format: **`.nmod`**. Manage and stack mods in a clean desktop workbench, or **export any Unity / UE4SS `.nmod` into a standalone `.dll` / `.zip`** that runs without Nekod installed.

---

## Why Nekod & Why `.nmod`?

Singleplayer modding today is fragmented, opaque, and fragile:
- **Too many incompatible formats:** standalone `.exe` trainers, `.CT` tables, BepInEx `.dll` plugins, UE4SS `.lua` scripts, and loose localization patches all require different tools, hotkeys, and install steps.
- **Black-box risk & messy game folders:** closed-source binaries hide what they touch, break silently on updates, and leave stray files inside game directories.
- **Client lock-in vs. maintainability:** platform-only mods trap users inside one app, while loose plugins offer no unified hotkeys, rollback, or version checks.
- **The AI-era gap:** AI can already inspect game assemblies, yet asking an AI to hand-write raw native injection code every time is brittle, unauditable, and hard to share safely.

**`.nmod` solves all four with one open declarative contract:**

| Dimension | Traditional Trainers & Loose Plugins | Nekod + `.nmod` |
| :--- | :--- | :--- |
| **Package Format** | Fragmented (`.exe`, `.CT`, `.dll`, `.lua`, loose archives) | One unified, Schema-validated `.nmod` package across engines |
| **Transparency & Safety** | Opaque binaries; unclear permissions | Human-readable manifest + SHA-256 checksums + **Default-Deny** consent bound to `(id, version, sha256)` |
| **Rollback & Cleanup** | Manual file hunting; leftover patches | LIFO runtime rollback (`PatchLedger`) + hashed loader/bridge tracking (`DeploymentLedger`) |
| **Multi-Mod Experience** | Conflicting hotkeys & separate overlays | Stack multiple `.nmod`s on one game with unified hotkeys & click-through **RGB HUD overlay** |
| **Distribution Freedom** | Tied to a closed client or raw source | Manage in Nekod **or** one-click export to standalone BepInEx `.dll` / RE-UE4SS `.zip` |
| **AI-Assisted Creation** | Ad-hoc fragile code generation | Read-only game inspection via `nekod-mcp` + 6 Agent Skills → validated, shareable `.nmod` |

---

## Two Pure Experiences

### 1. For Players — Zero AI, Zero Code, 100% Offline Privacy
Ordinary players never need an AI model, API key, MCP server, or command line.

- **Clean Desktop Workbench (Dark & Light Themes · `EN` / `中文` / `日本語`):** Built with Tauri 2 + React + TypeScript. Automatically scans Steam, Epic, and GOG libraries plus any portable/local `.exe` or game folder.
- **Smart Local Library Identity:**
  - **Live Window Title + Custom Remarks:** Automatically captures each game's real OS window title upon launch while keeping your personal remark separate and searchable.
  - **Offline `.exe` Icon Extraction & Custom Covers:** Automatically extracts crisp 64×64 RGBA PNG icons directly from Windows `.exe` binaries (zero network calls) and lets you pick custom covers cached strictly in Nekod's `AppData` without touching game folders.
- **Source-First Mod Store & Drag-and-Drop:** Subscribes to [`OmaruKoma/Nekod-Mods`](https://github.com/OmaruKoma/Nekod-Mods) out of the box and supports arbitrary third-party `registry.json` feeds, or drop `.nmod` / `.zip` / `.ct` files anywhere onto the window.
- **Effortless Injection & Controls:** One-click **Play & Inject**, Auto-Attach, multi-mod stacking (e.g. gameplay mod + UI localization together), click-to-record global hotkeys, system tray mode, and a click-through **RGB HUD ArrayList overlay**.
- **One-Click Standalone Export (Zero Lock-In):**
  - **Unity → Single-File BepInEx `.dll`:** Compiles any `unity_bridge_v1` `.nmod` (with embedded plan & verified PNG assets) into a self-contained plugin `.dll` featuring a built-in **`Insert` ClickGUI**, **`End` RGB HUD**, and `BepInEx/config/*.cfg` persistence (gracefully falls back to a buildable source `.zip` if `.NET SDK` is absent).
  - **Unreal Engine → Standalone RE-UE4SS `.zip`:** Exports a ready-to-drop Lua mod archive (`enabled.txt`, UTF-8 no-BOM `Scripts/main.lua`, `RegisterKeyBind` hotkeys, and runtime localization).

### 2. For Creators & AI-Assisted Modding (Optional)
Connect the optional **`nekod-mcp`** server (26 strictly read/write-separated JSON-RPC 2.0 tools) and 6 model-independent **Agent Skills** to any MCP-compatible AI client (Claude Code, Cursor, Antigravity, Windsurf, etc.):

- **Read-only inspection:** `inspect_game_environment`, `recommend_runtime_adapter`, `inspect_unity_assemblies` (pure-Rust ECMA-335 metadata reader with namespace filters), `read_game_logs`, `probe_unity_bridge`, `probe_ue4ss_bridge`, `analyze_ct_file`.
- **Controlled authoring & validation:** `forge_nmod_package`, `pack_nmod_archive`, `verify_forged_mod_package`, `export_standalone_mod`.
- **6 Plug-and-Play Agent Skills** ([`skills/README.md`](skills/README.md)):
  `nekod-mod-creator` · `nekod-unity-mod` · `nekod-unreal-mod` · `nekod-localization` · `nekod-mod-testing` · `nekod-mod-repair`.

<details>
<summary><strong>MCP Setup & Prompt Examples (Click to expand)</strong></summary>

#### 1. Add `nekod-mcp.exe` to your AI client config

```json
{
  "mcpServers": {
    "nekod": {
      "command": "D:\\Tools\\Nekod\\nekod-mcp.exe",
      "args": [
        "--data-dir",
        "C:\\Users\\YourName\\AppData\\Roaming\\org.nekod.desktop"
      ]
    }
  }
}
```

> Omit `--data-dir` to run against an isolated temporary sandbox (`nekod-mcp-dev`). Once connected, your client should list **26 tools** under `nekod`.

#### 2. Example Prompts

- **Create a Unity `.nmod`:**
  > "Use `nekod` MCP tools (`inspect_game_environment`, `inspect_unity_assemblies`, and `probe_unity_bridge`) to inspect my singleplayer Unity game at `D:\Games\MyGame`, then call `forge_nmod_package`, `verify_forged_mod_package`, and `pack_nmod_archive` to build a verified `.nmod` with God Mode (`F5`), Infinite Ammo (`F6`), and Move Speed."
- **Convert a Cheat Engine `.CT` table safely:**
  > "Run `analyze_ct_file` on `D:\Downloads\Game.CT`, list which entries are safe static/AOB patches vs. blocked Lua/alloc scripts, and package the safe entries into a verified `.nmod`."
- **Export a standalone `.dll`:**
  > "Call `export_standalone_mod` on the forged package with `game_install_dir` set to `D:\Games\MyGame` to compile a standalone BepInEx `.dll`."

AI can **never** silently mutate game memory, escalate privileges, modify trust tiers, or bypass anti-cheat protections. Every generated `.nmod` still goes through full JSON Schema, SHA-256, and Default-Deny player confirmation in Nekod.

</details>

---

## Supported Engines & Companion Bridges

All loaders and companion bridges are deployed and cleanly reverted through **`DeploymentLedger`** (SHA-256 tracked, zero unmanaged leftovers).

| Engine / Runtime | Adapter | Bridge Version | Key Capabilities |
| :--- | :--- | :--- | :--- |
| **Unity Mono (BepInEx 5)** | `unity_bridge_v1` | **`v0.5.7`** (`net472`, zero `netstandard.dll` dep) | Sticky fields & dot-paths, `@hips` LateUpdate quaternion SpinBot + AntiAim, Harmony `SilentAim` & `AutoFire`, head/weakspot `TargetLock` (prop/barrel filtered), `DamageAura`, `HookSetField` (Timeline/Cinemachine rebind), verified in-package texture swap |
| **Unity IL2CPP (BepInEx 6)** | `unity_bridge_v1` | **`v0.5.7`** (`net6.0`) | Full parity with Mono bridge (IL2CPP-safe reflection, scene traversal, Harmony hooks, and `Il2CppStructArray` texture swap) |
| **Unreal Engine 4 / 5 (RE-UE4SS)** | `ue4ss_bridge_v1` | **`v0.7.3`** | Single-threaded `LoopInGameThreadAfterFrames` pump, File-IPC/TCP, runtime UMG localization + font fallback, sticky UProperty locks, world-decoupled 3rd-person SpinBot, AimLock, AutoFire, native `ApplyDamage` KillAura |
| **Native / Cheat Engine `.CT`** | `declarative_patch_v1` | Built-in | Static relative offsets, pointer chains, and `aobscanmodule` + byte patches with LIFO `PatchLedger` rollback; fail-closed rejection of `{$lua}` and `alloc()` |
| **RE Engine / Godot** | `reframework` / `godot` | `v0.1.0` | Foundational companion script bridges |

---

## Quick Start

### Players (Windows x64)
1. Download from **Releases**: `nekod-windows-x64-setup.exe` (NSIS installer) or `nekod-windows-x64-portable.zip` (includes `nekod-desktop.exe`, `nekod-validator.exe`, and optional `nekod-mcp.exe`).
2. Launch Nekod — Steam/Epic/GOG games are auto-detected; click `+` to add any local folder or `.exe`.
3. Install a `.nmod` from **Mod Store** (sync official `OmaruKoma/Nekod-Mods`) or drag-and-drop a local `.nmod` / `.ct` file onto the window.
4. If prompted for Unity/Unreal games, click **Deploy Bridge**, confirm the requested permissions, and hit **Play & Inject**.

### Building from Source

**Prerequisites:** Rust `>= 1.85`, Node.js `>= 20`, Windows Visual Studio Build Tools (C++ workload) + WebView2 (or Linux WebKitGTK 4.1), and optional `.NET SDK >= 6.0` (only needed to compile Unity bridges or export standalone Unity `.dll`s).

```bash
# 1. Install frontend dependencies & verify TypeScript/Vite build
npm --prefix apps/desktop install
npm --prefix apps/desktop run build

# 2. Verify Rust formatting, Clippy (zero warnings), and full test suite
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Validate built-in example packages
cargo run -p nekod-validator -- package examples/sample-singleplayer-rpg
cargo run -p nekod-validator -- nmod examples/unity-standalone-starter

# 4. Run desktop dev mode or build standalone release desktop binary
cd apps/desktop && npm run tauri dev
# Release build (embeds dist/ cleanly):
./apps/desktop/node_modules/.bin/tauri build --no-bundle
```

---

## Security Model & Singleplayer Boundaries

- **Strictly Singleplayer Only:** Nekod explicitly prohibits and refuses anti-cheat bypass, stealth injection, kernel evasion, and online multiplayer cheating. If anti-cheat markers are detected, the runtime aborts fail-closed.
- **Default-Deny Permissions:** Every `.nmod` declares required capabilities (`process.discover`, `process.write_memory`, etc.), with player grants bound to `(trainer_id, version, manifest_sha256)`. Any file change revokes prior approval automatically.
- **Auditable Rollback:** `PatchLedger` restores memory in LIFO order with conflict checks; `DeploymentLedger` tracks every bridge/loader file hash for clean uninstall.
- **Offline Privacy:** Library artwork, `.exe` icon extraction, remarks, and captured window titles stay 100% local in SQLite / `AppData` — no telemetry or external lookups of installed games.

See [`SECURITY.md`](SECURITY.md) and [`docs/security-and-permission-model.md`](docs/security-and-permission-model.md).

---

## Architecture & Ecosystem

| Layer | Responsibility | Location |
| :--- | :--- | :--- |
| **L1 — Desktop** | Player-facing Tauri 2 + React + TypeScript workbench & RGB HUD overlay (zero AI/MCP) | [`apps/desktop/`](apps/desktop/README.md) |
| **L2 — Core** | Modular Rust application core (games, trainers, profiles, permissions, registry client) | [`crates/nekod-core/`](crates/nekod-core/Cargo.toml) |
| **L3 — Runtime** | Multi-engine runtime router, Unity & UE4SS bridges, `PatchLedger`, `DeploymentLedger`, standalone exporter | [`crates/trainer-runtime/`](crates/trainer-runtime/Cargo.toml) |
| **L4 — SDK & Protocol** | Versioned Draft 2020-12 JSON Schemas, Rust manifest types, Runtime API, Trainer SDK | [`sdk/`](sdk/manifest/Cargo.toml), [`schemas/`](schemas/README.md) |
| **L5 — Community Registry** | Decentralized source-first GitHub bucket ([`OmaruKoma/Nekod-Mods`](https://github.com/OmaruKoma/Nekod-Mods)) & CLI validator | [`community/`](community/README.md), [`tools/trainer-validator/`](tools/trainer-validator/Cargo.toml) |
| **L6 — AI Tooling (Optional)** | `nekod-mcp` stdio JSON-RPC 2.0 server, 6 Agent Skills & prompt templates | [`crates/nekod-mcp/`](crates/nekod-mcp/Cargo.toml), [`skills/`](skills/README.md) |

### Documentation
- Architecture & ADRs: [`ARCHITECTURE.md`](ARCHITECTURE.md) · [`TECHNICAL_DECISIONS.md`](TECHNICAL_DECISIONS.md)
- Roadmap & Engine Ecosystem: [`ROADMAP.md`](ROADMAP.md) · [`docs/v1.1-roadmap.md`](docs/v1.1-roadmap.md) · [`docs/runtime-engine-ecosystem.md`](docs/runtime-engine-ecosystem.md)
- Protocol Specs & Schemas: [`schemas/`](schemas/README.md) · [`CONTRIBUTING.md`](CONTRIBUTING.md)

## License

[MIT + NO CLAUDE (MITNC-1.0)](LICENSE) is a source-available license. Section 2 excludes Anthropic and the other parties defined there. Redistributors must retain the notices and pass on the exclusion. Third-party components retain their own licenses.
