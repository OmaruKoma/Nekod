---
name: nekod-mod-creator
description: 为 Nekod 单机游戏把自然语言愿望转成新的 .nmod 配方、可审阅的源码或归档。适合“帮我做个 Mod”、选择引擎适配器或组合多个功能。已有包失效用 nekod-mod-repair，旧版 trainer.json 用 trainer-development。
---

# 从玩家愿望到 .nmod

先把需求写成玩家看得见的结果。例如“在关卡中按 F8 暂停，再按 F8 恢复暂停前的速度”。确认是切换还是按住、在哪个场景生效、如何撤销。能从现有包和上下文确认的内容无需再问。

## 找到依据

- 从游戏清单、已有包或 `list_installed_games`、`get_game_info` 确认规范的 kebab-case `game_id`。查找 `Nekod-Mods/mods/<game_id>/<mod-dir>/`，优先复用同游戏证据。记录版本或构建号、商店和引擎。不要从显示名猜 Steam ID。
- 仅支持允许修改的离线单机环境。遇到竞技联机、反作弊保护或禁止策略就停止目标操作。范围不明时只整理静态材料。加载器与桥接由桌面端通过 `DeploymentLedger` 管理，不直接写游戏目录。
- 若已连接 `nekod-mcp`，先查 `tools/list`，用 `inspect_game_environment` 和 `recommend_runtime_adapter` 核对候选。只在明确获准检查该游戏进程后使用只读探测。没有 MCP 也可依据用户材料、现有配方与运行时类型离线编辑。缺少依据时列出缺口和最小验证动作，不猜对象名。
- 按需读本套对应的 `SKILL.md`。Unity 用 `nekod-unity-mod`，Unreal 用 `nekod-unreal-mod`，翻译用 `nekod-localization`。已有适配器表达不了的功能单列说明，先完成可以独立交付的部分。

## 生成最小可用包

1. 仅在授权的工作区写入。为新包选空目录，保留旧包和未提交修改。`mod-manifest.json` 使用 `schema_version = 2.0.0`、`package_format = nmod_v1`。有 `game-manifest.json` 时其 `id` 必须等于 `target_game.game_id`。官方仓库按同级游戏清单组织。
2. 调用 `forge_nmod_package` 需要明确写入授权。传 `authorize_write: true`、`output_dir`、`mod_id`、`name`、`game_id`、`game_name`、真实的 `source_repository`。显式给出 `runtime_kind`、`mod_kind`、`features` 和 `entrypoint_payload`，Unity 再给 `flavor`。省略运行时会回到 `declarative_patch_v1`，默认示范功能不能当作成品。暂不指定 `pack_nmod_path`，先检查输出。
3. 逐项核对清单 `features[].id` 与桥接入口 `features[].feature_id` 一一对应、控件类型和热键符合需求。核对生成的依赖、作者、授权许可、最小权限及玩家能读懂的理由。不要复制样例的已验证状态。新功能的支持版本与兼容矩阵保持 `experimental`。
4. 按 `nekod-mod-testing` 检查完整包。没有该 Skill 时，在 Nekod 根目录执行 `cargo run -p nekod-validator -- nmod "<包目录>"`，另查桥接绑定与依赖。静态通过仍需实机测试启用和恢复。
5. 需要归档且获准写入时，用 `pack_nmod_archive` 指定 `package_dir`、源目录外的新 `output_nmod_path`、`authorize_write: true`、`install_to_local_nmods: false`。只有已审阅的主动改动才可用 `recompute_checksums: true` 更新清单。核对归档内文件、`archive_sha256` 和大小。不要附带本机路径、令牌、日志或游戏本体文件。

交付时先说玩家如何使用、在哪个场景生效、如何关闭，再列源码和实际生成的归档路径、验证状态与限制。生成包不包含自动安装、授予运行权限、提交或发布。
