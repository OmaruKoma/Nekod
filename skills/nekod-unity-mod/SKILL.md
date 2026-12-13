---
name: nekod-unity-mod
description: 为 Nekod 编写或审查 Unity 单机游戏的 unity_bridge_v1 配方。用于 BepInEx Mono 或 IL2CPP 识别、组件显隐、暂停等 Unity 专用绑定及恢复条件。
---

# Unity 模组

只处理允许修改的离线单机游戏。遇到联机竞技、反作弊保护或禁止策略时停止。只在授权工作区编辑配方，部署交给 Nekod 桌面端的 `DeploymentLedger`。

## 先核对运行环境

| 构建线索 | Forge 和入口的 `flavor` | 入口 `loader` | 加载器依赖 |
| --- | --- | --- | --- |
| Mono，游戏逻辑程序集在 `*_Data/Managed` | `mono` | `bepinex_mono` | `bepinex-mono` |
| IL2CPP，存在 `GameAssembly.dll` 与对应元数据 | `il2cpp` | `bepinex_il2cpp` | `bepinex-il2cpp` |

用 `inspect_game_environment` 对照游戏构建。仅有某个目录不足以判断，旧部署可能残留。`inspect_unity_assemblies` 可按 `install_dir`、`assembly_name`、`type_name` 缩小元数据范围。IL2CPP 可读已生成的 `BepInEx/interop`，缺失时报告证据不足。不要把另一个游戏同名类当作当前游戏证据。

## 从候选到绑定

- 已明确获准检查目标单机进程时，核对当前 PID 和游戏身份，再用 `probe_unity_bridge`，传 `game_id`、`pid`、`authorize_process_inspection: true` 和 `op`。先 `ping`，再按需 `list_types`、`list_members`、`find_instances`、`dump_hierarchy` 或 `get_field`。查询尽量带筛选与数量限制。场景切换后重新确认实例。缺少授权时只做离线分析。
- 类型存在、场景有实例、该实例控制可见效果是三个不同结论。记录完整类型名、字段类型、对象路径与场景。对象同名时先消除歧义。只有确需查找隐藏对象时才使用 `include_inactive`。
- 查 Nekod 的 `crates/trainer-runtime/src/unity_bridge.rs` 中 `UnityBridgePayload`、`UnityFeatureBinding` 和对应校验，再看 `plugins/unity-nekod-bridge/BridgeServer.cs` 的实际支持。优先选择可逆的现有绑定。区分 `toggle_field`、`set_field`、`set_game_object_active` 与一次性 `invoke_method`。单次调用没有逆操作时不要声明可回滚。

## 组装与验证

参考 `examples/unity-standalone-starter/scripts/unity_bridge.json`。该示例是 IL2CPP 配置。生成时明确指定 `runtime_kind: unity_bridge_v1`，让 Forge 顶层 `flavor`、入口与依赖一致。用 `auto_discover_by_pid: true` 和本机回环，不打包令牌。入口 `feature_id` 与清单 `id` 逐项匹配。核对目标桥接版本是否支持全部字段。

例如，以下是暂停开关的**单条入口绑定**，只适用于已确认正常速度为 1 的场景。

```json
{
  "kind": "toggle_field",
  "feature_id": "time-pause",
  "class_name": "UnityEngine.Time",
  "field_name": "timeScale",
  "enabled_value": 0.0,
  "disabled_value": 1.0
}
```

关闭时写 1 和恢复进入前的速度可能不同。用非 1 倍速、已有暂停菜单和切换场景分别验证。若暂停与变速同时控制同一属性，测试两种启用顺序及结束会话，无法恢复时明确限制组合使用。

以 `nekod-validator nmod "<包目录>"` 做静态检查。列出每个功能的证据、依赖和未测项。只有对应构建的实际启用及恢复结果才能支持兼容结论。
