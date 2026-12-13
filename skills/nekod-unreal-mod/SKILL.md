---
name: nekod-unreal-mod
description: 为 Nekod 的 Unreal Engine 4/5 单机游戏制作或审查 ue4ss_bridge_v1 模组，确认 RE-UE4SS 依赖、蓝图对象、属性及场景条件。界面翻译另用 nekod-localization。
---

# Unreal 与 UE4SS

只处理允许修改的离线单机环境。发现竞技联机、反作弊保护或禁止策略即停止。仅在授权工作区编辑配方。不要直接写游戏目录，加载器和桥接由桌面端经 `DeploymentLedger` 管理。

## 核实目标

1. 用游戏清单和 `inspect_game_environment` 分开确认游戏构建、Unreal 引擎版本、RE-UE4SS 与 NekodBridge 版本。`engine_version` 指引擎，不能填游戏版本。引擎版本未知时说明原因，`"*"` 只代表宽匹配。
2. 有明确的进程检查授权时核对游戏和 PID，再用 `probe_ue4ss_bridge`，带 `game_id`、`pid`、`authorize_process_inspection: true` 与 `op`。先 `ping`。可用 `find_objects` 缩小目标，再按需 `list_properties`、`get_uproperty`、`list_functions` 或 `dump_ui_texts`。限定 `filter`、`limit` 或 `live_only`。无授权就用已有配方或脱敏材料。
3. 在实际功能场景确认对象和属性，排除默认对象、`_GEN_VARIABLE`、`SKEL_`、`REINST_` 和尚未开始运行的 Actor。记录场景切换后重新识别对象的条件。单个实例索引通常不能跨场景复用。

## 编写入口

- 对照 `crates/trainer-runtime/src/ue4ss_bridge.rs` 的 `Ue4ssBridgePayload`、`Ue4ssFeatureBinding` 和运行时校验。入口通常在 `scripts/ue4ss_bridge.json`，包含 `schema_version: "1.0.0"`、非空 `engine_version`、`auto_discover: true` 和 `features`。不要写入本机令牌或发现路径。
- 例如布尔属性开关用 `toggle_uproperty`，核实 `object_class`、`property_name`、`enabled_value`、`disabled_value` 的类型和原值。只在确有跨实例需求并已确认范围时启用 `apply_all`。若场景重建或游戏覆写属性，先复现再考虑 `persist`。汉化使用 `ui_text_localization`。
- 明确给 `forge_nmod_package` 传 `runtime_kind: ue4ss_bridge_v1` 和自定义入口。当前生成器只自动填 Unity 依赖。检查并按实际需求补齐 `re-ue4ss`（`mod_loader`）和 `nekod-ue4ss-bridge`（`runtime_bridge`），依据用到的功能确定最低版本。参考 `Nekod-Mods/mods/sakura-segment/sakura-segment-zh-cn/` 的结构，不能照搬其版本声明。
- 若现有适配器无法表达需求，列出需要的能力和验证场景。不要为做一个包顺带更改共享 Lua 桥接。确需维护桥接时遵守 Nekod 的 `AGENTS.md`，保持单一游戏线程帧泵和 UTF-8 无 BOM。

用 `nekod-validator nmod "<包目录>"` 检查包，再单独核对入口字段、清单与绑定 ID。分别测试进入目标场景前、场景内、重新载入和关闭会话后的表现。没有实机启用与还原证据时保留 `experimental`。
