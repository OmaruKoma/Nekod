# L6 — Agent Skills (`skills/`)

**Status:** Available (Phase P4 — Optional Developer Tooling)

Optional, model-independent Agent Skills for trainer contributors. End-user players never need Agent Skills, MCP servers, or AI clients.

## Nekod .nmod 创作与维护

按实际需求从下表选择一份入口。能读取仓库的助手可以直接打开相对路径。如果客户端已发现这些 Skills，也可以用 `$nekod-mod-creator` 等名称调用。

| 你想做什么 | 入口 | 可以直接试的请求 |
| --- | --- | --- |
| 从想法开始 | [nekod-mod-creator](nekod-mod-creator/SKILL.md) | 我想给这款单机游戏加一个暂停开关。先确认支持情况，再做最小的 .nmod 草稿。 |
| 制作 Unity 功能 | [nekod-unity-mod](nekod-unity-mod/SKILL.md) | 检查 Unity 暂停示例。玩家原先开了两倍速，关闭暂停会回到几倍？ |
| 制作 Unreal 功能 | [nekod-unreal-mod](nekod-unreal-mod/SKILL.md) | 检查 UE4SS 入口、依赖和对象在哪些场景里可用。 |
| 游戏界面汉化 | [nekod-localization](nekod-localization/SKILL.md) | 把 Resume、Settings 和动态的 Level 12 做成简体中文词条，保留变化的数字。 |
| 验包与回滚 | [nekod-mod-testing](nekod-mod-testing/SKILL.md) | 只读检查 examples/unity-standalone-starter，列出哪些结论仍需实机验证。 |
| 更新后失效 | [nekod-mod-repair](nekod-mod-repair/SKILL.md) | 更新游戏后菜单汉化还在，等级不翻译了。帮我缩小原因，先别改文件。 |

**首次试用**可以直接发送下面这句话，无需连接游戏或配置 MCP。

> 请读取 `skills/nekod-mod-testing/SKILL.md`，只读检查 `examples/unity-standalone-starter`。我同时使用暂停和变速，退出时会恢复之前的速度吗？请区分代码能确认的行为和需要实机测试的部分。

## Existing contributor skills
- [`game-discovery`](game-discovery/SKILL.md) — Discover singleplayer games, assign canonical U11 kebab-case IDs, and validate `GameManifest` entries.
- [`trainer-development`](trainer-development/SKILL.md) — Author `declarative_patch_v1` trainers using `nekod-trainer-sdk` builders and minimal permissions.
- [`manifest-validation`](manifest-validation/SKILL.md) — Validate Draft 2020-12 manifests, relative paths, and SHA-256 package digests.
- [`trainer-debugging`](trainer-debugging/SKILL.md) — Diagnose capability denials, PID verification, AOB/pointer drift, and rollback conflicts read-only.
- [`compatibility-analysis`](compatibility-analysis/SKILL.md) — Check build patterns, offline requirements, and anti-cheat compatibility policies.
- [`trainer-publishing`](trainer-publishing/SKILL.md) — Prepare SHA-256-pinned `RegistryTrainerEntry` metadata for human-reviewed GitHub releases.

## Optional `.nmod` MCP Developer Workflow (`nekod-mcp`)

Check `tools/list` on the connected server for tool names and input schemas. These tools are optional for offline editing and validation.

- `inspect_unity_assemblies` — Pure-Rust read-only ECMA-335 metadata inspector for Mono (`*_Data/Managed/*.dll`) and IL2CPP (`BepInEx/interop/*.dll`) assemblies (inheritance, subclasses, fields, properties, parameterless methods).
- `probe_unity_bridge` and `probe_ue4ss_bridge` — Read-only queries against a running bridge. Require explicit process inspection consent and `authorize_process_inspection: true`.
- `analyze_ct_file` — Static Cheat Engine `.CT` analyzer that extracts convertible AOB/byte patches and flags Lua/pointer-scan entries that require native/bridge implementation.
- `forge_nmod_package` — Source-first `.nmod` (`mod-manifest.json` + optional `game-manifest.json` + runtime entrypoint) generator supporting custom `features`, `entrypoint_payload`, and Mono/IL2CPP flavor selection (`authorize_write: true`).
- `pack_nmod_archive` — Validated `.nmod` ZIP packer (`recompute_checksums` + optional `install_to_local_nmods: true` into `<data_dir>/nmods/`).
- `validate_repository` — Read-only validation of an unpacked package at `repository_dir`. The CLI equivalent for a v2 Mod is `nekod-validator nmod <directory>`.
- `verify_forged_mod_package` — Writes a compatibility record based on caller-supplied evidence. It does not run a rollback test. Keep static-only drafts experimental.
