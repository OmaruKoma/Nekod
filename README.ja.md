# Nekod

[English](README.md) | [简体中文](README.zh-CN.md) | **日本語**

**Modding games, together.**  
*ソースコードを公開している宣言的シングルプレイ Mod・トレーナー管理プラットフォーム — 統一規格 `.nmod` を核に設計。*

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-38B788.svg)](LICENSE)
[![Release](https://img.shields.io/badge/Release-v1.0.0-111514.svg)](https://github.com/OmaruKoma/Nekod/releases)
[![Mod Bucket](https://img.shields.io/badge/Official_Mods-Nekod--Mods-38B788.svg)](https://github.com/OmaruKoma/Nekod-Mods)

Nekod は、シングルプレイ用トレーナー、Cheat Engine の `.CT` テーブル、Unity（BepInEx Mono / IL2CPP）リフレクション Mod、Unreal Engine（RE-UE4SS）Lua Mod を、オープンで監査可能かつ安全にロールバックできる共通パッケージ形式 **`.nmod`** に統一します。デスクトップワークベンチで一元管理・併用できるほか、**任意の Unity / UE4SS `.nmod` をクライアント不要の単体 `.dll` / `.zip` としてワンクリック書き出し**も可能です。

---

## なぜ Nekod と `.nmod` を作ったのか？

シングルプレイ Mod 環境には、長年の 4 つの課題があります：
- **形式の分断：** 単体 `.exe` トレーナー、`.CT` テーブル、BepInEx `.dll`、UE4SS `.lua`、翻訳パッチがすべて別々の導入手順・操作体系を要求します。
- **ブラックボックスと汚れるゲームフォルダ：** 閉鎖バイナリは何を書き換えるか分からず、ゲーム更新で静かに壊れ、アンインストール後もゴミファイルが残りがちです。
- **クライアント囲い込み vs. 管理不在：** 専用クライアント必須の Mod は配布しづらく、逆にバラバラのプラグインには統一ホットキーやロールバックがありません。
- **AI 時代のギャップ：** AI は既にゲーム構造を解析できますが、毎回生コードやバイナリ注入を手書きさせると壊れやすく、監査や共有が困難です。

**`.nmod` は 1 つの宣言的コントラクトでこれらを解決します：**

| 観点 | 従来のトレーナー / 単体プラグイン | Nekod + `.nmod` |
| :--- | :--- | :--- |
| **パッケージ形式** | 分断（`.exe` / `.CT` / `.dll` / `.lua`） | エンジン横断の統一 `.nmod`（JSON Schema 厳格検証） |
| **透明性と安全性** | ブラックボックス実行・権限不明 | 可読マニフェスト + `SHA-256` 検証 + `(id, version, sha256)` 紐付けの **Default-Deny** 承認 |
| **ロールバックと復元** | 手動削除・残骸が残りやすい | LIFO メモリ復元（`PatchLedger`）+ ハッシュ台帳による無痕復元（`DeploymentLedger`） |
| **複数 Mod 併用** | ホットキー競合・UI バラバラ | 同一ゲームへの複数 `.nmod` 重ね掛け + 統一ホットキー + 透過 **RGB HUD オーバーレイ** |
| **配布の自由度** | クライアント依存または手動管理 | Nekod で集中管理しつつ、**単体 BepInEx `.dll` / RE-UE4SS `.zip` へワンクリック書き出し** |
| **AI 支援開発** | 毎回壊れやすい生コード生成 | `nekod-mcp`（読み取り専用調査）+ 6 つの Agent Skills → 検証済み `.nmod` 生成 |

---

## 2 つの純粋な体験

### 1. 一般プレイヤー向け — AI 不要・コード不要・完全オフライン
一般プレイヤーに AI モデル、API キー、MCP、コマンドラインは一切不要です。

- **モダンなワークベンチ（ダーク / ライト両対応・`EN` / `中文` / `日本語`）：** Tauri 2 + React + TypeScript 製。Steam / Epic / GOG ライブラリを自動検出し、ポータブル版やローカル `.exe` も `+` から即登録できます。
- **快適なローカルライブラリ管理：**
  - **実ウィンドウタイトル自動取得 + メモ欄の分離：** ゲーム起動後に実際の OS ウィンドウタイトルを自動取得して永続化しつつ、ユーザー独自のメモ（別名）を干渉せず管理・検索できます。
  - **`.exe` アイコンのオフライン自動抽出 & カスタムカバー：** Windows `.exe` から 64×64 透過 PNG アイコンを完全オフラインで自動抽出。任意のローカル画像をカバーとして Nekod の `AppData` にキャッシュでき、ゲームフォルダを一切汚しません。
- **公式 Mod ストア & ドラッグ＆ドロップ：** 標準で [`OmaruKoma/Nekod-Mods`](https://github.com/OmaruKoma/Nekod-Mods) を購読し、サードパーティの `registry.json` 追加や `.nmod` / `.zip` / `.ct` のウィンドウドロップにも対応。
- **シームレスな注入と操作：** **起動して自動注入（Play & Inject）**、自動アタッチ、複数 Mod 併用（機能 Mod + リアルタイム翻訳など）、クリック録音式グローバルホットキー、タスクトレイ常駐、クリックスルー **RGB HUD オーバーレイ**。
- **クライアント不要の単体書き出し：**
  - **Unity → 単体 BepInEx `.dll`：** `Insert` クリック GUI、`End` RGB HUD、`BepInEx/config/*.cfg` 永続化を内蔵した単一 `.dll` をビルド（`.NET SDK` 未導入時は `build.ps1` 付きソース `.zip` へ自動フォールバック）。
  - **Unreal Engine → 単体 RE-UE4SS `.zip`：** `enabled.txt`、UTF-8 BOM なし `Scripts/main.lua`、`RegisterKeyBind`、起動時自動 UI 翻訳を含む単体アーカイブを書き出し。

### 2. 制作者・AI 支援 Mod 開発向け（オプション）
任意の MCP 対応 AI クライアント（Claude Code / Cursor / Antigravity / Windsurf など）に **`nekod-mcp`**（読み書き厳格分離の 26 ツール）と 6 つのモデル非依存 **Agent Skills** を接続できます：

- **読み取り専用調査：** `inspect_game_environment`、`recommend_runtime_adapter`、`inspect_unity_assemblies`（Rust 製 ECMA-335 解析 + 名前空間フィルタ）、`read_game_logs`、`probe_unity_bridge`、`probe_ue4ss_bridge`、`analyze_ct_file`。
- **制御付き生成・検証：** `forge_nmod_package`、`pack_nmod_archive`、`verify_forged_mod_package`、`export_standalone_mod`。
- **6 つの Agent Skills**（[`skills/README.md`](skills/README.md)）：
  `nekod-mod-creator` · `nekod-unity-mod` · `nekod-unreal-mod` · `nekod-localization` · `nekod-mod-testing` · `nekod-mod-repair`。

<details>
<summary><strong>MCP 設定とプロンプト例（クリックして展開）</strong></summary>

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

- `--data-dir` を省略すると一時サンドボックス（`nekod-mcp-dev`）で動作します。接続後に **26 ツール**が表示されれば準備完了です。
- AI がゲームメモリを無断書き換えしたり、権限承認やアンチチート制限を回避することは設計上できません。生成された `.nmod` は必ず Nekod の Schema / SHA-256 / Default-Deny 確認を通過します。

</details>

---

## 対応エンジンとコンパニオンブリッジ

すべてのローダーとブリッジは **`DeploymentLedger`** で SHA-256 管理され、ワンクリックで導入・無痕復元できます。

| エンジン / ランタイム | アダプター | バージョン | 主な機能 |
| :--- | :--- | :--- | :--- |
| **Unity Mono (BepInEx 5)** | `unity_bridge_v1` | **`v0.5.7`**（`net472`・`netstandard.dll` 不要） | フィールド常時ロック、`@hips` LateUpdate クォータニオン SpinBot + AntiAim、Harmony `SilentAim` & `AutoFire`、頭部/弱点 `TargetLock`（樽などプロップ除外）、`DamageAura`、`HookSetField`、検証済みテクスチャ置換 |
| **Unity IL2CPP (BepInEx 6)** | `unity_bridge_v1` | **`v0.5.7`**（`net6.0`） | Mono 版と同等の全機能（IL2CPP 安全リフレクション、Harmony フック、`Il2CppStructArray` テクスチャ置換） |
| **Unreal Engine 4 / 5 (RE-UE4SS)** | `ue4ss_bridge_v1` | **`v0.7.3`** | ゲームスレッド単一フレームポンプ、File-IPC/TCP、UMG リアルタイム翻訳 + フォントフォールバック、UProperty ロック、三人称 SpinBot、AimLock、AutoFire、ネイティブ `ApplyDamage` KillAura |
| **ネイティブ / Cheat Engine `.CT`** | `declarative_patch_v1` | 内蔵 | 静的相対オフセット・ポインタチェーン・`aobscanmodule` パッチの LIFO ロールバック（`{$lua}` や `alloc()` は fail-closed 拒否） |
| **RE Engine / Godot** | `reframework` / `godot` | `v0.1.0` | 基本スクリプトブリッジ基盤 |

---

## クイックスタート

### プレイヤー（Windows x64）
1. **Releases** から `nekod-windows-x64-setup.exe` または `nekod-windows-x64-portable.zip` をダウンロード。
2. Nekod を起動すると Steam / Epic / GOG ゲームを自動検出。ローカルゲームは `+` からフォルダまたは `.exe` を追加。
3. **Mod ストア** から公式 `OmaruKoma/Nekod-Mods` を同期して導入するか、`.nmod` / `.ct` をウィンドウへドロップ。
4. 必要に応じてブリッジをワンクリック配備し、権限承認後に **「起動して自動注入」** をクリック。

### ソースからのビルド

```bash
# 1. フロントエンドビルド
npm --prefix apps/desktop install
npm --prefix apps/desktop run build

# 2. Rust フォーマット・Clippy・全テスト実行
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. 開発モード起動 / Release ビルド
cd apps/desktop && npm run tauri dev
./apps/desktop/node_modules/.bin/tauri build --no-bundle
```

---

## セキュリティとシングルプレイ方針

- **シングルプレイ専用：** アンチチート回避、ステルス注入、カーネル回避、オンライン不正機能は一切実装せず、アンチチート検出時は fail-closed で即中止します。
- **Default-Deny 権限管理：** すべての `.nmod` は要求権限を明示し、承認は `(trainer_id, version, manifest_sha256)` に厳格バインドされます。
- **完全オフラインプライバシー：** ライブラリ画像、`.exe` アイコン抽出、メモ、ウィンドウタイトルはすべてローカル SQLite / `AppData` に保存され、外部送信は一切行いません。

詳細は [`SECURITY.md`](SECURITY.md) および [`docs/security-and-permission-model.md`](docs/security-and-permission-model.md) を参照してください。

## License

[MIT + NO CLAUDE (MITNC-1.0)](LICENSE) に基づいてソースコードを公開しています。第 2 条で定義する Anthropic などの対象者には利用を許諾しません。再配布時には、著作権表示、許諾文および除外条項を保持してください。第三者のコンポーネントには各自のライセンスが適用されます。
