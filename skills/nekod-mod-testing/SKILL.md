---
name: nekod-mod-testing
description: 只读检查 Nekod .nmod 源包、清单与桥接入口，设计或核对单机实测、冲突及回滚证据。用于验包、评估能否标记 verified 或发布前复核，不自动安装或写入兼容记录。
---

# .nmod 验证与证据

区分文件完整性、绑定正确性和游戏内效果。默认只读。仅限允许修改的离线单机环境，遇到禁止策略、竞技联机或反作弊保护时停止运行测试。不要为检查包而执行包内脚本、写游戏目录或更改授权。

## 1. 文件与结构

需要的是包含 `mod-manifest.json` 的包目录。收到归档时先检查成员路径、重复项、大小和链接，拒绝路径穿越。只有获准写临时文件时才隔离解包。记录原始归档和清单各自的 SHA-256，二者不能互换。

从 Nekod 根目录运行以下命令，第二条只在有同级游戏清单时运行。安装了 CLI 可直接用 `nekod-validator`。没有命令可用时注明手工核对范围。

```powershell
cargo run -p nekod-validator -- nmod "<包目录>"
cargo run -p nekod-validator -- game "<包目录>/game-manifest.json"
```

MCP 的只读替代是 `validate_repository`，传 `repository_dir` 指向单个包根，检查 `root_nmod_package.valid`。不会递归扫描整个仓库。`package` 子命令检查旧版 Trainer。若摘要或大小不符，保留原件，报告差异，先查来源，不能用重算摘要让未知改动通过。

## 2. 入口与兼容声明

- `nmod` 检查 Mod 清单、入口归属、文件路径、大小和摘要。当前 CLI 对桥接载荷不做完整语义校验。按 `runtime.kind` 另读入口 JSON，对照 Nekod 的 `unity_bridge.rs` 或 `ue4ss_bridge.rs` 中的枚举和运行时校验。
- 比较清单 `features[].id` 与入口 `features[].feature_id` 的数量、重复、缺失及多余项，核对控件、数值范围、恢复方式、资源清单、依赖和最小权限。对照同级游戏 ID、单机策略、版本范围和 `compatibility.compatibility_matrix`。`*` 配 `verified` 不能证明所有构建都测过。
- 官方仓库还应在 Nekod-Mods 根目录执行 `python scripts/generate_registry.py --check`，在 Nekod 根目录执行 `cargo run -p nekod-validator -- registry "../Nekod-Mods/registry.json"`。单个包通过不代表索引同步。

## 3. 实机与还原

只有用户已授权对应测试且环境可用时才执行。部署经桌面端 `DeploymentLedger`，由玩家确认权限。只读探测还需要进程检查授权。没有实机就交付以下测试计划并明确标注未执行。

| 场景 | 需要的证据 |
| --- | --- |
| 开始前 | 游戏构建、商店、引擎、加载器和桥接版本、Mod 版本与清单摘要、起始值 |
| 单独启用 | 操作、期望结果、观察结果、切换场景或重载后的表现 |
| 关闭和退出 | 先测试手动关闭，再重新启用后结束会话，分别验证原状态恢复 |
| 组合使用 | 重叠功能按两种顺序启用，检查逆序撤销和冲突。冲突时保留差异，禁止强制覆盖 |

不可逆动作应单列副作用和测试条件，不在真实存档上冒险。逐功能报告通过、失败或未测。仅静态通过时保留 `experimental`。特定构建实测结果仅适用于对应包与版本，声明变更须有人审阅。

`verify_forged_mod_package` 会写兼容数据库。它根据调用者传入的 `runtime_rollback_verified` 记录状态，自己不执行游戏测试。只读工作不要调用。确需且已获准写记录时传准确的 `game_version`、`store_platform`、`package_dir` 和 `authorize_write: true`。除非有可复核且匹配的自动化实测及回滚证据，否则不得传 `runtime_rollback_verified: true`。人工结果单列，避免降级覆盖已有证据。
