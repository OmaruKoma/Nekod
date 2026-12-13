---
name: nekod-localization
description: 为 Nekod 单机游戏整理汉化或其他语言的界面词条，制作 UE4SS 的 ui_text_localization 运行期翻译，排查漏译、乱码、动态前缀和字体恢复。适用于游戏内 UI，不用于 Nekod 桌面端 i18n。
---

# 游戏界面汉化

先确认目标语言、引擎、游戏构建和需要覆盖的界面。若只要求翻译文本，就交付词表与歧义，不额外制作模组。仅处理获准使用的素材和允许修改的离线单机游戏。遇到竞技联机或反作弊保护停止目标操作，不修改游戏目录或重打包游戏资源。

## 取样与翻译

- 优先用用户提供的文本、截图或现有词典。获得明确进程检查授权并核对游戏身份后，才对 UE4SS 使用 `probe_ue4ss_bridge`，提供 `game_id`、`pid`、`authorize_process_inspection: true`、`op: dump_ui_texts`，按需设 `live_only`、`unique_only` 和 `limit`。分别记录主菜单、设置、暂停、动态界面，区分控件实际文本和截图推测。
- 保留原文键、占位符及顺序、换行、富文本标签和按键提示。按场景消歧，例如 `Save` 可指存档或保存设置。全局词典无法区分时先列入待确认，避免后一项覆盖前一项。清除用户名、存档名等私人内容。
- 读取已有词典时保留大小写不同的键。例如 Sakura Segment 同时包含 `RESET` 和 `reset`。Windows PowerShell 的 `ConvertFrom-Json` 可能拒绝这类对象，可用 Python 的 `json.load` 分别核对。
- 当前 UE4SS 桥接支持以下单条入口绑定。Unity 不直接支持这条绑定。若缺少相应适配器，交付可复用词表和未解决的渲染需求，别声称能直接安装。

```json
{
  "kind": "ui_text_localization",
  "feature_id": "zh-cn-ui",
  "entries": {"Resume": "继续游戏", "Settings": "设置"},
  "prefix_rules": [{"prefix": "Level ", "replacement": "等级 "}],
  "case_insensitive": false,
  "scan_interval_ms": 500
}
```

## 防止误译与重复替换

对照 `plugins/ue4ss-nekod-bridge/Scripts/main.lua`。查找时会拆出首尾空白，精确词条优先。启用大小写折叠前检查冲突。前缀按顺序匹配，长且具体的放前面，保留后缀，避免匹配本来不应翻译的控件。含中日韩文字的原文可能跳过前缀分支。检查输出再次刷新时不会被二次翻译。

在 `crates/trainer-runtime/src/ue4ss_bridge.rs` 中核对限制。至少一条词条或前缀，最多 5000 个词条、256 条非空前缀，扫描间隔 200–5000 毫秒。`font_fallback` 只填确认可用的字体路径。完整包参考 `Nekod-Mods/mods/sakura-segment/sakura-segment-zh-cn/`。仅在获准的工作区写入，核对 UE4SS 依赖、功能 ID、入口摘要和大小，执行 `nekod-validator nmod "<包目录>"`。

分别测试 `Resume`、动态数字和不应变化的文本。让同一控件从 `Level 12` 刷新到 `Level 13`，再关闭汉化。应显示最新原文 `Level 13`。若恢复为首次记录的 `Level 12`，记为回滚失败。另查缺字、截断、重开菜单和原字体恢复。报告覆盖界面、未译项、歧义及实际测试结果。只有静态结果时保留 `experimental`。
