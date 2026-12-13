//! Standalone Mod Exporter (`unity_bridge_v1` -> single-file BepInEx `.dll`,
//! `ue4ss_bridge_v1` -> standalone RE-UE4SS Lua mod directory/zip).
//!
//! Converts declarative `.nmod` packages into standalone, self-contained mods that run
//! without the Nekod desktop client while preserving the same execution semantics.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use nekod_manifest::{
    FeatureCategory, FeatureControlType, RuntimeKind, TrainerManifest, validate_relative_path,
};
use nekod_runtime_api::RuntimeError;
use serde::Serialize;
use serde_json::{Value, json};

use crate::ue4ss_bridge::{
    Ue4ssBridgePayload, Ue4ssBridgeRuntime, Ue4ssFeatureBinding, build_scalar_persist_target,
    build_toggle_persist_target,
};
use crate::unity_bridge::{
    UnityActionStep, UnityBridgePayload, UnityBridgeProtocol, UnityBridgeRuntime,
    UnityFeatureBinding, UnityFlavor, UnityLoaderKind, build_invoke_method_call,
};

const UNITY_BRIDGE_SERVER_CS: &str =
    include_str!("../../../plugins/unity-nekod-bridge/BridgeServer.cs");
const UNITY_MINI_JSON_CS: &str = include_str!("../../../plugins/unity-nekod-bridge/MiniJson.cs");
const UNITY_STANDALONE_HOST_CS: &str = include_str!("templates/StandaloneModHost.cs");
const UE4SS_MAIN_LUA: &str = include_str!("../../../plugins/ue4ss-nekod-bridge/Scripts/main.lua");

/// Target runtime packaging kind produced by the standalone exporter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StandaloneTargetKind {
    UnityMono,
    UnityIl2cpp,
    UnrealUe4ss,
}

/// Input specification for generating a standalone mod project from a validated `.nmod` package.
#[derive(Debug, Clone)]
pub struct StandaloneExportRequest {
    pub package_dir: PathBuf,
    pub manifest: TrainerManifest,
    pub game_install_dir: Option<PathBuf>,
    pub fallback_bepinex_core_dir: Option<PathBuf>,
    pub profile_hotkeys: BTreeMap<String, String>,
}

/// Complete generated standalone project source/asset tree ready for compilation or zipping.
#[derive(Debug, Clone)]
pub struct GeneratedStandaloneProject {
    pub target_kind: StandaloneTargetKind,
    pub plugin_guid: String,
    pub plugin_name: String,
    pub plugin_version: String,
    pub assembly_name: String,
    pub unique_namespace: String,
    pub ue4ss_mod_folder: String,
    pub feature_count: usize,
    pub embedded_asset_count: usize,
    pub has_imgui_reference: bool,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Diagnostic readiness result for locally compiling a Unity standalone `.dll`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnityBuildReadiness {
    pub can_compile: bool,
    pub dotnet_bin: Option<PathBuf>,
    pub dotnet_version: Option<String>,
    pub bepinex_core_dir: Option<PathBuf>,
    pub unity_refs_dir: Option<PathBuf>,
    pub has_imgui: bool,
    pub missing_reasons: Vec<String>,
}

/// Compiled single-file BepInEx `.dll` artifact and build diagnostics.
#[derive(Debug, Clone)]
pub struct CompiledUnityDll {
    pub dll_bytes: Vec<u8>,
    pub has_imgui_menu: bool,
    pub dotnet_version: String,
    pub compiler_output: String,
}

#[derive(Debug, Clone, Serialize)]
struct RpcCallPlan {
    op: String,
    params: Value,
}

#[derive(Debug, Clone, Serialize)]
struct NumericTargetPlan {
    op: String,
    pin_id: String,
    class_name: String,
    field_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    scale: Option<f64>,
    reciprocal: bool,
}

#[derive(Debug, Clone, Serialize)]
struct StandaloneFeaturePlan {
    id: String,
    name: String,
    description: String,
    category: String,
    hud_label: String,
    hud_tag: String,
    control_type: String,
    hotkey: String,
    default_value: f64,
    min_value: f64,
    max_value: f64,
    step: f64,
    enable_calls: Vec<RpcCallPlan>,
    disable_calls: Vec<RpcCallPlan>,
    action_calls: Vec<RpcCallPlan>,
    numeric_targets: Vec<NumericTargetPlan>,
}

#[derive(Debug, Clone, Serialize)]
struct StandaloneModPlan {
    schema_version: String,
    mod_id: String,
    mod_name: String,
    mod_version: String,
    game_name: String,
    flavor_tag: String,
    default_menu_key: String,
    features: Vec<StandaloneFeaturePlan>,
}

fn feature_category_str(cat: FeatureCategory) -> &'static str {
    match cat {
        FeatureCategory::Player => "player",
        FeatureCategory::Inventory => "inventory",
        FeatureCategory::World => "world",
        FeatureCategory::Time => "time",
        FeatureCategory::Economy => "economy",
        FeatureCategory::Camera => "camera",
        FeatureCategory::Other => "other",
    }
}

fn english_overlay_title(id: &str) -> String {
    let mut out = String::new();
    for seg in id.split(['-', '_', '.']) {
        if seg.is_empty() {
            continue;
        }
        let mut chars = seg.chars();
        if let Some(first) = chars.next() {
            for up in first.to_uppercase() {
                out.push(up);
            }
            out.extend(chars);
        }
    }
    if out.is_empty() {
        "Module".to_owned()
    } else {
        out
    }
}

fn resolve_hud_label_and_tag(feature_id: &str) -> (String, String) {
    let mapped: Option<(&'static str, &'static str)> = match feature_id {
        "god-mode" => Some(("GodMode", "Invincible")),
        "infinite-ammo" => Some(("InfAmmo", "99/99")),
        "no-recoil" => Some(("NoRecoil", "0-Spread")),
        "infinite-stamina" => Some(("InfStamina", "Max")),
        "infinite-grenades" => Some(("InfGrenades", "Max")),
        "infinite-seiryoku-powerup" => Some(("PowerUp", "Seiryoku")),
        "auto-lock-enemy" => Some(("AimLock", "Neck/Near")),
        "auto-lock-ads" => Some(("ADSAimbot", "Neck/ADS")),
        "auto-fire" => Some(("AutoFire", "Rapid Trigger")),
        "spinbot-third-person" => Some(("SpinBot", "3rd-Person")),
        "spinbot-armature" => Some(("SpinBot", "720° LateUpdate")),
        "god-mode-hp" => Some(("GodMode", "99999 HP")),
        "infinite-burst-boost" => Some(("InfBurst", "9999")),
        "super-armor" => Some(("SuperArmor", "Unbreakable")),
        "paralyze-guard" => Some(("ParaGuard", "Immune")),
        "shot-guard" => Some(("ShotGuard", "Deflect")),
        "undress-female" => Some(("Undress", "Female")),
        "undress-male" => Some(("Undress", "Male")),
        "uncensor-material-slot" => Some(("UncensorSlot", "Verified PNG")),
        "playable-lily" => Some(("PlayableLily", "CharSwap")),
        "lily-god-mode" => Some(("LilyGodMode", "Inf HP/MP")),
        "lily-ex-combat-kit" => Some(("LilyEXKit", "EX/Homing")),
        "lily-super-armor" => Some(("LilyArmor", "SuperArmor")),
        "lily-active-bits" => Some(("LilyBits", "Funnels")),
        "lily-move-speed" => Some(("LilySpeed", "")),
        "reload-battle-now" => Some(("ReloadBattle", "")),
        "lily-sword-mode" => Some(("SwordMode", "")),
        "lily-gun-mode" => Some(("GunMode", "")),
        "lily-multiple-homing" => Some(("MultiHoming", "")),
        "lily-defence-homing" => Some(("DefHoming", "")),
        "lily-lockon-all" => Some(("LockonAll", "")),
        "lily-unique-gun" => Some(("LilyBeam", "UniqueG")),
        "lily-unique-sword" => Some(("LilyNuke", "UniqueS")),
        "refill-hp" => Some(("RefillHP", "")),
        "costume-naked" => Some(("CostumeNaked", "")),
        "costume-combat-heavy" => Some(("CostumeHeavy", "")),
        "costume-swim1" => Some(("CostumeSwim", "")),
        "time-pause" => Some(("FreezeTime", "Pause")),
        "kill-aura" => Some(("KillAura", "35m Native")),
        "debug-camera" => Some(("FreeCam", "Debug")),
        "one-hit-kill" => Some(("OneHitKill", "99999")),
        "full-auto-fire" => Some(("FullAuto", "Continuous")),
        "no-move-slowdown" => Some(("NoSlowdown", "Walk/Fire")),
        "rare-loot-finder" => Some(("RareLoot", "5.0x Score")),
        "damage-multiplier" => Some(("DamageMult", "")),
        "move-speed" => Some(("MoveSpeed", "")),
        "reload-speed" => Some(("FastReload", "")),
        "game-speed" => Some(("GameSpeed", "")),
        _ => None,
    };
    match mapped {
        Some((label, tag)) => (label.to_owned(), tag.to_owned()),
        None => (english_overlay_title(feature_id), String::new()),
    }
}

fn control_type_str(ct: FeatureControlType) -> &'static str {
    match ct {
        FeatureControlType::Toggle => "toggle",
        FeatureControlType::Action => "action",
        FeatureControlType::Integer => "integer",
        FeatureControlType::Float => "float",
    }
}

fn sanitize_csharp_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut cap_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if cap_next {
                out.push(ch.to_ascii_uppercase());
                cap_next = false;
            } else {
                out.push(ch);
            }
        } else {
            cap_next = true;
        }
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'M');
    }
    out
}

fn sanitize_assembly_name(raw: &str) -> String {
    let ident = sanitize_csharp_ident(raw, "NekodMod");
    if ident.len() > 64 {
        ident[..64].to_owned()
    } else {
        ident
    }
}

fn sanitize_folder_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
            out.push(ch);
        } else if ch == '.' || ch == ' ' {
            out.push('_');
        }
    }
    if out.is_empty() {
        "NekodStandaloneMod".to_owned()
    } else {
        out
    }
}

fn escape_csharp_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn escape_xml(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn format_three_part_version(ver: &impl std::fmt::Display) -> String {
    let raw = ver.to_string();
    let core = raw.split(['-', '+']).next().unwrap_or("1.0.0");
    let parts: Vec<&str> = core.split('.').take(3).collect();
    match parts.as_slice() {
        [a, b, c] => format!("{a}.{b}.{c}"),
        [a, b] => format!("{a}.{b}.0"),
        [a] if !a.is_empty() => format!("{a}.0.0"),
        _ => "1.0.0".to_owned(),
    }
}

fn read_verified_package_asset(
    package_dir: &Path,
    manifest: &TrainerManifest,
    asset_path: &str,
) -> Result<(String, Vec<u8>), RuntimeError> {
    validate_relative_path(asset_path).map_err(|e| {
        RuntimeError::InvalidPayload(format!("unsafe embedded asset path '{asset_path}': {e}"))
    })?;
    let norm = asset_path.replace('\\', "/");
    let declared = manifest
        .artifacts
        .iter()
        .any(|a| a.filename.replace('\\', "/") == norm);
    if !declared {
        return Err(RuntimeError::InvalidPayload(format!(
            "asset '{norm}' is not declared in manifest.artifacts"
        )));
    }

    let pkg_canon = fs::canonicalize(package_dir).map_err(|e| {
        RuntimeError::InvalidPayload(format!(
            "cannot resolve package_dir '{}': {e}",
            package_dir.display()
        ))
    })?;
    let src = pkg_canon.join(&norm);
    let src_canon = fs::canonicalize(&src).map_err(|e| {
        RuntimeError::InvalidPayload(format!("missing mod asset '{}': {e}", src.display()))
    })?;
    if !src_canon.starts_with(&pkg_canon) || !src_canon.is_file() {
        return Err(RuntimeError::InvalidPayload(format!(
            "asset '{norm}' escapes package_dir or is not a file"
        )));
    }
    let bytes = fs::read(&src_canon)
        .map_err(|e| RuntimeError::InvalidPayload(format!("failed reading asset '{norm}': {e}")))?;
    Ok((norm, bytes))
}

fn detect_dotnet_cli() -> Option<(PathBuf, String)> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let exe = dir.join(if cfg!(windows) {
                "dotnet.exe"
            } else {
                "dotnet"
            });
            if exe.is_file() {
                candidates.push(exe);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            let exe = PathBuf::from(pf).join("dotnet").join("dotnet.exe");
            if exe.is_file() && !candidates.contains(&exe) {
                candidates.push(exe);
            }
        }
        let fallback = PathBuf::from(r"C:\Program Files\dotnet\dotnet.exe");
        if fallback.is_file() && !candidates.contains(&fallback) {
            candidates.push(fallback);
        }
    }

    for exe in candidates {
        if let Ok(out) = Command::new(&exe).arg("--version").output()
            && out.status.success()
        {
            let ver = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !ver.is_empty() {
                return Some((exe, ver));
            }
        }
    }
    None
}

fn find_unity_managed_dir(game_install_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(game_install_dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.to_ascii_lowercase().ends_with("_data") {
            let managed = p.join("Managed");
            if managed.join("UnityEngine.CoreModule.dll").is_file()
                || managed.join("UnityEngine.dll").is_file()
            {
                return Some(managed);
            }
        }
    }
    None
}

/// Checks whether local `.NET SDK`, BepInEx core DLLs, and Unity reference assemblies are
/// available to compile a single-file Unity standalone `.dll` on this machine.
pub fn inspect_unity_standalone_readiness(
    target_kind: StandaloneTargetKind,
    game_install_dir: Option<&Path>,
    fallback_bepinex_core_dir: Option<&Path>,
) -> UnityBuildReadiness {
    let mut missing = Vec::new();
    let (dotnet_bin, dotnet_version) = match detect_dotnet_cli() {
        Some((bin, ver)) => (Some(bin), Some(ver)),
        None => {
            missing.push(
                ".NET SDK (`dotnet`) was not found on PATH; install .NET 6/8+ SDK to compile .dll directly"
                    .to_owned(),
            );
            (None, None)
        }
    };

    if target_kind == StandaloneTargetKind::UnrealUe4ss {
        return UnityBuildReadiness {
            can_compile: false,
            dotnet_bin,
            dotnet_version,
            bepinex_core_dir: None,
            unity_refs_dir: None,
            has_imgui: false,
            missing_reasons: vec![
                "Unreal UE4SS mods export as Lua packages, not .NET DLLs".to_owned(),
            ],
        };
    }

    let candidate_bep_dirs: Vec<PathBuf> = [
        game_install_dir.map(|g| g.join("BepInEx").join("core")),
        fallback_bepinex_core_dir.map(Path::to_path_buf),
    ]
    .into_iter()
    .flatten()
    .collect();

    let (bepinex_core_dir, unity_refs_dir, has_imgui) = match target_kind {
        StandaloneTargetKind::UnityIl2cpp => {
            let core = candidate_bep_dirs.into_iter().find(|d| {
                d.join("0Harmony.dll").is_file()
                    && d.join("BepInEx.Core.dll").is_file()
                    && d.join("BepInEx.Unity.IL2CPP.dll").is_file()
                    && d.join("Il2CppInterop.Runtime.dll").is_file()
            });
            if core.is_none() {
                missing.push(
                    "BepInEx 6 IL2CPP core DLLs (0Harmony.dll, BepInEx.Core.dll, BepInEx.Unity.IL2CPP.dll, Il2CppInterop.Runtime.dll) not found in <Game>/BepInEx/core"
                        .to_owned(),
                );
            }

            let mut refs = None;
            let mut imgui = false;
            if let Some(gdir) = game_install_dir {
                let interop = gdir.join("BepInEx").join("interop");
                if interop.join("Il2Cppmscorlib.dll").is_file()
                    && (interop.join("UnityEngine.CoreModule.dll").is_file()
                        || interop.join("UnityEngine.dll").is_file())
                {
                    imgui = interop.join("UnityEngine.IMGUIModule.dll").is_file();
                    refs = Some(interop);
                } else {
                    missing.push(
                        "BepInEx IL2CPP interop assemblies (<Game>/BepInEx/interop/Il2Cppmscorlib.dll & UnityEngine.CoreModule.dll) not found — launch the game once with BepInEx 6 so it generates interop DLLs"
                            .to_owned(),
                    );
                }
            } else {
                missing.push(
                    "IL2CPP standalone compilation requires game_install_dir with <Game>/BepInEx/interop"
                        .to_owned(),
                );
            }
            (core, refs, imgui)
        }
        StandaloneTargetKind::UnityMono => {
            let core = candidate_bep_dirs
                .into_iter()
                .find(|d| d.join("0Harmony.dll").is_file() && d.join("BepInEx.dll").is_file());
            if core.is_none() {
                missing.push(
                    "BepInEx 5 Mono core DLLs (0Harmony.dll, BepInEx.dll) not found in <Game>/BepInEx/core or cached loader"
                        .to_owned(),
                );
            }

            let mut refs = None;
            let mut imgui = false;
            if let Some(gdir) = game_install_dir {
                if let Some(managed) = find_unity_managed_dir(gdir) {
                    imgui = managed.join("UnityEngine.IMGUIModule.dll").is_file()
                        || (managed.join("UnityEngine.dll").is_file()
                            && !managed.join("UnityEngine.CoreModule.dll").is_file());
                    refs = Some(managed);
                } else {
                    missing.push(
                        "Unity Managed assemblies (*_Data/Managed/UnityEngine*.dll) not found under game_install_dir"
                            .to_owned(),
                    );
                }
            } else {
                missing.push(
                    "Mono standalone compilation requires game_install_dir containing *_Data/Managed"
                        .to_owned(),
                );
            }
            (core, refs, imgui)
        }
        StandaloneTargetKind::UnrealUe4ss => unreachable!(),
    };

    let can_compile = dotnet_bin.is_some()
        && bepinex_core_dir.is_some()
        && unity_refs_dir.is_some()
        && missing.is_empty();

    UnityBuildReadiness {
        can_compile,
        dotnet_bin,
        dotnet_version,
        bepinex_core_dir,
        unity_refs_dir,
        has_imgui,
        missing_reasons: missing,
    }
}

/// Generates a self-contained standalone mod project (Unity C# + `.csproj` or RE-UE4SS Lua)
/// from a validated `.nmod` directory and `TrainerManifest`.
pub fn generate_standalone_project(
    req: &StandaloneExportRequest,
) -> Result<GeneratedStandaloneProject, RuntimeError> {
    let ep_rel = &req.manifest.runtime.entrypoint;
    validate_relative_path(ep_rel).map_err(|e| {
        RuntimeError::InvalidPayload(format!("unsafe runtime.entrypoint '{ep_rel}': {e}"))
    })?;
    let ep_path = req.package_dir.join(ep_rel);
    let raw_payload = fs::read_to_string(&ep_path).map_err(|e| {
        RuntimeError::InvalidPayload(format!(
            "failed reading runtime entrypoint '{}': {e}",
            ep_path.display()
        ))
    })?;

    match req.manifest.runtime.kind {
        RuntimeKind::UnityBridgeV1 => {
            let payload: UnityBridgePayload = serde_json::from_str(&raw_payload).map_err(|e| {
                RuntimeError::InvalidPayload(format!("invalid unity_bridge_v1 JSON: {e}"))
            })?;
            UnityBridgeRuntime::validate_payload(&payload)?;
            if payload.protocol == UnityBridgeProtocol::UnityExplorerMcpHttpV1 {
                return Err(RuntimeError::InvalidPayload(
                    "standalone DLL export requires nekod_json_line_v1 bindings (not unity_explorer_mcp_http_v1)"
                        .to_owned(),
                ));
            }
            if payload.loader == UnityLoaderKind::Melonloader {
                return Err(RuntimeError::InvalidPayload(
                    "standalone DLL export currently targets BepInEx 5 Mono and BepInEx 6 IL2CPP (not MelonLoader)"
                        .to_owned(),
                ));
            }
            generate_unity_standalone_project(req, &payload)
        }
        RuntimeKind::Ue4ssBridgeV1 => {
            let payload: Ue4ssBridgePayload = serde_json::from_str(&raw_payload).map_err(|e| {
                RuntimeError::InvalidPayload(format!("invalid ue4ss_bridge_v1 JSON: {e}"))
            })?;
            Ue4ssBridgeRuntime::validate_payload(&payload)?;
            generate_ue4ss_standalone_project(req, &payload)
        }
        other => Err(RuntimeError::InvalidPayload(format!(
            "standalone mod export is not supported for runtime kind '{other:?}' (supports unity_bridge_v1 and ue4ss_bridge_v1)"
        ))),
    }
}

fn translate_unity_binding(
    binding: &UnityFeatureBinding,
    feat_meta: &nekod_manifest::TrainerFeature,
    package_dir: &Path,
    manifest: &TrainerManifest,
    hotkey: String,
    embedded_assets: &mut BTreeMap<String, Vec<u8>>,
) -> Result<StandaloneFeaturePlan, RuntimeError> {
    let mut enable_calls = Vec::new();
    let mut disable_calls = Vec::new();
    let mut action_calls = Vec::new();
    let mut numeric_targets = Vec::new();

    match binding {
        UnityFeatureBinding::ToggleField {
            feature_id,
            class_name,
            field_name,
            enabled_value,
            disabled_value,
            persist,
            extra_targets,
        } => {
            let mut targets = Vec::with_capacity(1 + extra_targets.len());
            targets.push((
                class_name.clone(),
                field_name.clone(),
                enabled_value.clone(),
                disabled_value.clone(),
            ));
            for extra in extra_targets {
                targets.push((
                    extra.class_name.clone(),
                    extra.field_name.clone(),
                    extra.enabled_value.clone(),
                    extra.disabled_value.clone(),
                ));
            }
            for (idx, (cls, fld, en_val, dis_val)) in targets.into_iter().enumerate() {
                if *persist {
                    let pin_id = format!("{feature_id}:{idx}");
                    enable_calls.push(RpcCallPlan {
                        op: "pin_field".to_owned(),
                        params: json!({
                            "id": pin_id,
                            "class_name": cls,
                            "field_name": fld,
                            "value": en_val
                        }),
                    });
                    disable_calls.push(RpcCallPlan {
                        op: "unpin_field".to_owned(),
                        params: json!({
                            "id": pin_id,
                            "class_name": cls,
                            "field_name": fld,
                            "restore_value": dis_val
                        }),
                    });
                } else {
                    enable_calls.push(RpcCallPlan {
                        op: "set_field".to_owned(),
                        params: json!({
                            "class_name": cls,
                            "field_name": fld,
                            "value": en_val
                        }),
                    });
                    disable_calls.push(RpcCallPlan {
                        op: "set_field".to_owned(),
                        params: json!({
                            "class_name": cls,
                            "field_name": fld,
                            "value": dis_val
                        }),
                    });
                }
            }
        }
        UnityFeatureBinding::SetField {
            feature_id,
            class_name,
            field_name,
            persist,
            scale,
            reciprocal,
            extra_targets,
        } => {
            let op = if *persist { "pin_field" } else { "set_field" };
            numeric_targets.push(NumericTargetPlan {
                op: op.to_owned(),
                pin_id: format!("{feature_id}:0"),
                class_name: class_name.clone(),
                field_name: field_name.clone(),
                scale: *scale,
                reciprocal: *reciprocal,
            });
            for (idx, extra) in extra_targets.iter().enumerate() {
                numeric_targets.push(NumericTargetPlan {
                    op: op.to_owned(),
                    pin_id: format!("{feature_id}:{}", idx + 1),
                    class_name: extra.class_name.clone(),
                    field_name: extra.field_name.clone(),
                    scale: extra.scale,
                    reciprocal: extra.reciprocal,
                });
            }
        }
        UnityFeatureBinding::InvokeMethod {
            class_name,
            method_name,
            args,
            pre_steps,
            ..
        } => {
            for step in pre_steps {
                match step {
                    UnityActionStep::SetField {
                        class_name: sc,
                        field_name: sf,
                        value,
                    } => action_calls.push(RpcCallPlan {
                        op: "set_field".to_owned(),
                        params: json!({
                            "class_name": sc,
                            "field_name": sf,
                            "value": value
                        }),
                    }),
                    UnityActionStep::CopyField {
                        from_class,
                        from_field,
                        to_class,
                        to_field,
                    } => action_calls.push(RpcCallPlan {
                        op: "copy_field".to_owned(),
                        params: json!({
                            "from_class": from_class,
                            "from_field": from_field,
                            "to_class": to_class,
                            "to_field": to_field
                        }),
                    }),
                    UnityActionStep::InvokeMethod {
                        class_name: sc,
                        method_name: sm,
                        args: sargs,
                    } => {
                        let (op, params) = build_invoke_method_call(sc, sm, sargs);
                        action_calls.push(RpcCallPlan {
                            op: op.to_owned(),
                            params,
                        });
                    }
                }
            }
            let (op, params) = build_invoke_method_call(class_name, method_name, args);
            action_calls.push(RpcCallPlan {
                op: op.to_owned(),
                params,
            });
        }
        UnityFeatureBinding::TargetLock {
            feature_id,
            player_class,
            camera_class,
            target_class,
            lock_method,
            unlock_method,
            alive_checks,
            max_range,
            height_offset,
            lock_speed,
            require_collider,
            interval_ms,
            player_tags,
        } => {
            let mut pin_map = serde_json::Map::new();
            pin_map.insert("id".to_owned(), json!(feature_id));
            pin_map.insert("player_class".to_owned(), json!(player_class));
            pin_map.insert("camera_class".to_owned(), json!(camera_class));
            pin_map.insert("target_class".to_owned(), json!(target_class));
            pin_map.insert("lock_method".to_owned(), json!(lock_method));
            pin_map.insert("unlock_method".to_owned(), json!(unlock_method));
            pin_map.insert("alive_checks".to_owned(), json!(alive_checks));
            pin_map.insert("max_range".to_owned(), json!(max_range));
            pin_map.insert("height_offset".to_owned(), json!(height_offset));
            pin_map.insert("lock_speed".to_owned(), json!(lock_speed));
            pin_map.insert("require_collider".to_owned(), json!(require_collider));
            pin_map.insert("interval_ms".to_owned(), json!(interval_ms));
            if !player_tags.is_empty() {
                pin_map.insert("player_tags".to_owned(), json!(player_tags));
            }
            enable_calls.push(RpcCallPlan {
                op: "pin_target_lock".to_owned(),
                params: Value::Object(pin_map),
            });
            disable_calls.push(RpcCallPlan {
                op: "unpin_target_lock".to_owned(),
                params: json!({ "id": feature_id }),
            });
        }
        UnityFeatureBinding::DamageAura {
            feature_id,
            player_class,
            target_class,
            require_active_class,
            exclude_bool_field,
            damage_amount,
            radius,
            interval_ms,
            handlers,
            player_tags,
        } => {
            let mut pin_map = serde_json::Map::new();
            pin_map.insert("id".to_owned(), json!(feature_id));
            pin_map.insert("player_class".to_owned(), json!(player_class));
            pin_map.insert("target_class".to_owned(), json!(target_class));
            if let Some(req_cls) = require_active_class
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("require_active_class".to_owned(), json!(req_cls));
            }
            if let Some(ex_fld) = exclude_bool_field
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("exclude_bool_field".to_owned(), json!(ex_fld));
            }
            pin_map.insert("damage_amount".to_owned(), json!(damage_amount));
            pin_map.insert("radius".to_owned(), json!(radius));
            pin_map.insert("interval_ms".to_owned(), json!(interval_ms));
            pin_map.insert("handlers".to_owned(), json!(handlers));
            if !player_tags.is_empty() {
                pin_map.insert("player_tags".to_owned(), json!(player_tags));
            }
            enable_calls.push(RpcCallPlan {
                op: "pin_damage_aura".to_owned(),
                params: Value::Object(pin_map),
            });
            disable_calls.push(RpcCallPlan {
                op: "unpin_damage_aura".to_owned(),
                params: json!({ "id": feature_id }),
            });
        }
        UnityFeatureBinding::SpinBot {
            feature_id,
            player_class,
            target_class,
            require_active_class,
            spin_node_path,
            spin_local,
            late_update,
            animated_bone,
            anti_aim_pitch,
            roll_field,
            roll_speed_deg,
            orbit_radius,
            orbit_speed_deg,
            height_offset,
            aim_at_target,
            max_range,
            require_alive,
            alive_checks,
            interval_ms,
            player_tags,
        } => {
            let mut pin_map = serde_json::Map::new();
            pin_map.insert("id".to_owned(), json!(feature_id));
            pin_map.insert("player_class".to_owned(), json!(player_class));
            if let Some(tcls) = target_class.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("target_class".to_owned(), json!(tcls));
            }
            if let Some(req_cls) = require_active_class
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("require_active_class".to_owned(), json!(req_cls));
            }
            if let Some(node) = spin_node_path.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("spin_node_path".to_owned(), json!(node));
            }
            if let Some(fld) = roll_field.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("roll_field".to_owned(), json!(fld));
            }
            pin_map.insert("spin_local".to_owned(), json!(spin_local));
            pin_map.insert("late_update".to_owned(), json!(late_update));
            if let Some(anim_bone) = animated_bone {
                pin_map.insert("animated_bone".to_owned(), json!(anim_bone));
            }
            if anti_aim_pitch.abs() > 0.01 {
                pin_map.insert("anti_aim_pitch".to_owned(), json!(anti_aim_pitch));
            }
            pin_map.insert("roll_speed_deg".to_owned(), json!(roll_speed_deg));
            pin_map.insert("orbit_radius".to_owned(), json!(orbit_radius));
            pin_map.insert("orbit_speed_deg".to_owned(), json!(orbit_speed_deg));
            pin_map.insert("height_offset".to_owned(), json!(height_offset));
            pin_map.insert("aim_at_target".to_owned(), json!(aim_at_target));
            pin_map.insert("max_range".to_owned(), json!(max_range));
            pin_map.insert("require_alive".to_owned(), json!(require_alive));
            pin_map.insert("alive_checks".to_owned(), json!(alive_checks));
            pin_map.insert("interval_ms".to_owned(), json!(interval_ms));
            if !player_tags.is_empty() {
                pin_map.insert("player_tags".to_owned(), json!(player_tags));
            }
            enable_calls.push(RpcCallPlan {
                op: "pin_spinbot".to_owned(),
                params: Value::Object(pin_map),
            });
            disable_calls.push(RpcCallPlan {
                op: "unpin_spinbot".to_owned(),
                params: json!({ "id": feature_id }),
            });
        }
        UnityFeatureBinding::SilentAim {
            feature_id,
            player_class,
            target_class,
            require_active_class,
            shooter_class,
            shoot_method,
            weapon_class,
            weapon_shoot_method,
            align_class,
            align_method,
            weakspot_class,
            weakspot_weight_field,
            alive_checks,
            max_range,
            height_offset,
            interval_ms,
            auto_fire,
            auto_fire_interval_ms,
            auto_fire_weapon_field,
            auto_fire_ammo_field,
            auto_fire_cooldown_field,
            player_tags,
        } => {
            let mut pin_map = serde_json::Map::new();
            pin_map.insert("id".to_owned(), json!(feature_id));
            pin_map.insert("player_class".to_owned(), json!(player_class));
            pin_map.insert("target_class".to_owned(), json!(target_class));
            if let Some(req_cls) = require_active_class
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("require_active_class".to_owned(), json!(req_cls));
            }
            if let Some(sc) = shooter_class.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("shooter_class".to_owned(), json!(sc));
            }
            if let Some(sm) = shoot_method.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("shoot_method".to_owned(), json!(sm));
            }
            if let Some(wc) = weapon_class.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("weapon_class".to_owned(), json!(wc));
            }
            if let Some(wsm) = weapon_shoot_method
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("weapon_shoot_method".to_owned(), json!(wsm));
            }
            if let Some(ac) = align_class.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("align_class".to_owned(), json!(ac));
            }
            if let Some(am) = align_method.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("align_method".to_owned(), json!(am));
            }
            if let Some(wsc) = weakspot_class.as_deref().filter(|s| !s.trim().is_empty()) {
                pin_map.insert("weakspot_class".to_owned(), json!(wsc));
            }
            if let Some(wswf) = weakspot_weight_field
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("weakspot_weight_field".to_owned(), json!(wswf));
            }
            pin_map.insert("alive_checks".to_owned(), json!(alive_checks));
            pin_map.insert("max_range".to_owned(), json!(max_range));
            pin_map.insert("height_offset".to_owned(), json!(height_offset));
            pin_map.insert("interval_ms".to_owned(), json!(interval_ms));
            pin_map.insert("auto_fire".to_owned(), json!(auto_fire));
            pin_map.insert(
                "auto_fire_interval_ms".to_owned(),
                json!(auto_fire_interval_ms),
            );
            if let Some(wf) = auto_fire_weapon_field
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("auto_fire_weapon_field".to_owned(), json!(wf));
            }
            if let Some(af) = auto_fire_ammo_field
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("auto_fire_ammo_field".to_owned(), json!(af));
            }
            if let Some(cf) = auto_fire_cooldown_field
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                pin_map.insert("auto_fire_cooldown_field".to_owned(), json!(cf));
            }
            if !player_tags.is_empty() {
                pin_map.insert("player_tags".to_owned(), json!(player_tags));
            }
            enable_calls.push(RpcCallPlan {
                op: "pin_silent_aim".to_owned(),
                params: Value::Object(pin_map),
            });
            disable_calls.push(RpcCallPlan {
                op: "unpin_silent_aim".to_owned(),
                params: json!({ "id": feature_id }),
            });
        }
        UnityFeatureBinding::SetGameObjectActive {
            game_object_name,
            game_object_prefix,
            game_object_names,
            game_object_prefixes,
            enabled_active,
            disabled_active,
            include_inactive,
            ..
        } => {
            let build_go = |active_flag: bool| {
                let mut m = serde_json::Map::new();
                if let Some(n) = game_object_name {
                    m.insert("game_object_name".to_owned(), json!(n));
                }
                if let Some(pfx) = game_object_prefix {
                    m.insert("game_object_prefix".to_owned(), json!(pfx));
                }
                if !game_object_names.is_empty() {
                    m.insert("game_object_names".to_owned(), json!(game_object_names));
                }
                if !game_object_prefixes.is_empty() {
                    m.insert(
                        "game_object_prefixes".to_owned(),
                        json!(game_object_prefixes),
                    );
                }
                m.insert("active".to_owned(), json!(active_flag));
                m.insert("include_inactive".to_owned(), json!(include_inactive));
                Value::Object(m)
            };
            if feat_meta.control_type == FeatureControlType::Action {
                action_calls.push(RpcCallPlan {
                    op: "set_gameobject_active".to_owned(),
                    params: build_go(*enabled_active),
                });
            } else {
                enable_calls.push(RpcCallPlan {
                    op: "set_gameobject_active".to_owned(),
                    params: build_go(*enabled_active),
                });
                disable_calls.push(RpcCallPlan {
                    op: "set_gameobject_active".to_owned(),
                    params: build_go(disabled_active.unwrap_or(!*enabled_active)),
                });
            }
        }
        UnityFeatureBinding::CopyField {
            from_class,
            from_field,
            to_class,
            to_field,
            ..
        } => {
            let call = RpcCallPlan {
                op: "copy_field".to_owned(),
                params: json!({
                    "from_class": from_class,
                    "from_field": from_field,
                    "to_class": to_class,
                    "to_field": to_field
                }),
            };
            if feat_meta.control_type == FeatureControlType::Action {
                action_calls.push(call);
            } else {
                enable_calls.push(call);
            }
        }
        UnityFeatureBinding::ReplaceTextureMaterial {
            feature_id,
            renderer_name_prefix,
            renderer_name_prefixes,
            material_name_prefix,
            material_name_prefixes,
            asset_path,
            shader_name,
            color,
        } => {
            let (norm_asset, bytes) =
                read_verified_package_asset(package_dir, manifest, asset_path)?;
            embedded_assets.insert(norm_asset.clone(), bytes);

            let mat_id = format!("mat:{feature_id}");
            let mut m = serde_json::Map::new();
            m.insert("id".to_owned(), json!(mat_id));
            m.insert(
                "texture_resource".to_owned(),
                json!(format!("nekod_assets/{norm_asset}")),
            );
            if let Some(rp) = renderer_name_prefix {
                m.insert("renderer_name_prefix".to_owned(), json!(rp));
            }
            if !renderer_name_prefixes.is_empty() {
                m.insert(
                    "renderer_name_prefixes".to_owned(),
                    json!(renderer_name_prefixes),
                );
            }
            if let Some(mp) = material_name_prefix {
                m.insert("material_name_prefix".to_owned(), json!(mp));
            }
            if !material_name_prefixes.is_empty() {
                m.insert(
                    "material_name_prefixes".to_owned(),
                    json!(material_name_prefixes),
                );
            }
            if let Some(sh) = shader_name {
                m.insert("shader_name".to_owned(), json!(sh));
            }
            if let Some(rgba) = color {
                m.insert("color".to_owned(), json!(rgba));
            }
            enable_calls.push(RpcCallPlan {
                op: "replace_texture_material".to_owned(),
                params: Value::Object(m),
            });
            disable_calls.push(RpcCallPlan {
                op: "restore_texture_material".to_owned(),
                params: json!({ "id": mat_id }),
            });
        }
        UnityFeatureBinding::HookSetField {
            feature_id,
            hook_class,
            hook_method,
            timing,
            param_count,
            apply_immediately,
            writes,
        } => {
            let hook_id = format!("hook:{feature_id}");
            let mut m = serde_json::Map::new();
            m.insert("id".to_owned(), json!(hook_id));
            m.insert("hook_class".to_owned(), json!(hook_class));
            m.insert("hook_method".to_owned(), json!(hook_method));
            m.insert(
                "timing".to_owned(),
                json!(timing.trim().to_ascii_lowercase()),
            );
            if let Some(cnt) = param_count {
                m.insert("param_count".to_owned(), json!(cnt));
            }
            m.insert("apply_immediately".to_owned(), json!(apply_immediately));
            m.insert("writes".to_owned(), json!(writes));
            enable_calls.push(RpcCallPlan {
                op: "pin_method_hook".to_owned(),
                params: Value::Object(m),
            });
            disable_calls.push(RpcCallPlan {
                op: "unpin_method_hook".to_owned(),
                params: json!({ "id": hook_id }),
            });
        }
    }

    let (default_value, min_value, max_value, step) = match &feat_meta.value_range {
        Some(vr) => (vr.default, vr.min, vr.max, vr.step),
        None => (1.0, 0.0, 10.0, 0.5),
    };

    let (hud_label, hud_tag) = resolve_hud_label_and_tag(&feat_meta.id);
    Ok(StandaloneFeaturePlan {
        id: feat_meta.id.clone(),
        name: feat_meta.name.clone(),
        description: feat_meta.description.clone(),
        category: feature_category_str(feat_meta.category).to_owned(),
        hud_label,
        hud_tag,
        control_type: control_type_str(feat_meta.control_type).to_owned(),
        hotkey,
        default_value,
        min_value,
        max_value,
        step,
        enable_calls,
        disable_calls,
        action_calls,
        numeric_targets,
    })
}

fn generate_unity_standalone_project(
    req: &StandaloneExportRequest,
    payload: &UnityBridgePayload,
) -> Result<GeneratedStandaloneProject, RuntimeError> {
    let target_kind = match payload.flavor {
        UnityFlavor::Mono => StandaloneTargetKind::UnityMono,
        UnityFlavor::Il2cpp => StandaloneTargetKind::UnityIl2cpp,
    };

    let binding_by_id: BTreeMap<String, &UnityFeatureBinding> = payload
        .features
        .iter()
        .map(|b| (unity_binding_id(b).to_owned(), b))
        .collect();

    let mut embedded_assets = BTreeMap::new();
    let mut plan_features = Vec::new();
    for feat in &req.manifest.features {
        let binding = binding_by_id.get(&feat.id).ok_or_else(|| {
            RuntimeError::InvalidPayload(format!(
                "manifest feature '{}' has no matching binding in unity_bridge_v1 payload",
                feat.id
            ))
        })?;
        let hotkey = req
            .profile_hotkeys
            .get(&feat.id)
            .cloned()
            .or_else(|| feat.default_hotkey.clone())
            .unwrap_or_default();
        plan_features.push(translate_unity_binding(
            binding,
            feat,
            &req.package_dir,
            &req.manifest,
            hotkey,
            &mut embedded_assets,
        )?);
    }

    let mod_version = format_three_part_version(&req.manifest.version);
    let game_name = if req.manifest.target_game.game_name.trim().is_empty() {
        req.manifest.target_game.game_id.clone()
    } else {
        req.manifest.target_game.game_name.clone()
    };
    let flavor_tag = match target_kind {
        StandaloneTargetKind::UnityMono => "MONO".to_owned(),
        StandaloneTargetKind::UnityIl2cpp => "IL2CPP".to_owned(),
        StandaloneTargetKind::UnrealUe4ss => unreachable!(),
    };
    let plan = StandaloneModPlan {
        schema_version: "1.0.0".to_owned(),
        mod_id: req.manifest.id.clone(),
        mod_name: req.manifest.name.clone(),
        mod_version: mod_version.clone(),
        game_name,
        flavor_tag,
        default_menu_key: "Insert".to_owned(),
        features: plan_features,
    };
    let plan_json = serde_json::to_vec_pretty(&plan).map_err(|e| {
        RuntimeError::InvalidPayload(format!("failed serializing standalone mod plan: {e}"))
    })?;

    let suffix = match target_kind {
        StandaloneTargetKind::UnityMono => "Mono",
        StandaloneTargetKind::UnityIl2cpp => "IL2CPP",
        StandaloneTargetKind::UnrealUe4ss => unreachable!(),
    };
    let base_ident = sanitize_assembly_name(&req.manifest.id);
    let assembly_name = format!("Nekod.{base_ident}.{suffix}");
    let unique_namespace = format!(
        "NekodStandalone_{}",
        sanitize_csharp_ident(&req.manifest.id, "Mod")
    );
    let go_name = format!(
        "NekodStandaloneHost_{}",
        sanitize_csharp_ident(&req.manifest.id, "Mod")
    );

    let bridge_server_cs = UNITY_BRIDGE_SERVER_CS.replace(
        "namespace Nekod.UnityBridge",
        &format!("namespace {unique_namespace}"),
    );
    let mini_json_cs = UNITY_MINI_JSON_CS.replace(
        "namespace Nekod.UnityBridge",
        &format!("namespace {unique_namespace}"),
    );
    let host_cs = UNITY_STANDALONE_HOST_CS
        .replace("__NEKOD_NAMESPACE__", &unique_namespace)
        .replace(
            "__NEKOD_PLUGIN_GUID__",
            &escape_csharp_string(&req.manifest.id),
        )
        .replace(
            "__NEKOD_PLUGIN_NAME__",
            &escape_csharp_string(&req.manifest.name),
        )
        .replace(
            "__NEKOD_PLUGIN_VERSION__",
            &escape_csharp_string(&mod_version),
        )
        .replace("__NEKOD_GAMEOBJECT_NAME__", &escape_csharp_string(&go_name));

    let readiness = inspect_unity_standalone_readiness(
        target_kind,
        req.game_install_dir.as_deref(),
        req.fallback_bepinex_core_dir.as_deref(),
    );

    let mut embedded_xml = String::from(
        "    <EmbeddedResource Include=\"nekod_standalone_plan.json\">\n      <LogicalName>nekod_standalone_plan.json</LogicalName>\n    </EmbeddedResource>\n",
    );
    for norm_path in embedded_assets.keys() {
        let win_rel = norm_path.replace('/', "\\");
        embedded_xml.push_str(&format!(
            "    <EmbeddedResource Include=\"{}\">\n      <LogicalName>nekod_assets/{}</LogicalName>\n    </EmbeddedResource>\n",
            escape_xml(&win_rel),
            escape_xml(norm_path)
        ));
    }

    let default_cfg = match target_kind {
        StandaloneTargetKind::UnityIl2cpp => "Release_IL2CPP",
        StandaloneTargetKind::UnityMono => "Release_Mono",
        StandaloneTargetKind::UnrealUe4ss => unreachable!(),
    };
    let csproj = format!(
        r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <Configurations>Release_IL2CPP;Release_Mono</Configurations>
    <Configuration Condition="'$(Configuration)'==''">{default_cfg}</Configuration>
    <OutputType>Library</OutputType>
    <LangVersion>latest</LangVersion>
    <Optimize>true</Optimize>
    <DebugSymbols>false</DebugSymbols>
    <AppendTargetFrameworkToOutputPath>false</AppendTargetFrameworkToOutputPath>
    <GenerateAssemblyInfo>false</GenerateAssemblyInfo>
    <CopyLocalLockFileAssemblies>false</CopyLocalLockFileAssemblies>
    <RootNamespace>{unique_namespace}</RootNamespace>
    <AssemblyName>{assembly_name}</AssemblyName>
    <HasUnityImgui Condition="'$(HasUnityImgui)'==''">true</HasUnityImgui>
    <NoWarn>$(NoWarn);CS8632</NoWarn>
  </PropertyGroup>

  <PropertyGroup Condition="'$(Configuration)'=='Release_IL2CPP'">
    <TargetFramework>net6.0</TargetFramework>
    <DefineConstants Condition="'$(HasUnityImgui)'=='true'">IL2CPP;BIE6;HAS_IMGUI</DefineConstants>
    <DefineConstants Condition="'$(HasUnityImgui)'!='true'">IL2CPP;BIE6</DefineConstants>
    <OutputPath>dist\il2cpp\</OutputPath>
    <BepInExCoreDir Condition="'$(BepInExCoreDir)'==''">$(UnityGameDir)\BepInEx\core</BepInExCoreDir>
    <UnityInteropDir Condition="'$(UnityInteropDir)'==''">$(UnityGameDir)\BepInEx\interop</UnityInteropDir>
  </PropertyGroup>

  <PropertyGroup Condition="'$(Configuration)'=='Release_Mono'">
    <TargetFramework Condition="'$(MonoTargetFramework)'==''">netstandard2.1</TargetFramework>
    <TargetFramework Condition="'$(MonoTargetFramework)'!=''">$(MonoTargetFramework)</TargetFramework>
    <DefineConstants Condition="'$(HasUnityImgui)'=='true'">MONO;BIE5;HAS_IMGUI</DefineConstants>
    <DefineConstants Condition="'$(HasUnityImgui)'!='true'">MONO;BIE5</DefineConstants>
    <OutputPath>dist\mono\</OutputPath>
    <BepInExCoreDir Condition="'$(BepInExCoreDir)'==''">$(UnityGameDir)\BepInEx\core</BepInExCoreDir>
  </PropertyGroup>

  <ItemGroup>
{embedded_xml}  </ItemGroup>

  <ItemGroup Condition="'$(Configuration)'=='Release_IL2CPP'">
    <Reference Include="0Harmony">
      <HintPath>$(BepInExCoreDir)\0Harmony.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="BepInEx.Core">
      <HintPath>$(BepInExCoreDir)\BepInEx.Core.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="BepInEx.Unity.IL2CPP">
      <HintPath>$(BepInExCoreDir)\BepInEx.Unity.IL2CPP.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="Il2CppInterop.Runtime">
      <HintPath>$(BepInExCoreDir)\Il2CppInterop.Runtime.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="Il2Cppmscorlib">
      <HintPath>$(UnityInteropDir)\Il2Cppmscorlib.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="UnityEngine" Condition="Exists('$(UnityInteropDir)\UnityEngine.dll')">
      <HintPath>$(UnityInteropDir)\UnityEngine.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="UnityEngine.CoreModule" Condition="Exists('$(UnityInteropDir)\UnityEngine.CoreModule.dll')">
      <HintPath>$(UnityInteropDir)\UnityEngine.CoreModule.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="UnityEngine.IMGUIModule" Condition="'$(HasUnityImgui)'=='true' and Exists('$(UnityInteropDir)\UnityEngine.IMGUIModule.dll')">
      <HintPath>$(UnityInteropDir)\UnityEngine.IMGUIModule.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="UnityEngine.TextRenderingModule" Condition="'$(HasUnityImgui)'=='true' and Exists('$(UnityInteropDir)\UnityEngine.TextRenderingModule.dll')">
      <HintPath>$(UnityInteropDir)\UnityEngine.TextRenderingModule.dll</HintPath>
      <Private>false</Private>
    </Reference>
  </ItemGroup>

  <ItemGroup Condition="'$(Configuration)'=='Release_Mono'">
    <Reference Include="0Harmony">
      <HintPath>$(BepInExCoreDir)\0Harmony.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="BepInEx">
      <HintPath>$(BepInExCoreDir)\BepInEx.dll</HintPath>
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityManagedDir)\UnityEngine.dll" Condition="'$(UnityManagedDir)'!='' and Exists('$(UnityManagedDir)\UnityEngine.dll')">
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityManagedDir)\UnityEngine.CoreModule.dll" Condition="'$(UnityManagedDir)'!='' and Exists('$(UnityManagedDir)\UnityEngine.CoreModule.dll')">
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityManagedDir)\UnityEngine.IMGUIModule.dll" Condition="'$(HasUnityImgui)'=='true' and '$(UnityManagedDir)'!='' and Exists('$(UnityManagedDir)\UnityEngine.IMGUIModule.dll')">
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityManagedDir)\UnityEngine.TextRenderingModule.dll" Condition="'$(HasUnityImgui)'=='true' and '$(UnityManagedDir)'!='' and Exists('$(UnityManagedDir)\UnityEngine.TextRenderingModule.dll')">
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityGameDir)\*_Data\Managed\UnityEngine.dll" Condition="'$(UnityManagedDir)'==''">
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityGameDir)\*_Data\Managed\UnityEngine.CoreModule.dll" Condition="'$(UnityManagedDir)'==''">
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityGameDir)\*_Data\Managed\UnityEngine.IMGUIModule.dll" Condition="'$(HasUnityImgui)'=='true' and '$(UnityManagedDir)'==''">
      <Private>false</Private>
    </Reference>
    <Reference Include="$(UnityGameDir)\*_Data\Managed\UnityEngine.TextRenderingModule.dll" Condition="'$(HasUnityImgui)'=='true' and '$(UnityManagedDir)'==''">
      <Private>false</Private>
    </Reference>
  </ItemGroup>
</Project>
"#
    );

    let build_ps1 = format!(
        r#"param(
    [Parameter(Mandatory = $true)]
    [string]$UnityGameDir
)
$ErrorActionPreference = "Stop"
dotnet build "$PSScriptRoot\{assembly_name}.csproj" -c {default_cfg} "-p:UnityGameDir=$UnityGameDir"
if ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }}
Write-Host "Build succeeded. Copy the compiled .dll from dist\ into <Game>\BepInEx\plugins\."
"#
    );

    let readme_md = format!(
        "# {name} (Standalone BepInEx Plugin)\n\n\
         - **Plugin GUID:** `{guid}`\n\
         - **Version:** `{ver}`\n\
         - **Target:** `{default_cfg}`\n\
         - **In-Game Menu:** Press `Insert` (configurable in `BepInEx/config/{guid}.cfg`)\n\n\
         ## Install Compiled `.dll`\n\n\
         Copy `{assembly_name}.dll` into `<GameDir>/BepInEx/plugins/` and launch the game.\n\n\
         ## Build from Source (if exporting source package)\n\n\
         ```powershell\n\
         .\\build.ps1 -UnityGameDir \"C:\\Path\\To\\Game\"\n\
         ```\n\n\
         Built with Nekod ({repo}).\n",
        name = req.manifest.name,
        guid = req.manifest.id,
        ver = mod_version,
        repo = req.manifest.source_repository,
    );

    let mut files = vec![
        (format!("{assembly_name}.csproj"), csproj.into_bytes()),
        ("BridgeServer.cs".to_owned(), bridge_server_cs.into_bytes()),
        ("MiniJson.cs".to_owned(), mini_json_cs.into_bytes()),
        ("StandaloneModHost.cs".to_owned(), host_cs.into_bytes()),
        ("nekod_standalone_plan.json".to_owned(), plan_json),
        ("build.ps1".to_owned(), build_ps1.into_bytes()),
        ("README.md".to_owned(), readme_md.into_bytes()),
    ];
    for (norm_path, bytes) in embedded_assets {
        files.push((norm_path, bytes));
    }

    Ok(GeneratedStandaloneProject {
        target_kind,
        plugin_guid: req.manifest.id.clone(),
        plugin_name: req.manifest.name.clone(),
        plugin_version: mod_version,
        assembly_name,
        unique_namespace,
        ue4ss_mod_folder: String::new(),
        feature_count: plan.features.len(),
        embedded_asset_count: files.len().saturating_sub(7),
        has_imgui_reference: readiness.has_imgui,
        files,
    })
}

fn unity_binding_id(b: &UnityFeatureBinding) -> &str {
    match b {
        UnityFeatureBinding::ToggleField { feature_id, .. }
        | UnityFeatureBinding::SetField { feature_id, .. }
        | UnityFeatureBinding::InvokeMethod { feature_id, .. }
        | UnityFeatureBinding::TargetLock { feature_id, .. }
        | UnityFeatureBinding::DamageAura { feature_id, .. }
        | UnityFeatureBinding::SpinBot { feature_id, .. }
        | UnityFeatureBinding::SetGameObjectActive { feature_id, .. }
        | UnityFeatureBinding::CopyField { feature_id, .. }
        | UnityFeatureBinding::ReplaceTextureMaterial { feature_id, .. }
        | UnityFeatureBinding::HookSetField { feature_id, .. }
        | UnityFeatureBinding::SilentAim { feature_id, .. } => feature_id,
    }
}

fn ue4ss_binding_id(b: &Ue4ssFeatureBinding) -> &str {
    match b {
        Ue4ssFeatureBinding::CheatManagerCommand { feature_id, .. }
        | Ue4ssFeatureBinding::CheatManagerFloat { feature_id, .. }
        | Ue4ssFeatureBinding::ToggleUProperty { feature_id, .. }
        | Ue4ssFeatureBinding::SetUPropertyScalar { feature_id, .. }
        | Ue4ssFeatureBinding::AddUProperty { feature_id, .. }
        | Ue4ssFeatureBinding::TargetLock { feature_id, .. }
        | Ue4ssFeatureBinding::AutoFire { feature_id, .. }
        | Ue4ssFeatureBinding::SpinBot { feature_id, .. }
        | Ue4ssFeatureBinding::DamageAura { feature_id, .. }
        | Ue4ssFeatureBinding::CallUFunction { feature_id, .. }
        | Ue4ssFeatureBinding::UiTextLocalization { feature_id, .. }
        | Ue4ssFeatureBinding::FillItems { feature_id, .. }
        | Ue4ssFeatureBinding::TriggerGoal { feature_id, .. } => feature_id,
    }
}

fn lua_quote(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_to_lua_expr(v: &Value) -> String {
    match v {
        Value::Null => "nil".to_owned(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_owned(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => lua_quote(s),
        Value::Array(arr) => {
            let items: Vec<String> = arr.iter().map(json_to_lua_expr).collect();
            format!("{{ {} }}", items.join(", "))
        }
        Value::Object(map) => {
            let mut entries = Vec::with_capacity(map.len());
            for (k, val) in map {
                if matches!(val, Value::Null) {
                    continue;
                }
                entries.push(format!("[{}] = {}", lua_quote(k), json_to_lua_expr(val)));
            }
            format!("{{ {} }}", entries.join(", "))
        }
    }
}

fn parse_ue4ss_hotkey_lua(raw: &str) -> Option<(String, Vec<&'static str>)> {
    let parts: Vec<&str> = raw
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut mods = Vec::new();
    let mut key_token = None;
    for part in parts {
        let up = part.to_ascii_uppercase();
        match up.as_str() {
            "CTRL" | "CONTROL" => mods.push("ModifierKey.CONTROL"),
            "ALT" | "MENU" => mods.push("ModifierKey.ALT"),
            "SHIFT" => mods.push("ModifierKey.SHIFT"),
            _ => key_token = Some(up),
        }
    }
    let tok = key_token?;
    let ue_key = match tok.as_str() {
        "INS" | "INSERT" => "Key.INS".to_owned(),
        "DEL" | "DELETE" => "Key.DEL".to_owned(),
        "HOME" => "Key.HOME".to_owned(),
        "END" => "Key.END".to_owned(),
        "PGUP" | "PAGEUP" => "Key.PAGE_UP".to_owned(),
        "PGDN" | "PAGEDOWN" => "Key.PAGE_DOWN".to_owned(),
        "0" => "Key.ZERO".to_owned(),
        "1" => "Key.ONE".to_owned(),
        "2" => "Key.TWO".to_owned(),
        "3" => "Key.THREE".to_owned(),
        "4" => "Key.FOUR".to_owned(),
        "5" => "Key.FIVE".to_owned(),
        "6" => "Key.SIX".to_owned(),
        "7" => "Key.SEVEN".to_owned(),
        "8" => "Key.EIGHT".to_owned(),
        "9" => "Key.NINE".to_owned(),
        "NUMPAD0" | "NUM0" => "Key.NUM_ZERO".to_owned(),
        "NUMPAD1" | "NUM1" => "Key.NUM_ONE".to_owned(),
        "NUMPAD2" | "NUM2" => "Key.NUM_TWO".to_owned(),
        "NUMPAD3" | "NUM3" => "Key.NUM_THREE".to_owned(),
        "NUMPAD4" | "NUM4" => "Key.NUM_FOUR".to_owned(),
        "NUMPAD5" | "NUM5" => "Key.NUM_FIVE".to_owned(),
        "NUMPAD6" | "NUM6" => "Key.NUM_SIX".to_owned(),
        "NUMPAD7" | "NUM7" => "Key.NUM_SEVEN".to_owned(),
        "NUMPAD8" | "NUM8" => "Key.NUM_EIGHT".to_owned(),
        "NUMPAD9" | "NUM9" => "Key.NUM_NINE".to_owned(),
        other
            if other.starts_with('F')
                && other[1..]
                    .parse::<u8>()
                    .is_ok_and(|n| (1..=24).contains(&n)) =>
        {
            format!("Key.{other}")
        }
        other if other.len() == 1 && other.chars().all(|c| c.is_ascii_alphabetic()) => {
            format!("Key.{other}")
        }
        _ => return None,
    };
    Some((ue_key, mods))
}

type Ue4ssBridgeCallList = Vec<(&'static str, Value)>;

fn translate_ue4ss_feature_calls(
    binding: &Ue4ssFeatureBinding,
    feat_meta: &nekod_manifest::TrainerFeature,
) -> (Ue4ssBridgeCallList, Ue4ssBridgeCallList, bool) {
    let default_val = feat_meta
        .value_range
        .as_ref()
        .map(|vr| vr.default)
        .unwrap_or(1.0);

    match binding {
        Ue4ssFeatureBinding::CheatManagerCommand {
            enable_command,
            disable_command,
            ..
        } => {
            let en = vec![("cheat_manager_exec", json!({ "command": enable_command }))];
            let dis = disable_command
                .as_ref()
                .map(|c| vec![("cheat_manager_exec", json!({ "command": c }))])
                .unwrap_or_default();
            (en, dis, false)
        }
        Ue4ssFeatureBinding::CheatManagerFloat {
            command_prefix,
            reset_command,
            ..
        } => {
            let cmd = format!("{} {default_val}", command_prefix.trim());
            let en = vec![("cheat_manager_exec", json!({ "command": cmd }))];
            let dis = reset_command
                .as_ref()
                .map(|c| vec![("cheat_manager_exec", json!({ "command": c }))])
                .unwrap_or_default();
            (en, dis, false)
        }
        Ue4ssFeatureBinding::ToggleUProperty {
            feature_id,
            object_class,
            property_name,
            enabled_value,
            disabled_value,
            copy_from_property,
            array_struct_fields,
            persist,
            apply_all,
            filter_property,
            post_call_function,
            extra_targets,
        } => {
            let use_sticky = *persist
                || !extra_targets.is_empty()
                || copy_from_property.is_some()
                || !array_struct_fields.is_empty()
                || filter_property.is_some()
                || post_call_function.is_some();
            if use_sticky {
                let mut targets = vec![build_toggle_persist_target(
                    object_class,
                    property_name,
                    enabled_value,
                    disabled_value,
                    copy_from_property,
                    array_struct_fields,
                    *apply_all,
                    filter_property,
                    post_call_function,
                )];
                for extra in extra_targets {
                    targets.push(build_toggle_persist_target(
                        &extra.object_class,
                        &extra.property_name,
                        &extra.enabled_value,
                        &extra.disabled_value,
                        &extra.copy_from_property,
                        &extra.array_struct_fields,
                        extra.apply_all,
                        &extra.filter_property,
                        &extra.post_call_function,
                    ));
                }
                (
                    vec![(
                        "persist_uproperty",
                        json!({ "feature_id": feature_id, "targets": targets }),
                    )],
                    vec![(
                        "clear_persist_uproperty",
                        json!({ "feature_id": feature_id }),
                    )],
                    false,
                )
            } else {
                let en = vec![(
                    "set_uproperty",
                    json!({
                        "object_class": object_class,
                        "property_name": property_name,
                        "value": enabled_value.clone().unwrap_or(json!(true)),
                        "apply_all": apply_all
                    }),
                )];
                let dis = vec![(
                    "set_uproperty",
                    json!({
                        "object_class": object_class,
                        "property_name": property_name,
                        "value": disabled_value.clone().unwrap_or(json!(false)),
                        "apply_all": apply_all
                    }),
                )];
                (en, dis, false)
            }
        }
        Ue4ssFeatureBinding::SetUPropertyScalar {
            feature_id,
            object_class,
            property_name,
            multiply_original,
            scale,
            reciprocal,
            as_int,
            fallback_base,
            persist,
            reset_value,
            apply_all,
            filter_property,
            post_call_function,
            extra_targets,
        } => {
            let mut targets = vec![build_scalar_persist_target(
                object_class,
                property_name,
                default_val,
                *multiply_original,
                *scale,
                *reciprocal,
                *as_int,
                *fallback_base,
                reset_value,
                *apply_all,
                filter_property,
                post_call_function,
                &None,
            )];
            for extra in extra_targets {
                targets.push(build_scalar_persist_target(
                    &extra.object_class,
                    &extra.property_name,
                    default_val,
                    *multiply_original,
                    extra.scale,
                    extra.reciprocal,
                    extra.as_int,
                    extra.fallback_base,
                    &extra.reset_value,
                    extra.apply_all,
                    &extra.filter_property,
                    &extra.post_call_function,
                    &extra.copy_from_property,
                ));
            }
            let use_persist = *persist || *multiply_original || !extra_targets.is_empty();
            if use_persist {
                (
                    vec![(
                        "persist_uproperty",
                        json!({ "feature_id": feature_id, "targets": targets }),
                    )],
                    vec![(
                        "clear_persist_uproperty",
                        json!({ "feature_id": feature_id }),
                    )],
                    false,
                )
            } else {
                let computed = if *reciprocal {
                    1.0 / (default_val * scale)
                } else {
                    default_val * scale
                };
                let jval = if *as_int {
                    json!(computed.round() as i64)
                } else {
                    json!(computed)
                };
                let dis = reset_value
                    .as_ref()
                    .map(|rb| {
                        vec![(
                            "set_uproperty",
                            json!({
                                "object_class": object_class,
                                "property_name": property_name,
                                "value": rb,
                                "apply_all": apply_all
                            }),
                        )]
                    })
                    .unwrap_or_default();
                (
                    vec![(
                        "set_uproperty",
                        json!({
                            "object_class": object_class,
                            "property_name": property_name,
                            "value": jval,
                            "apply_all": apply_all
                        }),
                    )],
                    dis,
                    false,
                )
            }
        }
        Ue4ssFeatureBinding::AddUProperty {
            object_class,
            property_name,
            delta,
            as_int,
            min_value,
            max_value,
            apply_all,
            filter_property,
            post_call_function,
            ..
        } => (
            vec![(
                "add_uproperty",
                json!({
                    "object_class": object_class,
                    "property_name": property_name,
                    "delta": delta,
                    "as_int": as_int,
                    "min_value": min_value,
                    "max_value": max_value,
                    "apply_all": apply_all,
                    "filter_property": filter_property,
                    "post_call_function": post_call_function,
                }),
            )],
            Vec::new(),
            false,
        ),
        Ue4ssFeatureBinding::TargetLock {
            feature_id,
            enemy_class,
            player_class,
            dead_bool_property,
            health_property,
            require_aim_bool,
            aim_bone_names,
            max_distance,
            max_fov_deg,
            smooth,
            aim_height_offset,
            aim_z_offset,
            target_priority,
            require_line_of_sight,
        } => (
            vec![(
                "set_target_lock",
                json!({
                    "feature_id": feature_id,
                    "enemy_class": enemy_class,
                    "player_class": player_class,
                    "dead_bool_property": dead_bool_property,
                    "health_property": health_property,
                    "require_aim_bool": require_aim_bool,
                    "aim_bone_names": aim_bone_names,
                    "max_distance": max_distance,
                    "max_fov_deg": max_fov_deg,
                    "smooth": smooth,
                    "aim_height_offset": aim_height_offset,
                    "aim_z_offset": aim_z_offset,
                    "target_priority": target_priority,
                    "require_line_of_sight": require_line_of_sight,
                }),
            )],
            vec![("clear_target_lock", json!({ "feature_id": feature_id }))],
            false,
        ),
        Ue4ssFeatureBinding::AutoFire {
            feature_id,
            enemy_class,
            player_class,
            fire_function,
            direct_fire_function,
            cancel_function,
            end_fire_function,
            dead_bool_property,
            health_property,
            require_aim_bool,
            aim_bone_names,
            max_distance,
            max_fov_deg,
            interval_ms,
            aim_height_offset,
            aim_z_offset,
            target_priority,
            require_line_of_sight,
        } => (
            vec![(
                "set_auto_fire",
                json!({
                    "feature_id": feature_id,
                    "enemy_class": enemy_class,
                    "player_class": player_class,
                    "fire_function": fire_function,
                    "direct_fire_function": direct_fire_function,
                    "cancel_function": cancel_function,
                    "end_fire_function": end_fire_function,
                    "dead_bool_property": dead_bool_property,
                    "health_property": health_property,
                    "require_aim_bool": require_aim_bool,
                    "aim_bone_names": aim_bone_names,
                    "max_distance": max_distance,
                    "max_fov_deg": max_fov_deg,
                    "interval_ms": interval_ms,
                    "aim_height_offset": aim_height_offset,
                    "aim_z_offset": aim_z_offset,
                    "target_priority": target_priority,
                    "require_line_of_sight": require_line_of_sight,
                }),
            )],
            vec![("clear_auto_fire", json!({ "feature_id": feature_id }))],
            false,
        ),
        Ue4ssFeatureBinding::SpinBot {
            feature_id,
            player_class,
            mesh_component,
            fps_camera_component,
            tps_camera_component,
            spring_arm_component,
            tps_base_component,
            switch_mesh_function,
            tps_mesh_index,
            fps_mesh_index,
            spin_speed_deg_per_sec,
            spin_pitch_deg,
            arm_length,
            tps_fov,
        } => (
            vec![(
                "set_spinbot",
                json!({
                    "feature_id": feature_id,
                    "player_class": player_class,
                    "mesh_component": mesh_component,
                    "fps_camera_component": fps_camera_component,
                    "tps_camera_component": tps_camera_component,
                    "spring_arm_component": spring_arm_component,
                    "tps_base_component": tps_base_component,
                    "switch_mesh_function": switch_mesh_function,
                    "tps_mesh_index": tps_mesh_index,
                    "fps_mesh_index": fps_mesh_index,
                    "spin_speed_deg_per_sec": spin_speed_deg_per_sec,
                    "spin_pitch_deg": spin_pitch_deg,
                    "arm_length": arm_length,
                    "tps_fov": tps_fov,
                }),
            )],
            vec![("clear_spinbot", json!({ "feature_id": feature_id }))],
            false,
        ),
        Ue4ssFeatureBinding::DamageAura {
            feature_id,
            enemy_class,
            player_class,
            dead_bool_property,
            health_property,
            radius,
            damage,
            interval_ms,
            max_targets_per_tick,
            fallback_set_health_function,
            fallback_death_function,
        } => (
            vec![(
                "set_damage_aura",
                json!({
                    "feature_id": feature_id,
                    "enemy_class": enemy_class,
                    "player_class": player_class,
                    "dead_bool_property": dead_bool_property,
                    "health_property": health_property,
                    "radius": radius,
                    "damage": damage,
                    "interval_ms": interval_ms,
                    "max_targets_per_tick": max_targets_per_tick,
                    "fallback_set_health_function": fallback_set_health_function,
                    "fallback_death_function": fallback_death_function,
                }),
            )],
            vec![("clear_damage_aura", json!({ "feature_id": feature_id }))],
            false,
        ),
        Ue4ssFeatureBinding::CallUFunction {
            object_class,
            function_name,
            ..
        } => (
            vec![(
                "call_ufunction",
                json!({ "object_class": object_class, "function_name": function_name }),
            )],
            Vec::new(),
            false,
        ),
        Ue4ssFeatureBinding::UiTextLocalization {
            feature_id,
            entries,
            prefix_rules,
            font_fallback,
            scan_interval_ms,
            case_insensitive,
        } => (
            vec![(
                "apply_localization",
                json!({
                    "feature_id": feature_id,
                    "entries": entries,
                    "prefix_rules": prefix_rules,
                    "font_fallback": font_fallback,
                    "scan_interval_ms": scan_interval_ms,
                    "case_insensitive": case_insensitive,
                }),
            )],
            vec![("clear_localization", json!({ "feature_id": feature_id }))],
            true,
        ),
        Ue4ssFeatureBinding::FillItems {
            feature_id,
            helper_class,
            helper_object_path,
            add_function,
            table_function,
            max_field,
            save_class,
            inventory_map_property,
            default_amount,
            fallback_items,
        } => (
            vec![(
                "fill_items",
                json!({
                    "feature_id": feature_id,
                    "helper_class": helper_class,
                    "helper_object_path": helper_object_path,
                    "add_function": add_function,
                    "table_function": table_function,
                    "max_field": max_field,
                    "save_class": save_class,
                    "inventory_map_property": inventory_map_property,
                    "default_amount": default_amount,
                    "fallback_items": fallback_items,
                }),
            )],
            Vec::new(),
            false,
        ),
        Ue4ssFeatureBinding::TriggerGoal {
            feature_id,
            goal_class,
            goal_class_path,
            goal_function,
            require_live_class,
            wave_manager_class,
            manager_class,
            pre_clear_functions,
            result_helper_class,
            result_helper_path,
            result_function,
            spawn_if_missing,
        } => (
            vec![(
                "trigger_goal",
                json!({
                    "feature_id": feature_id,
                    "goal_class": goal_class,
                    "goal_class_path": goal_class_path,
                    "goal_function": goal_function,
                    "require_live_class": require_live_class,
                    "wave_manager_class": wave_manager_class,
                    "manager_class": manager_class,
                    "pre_clear_functions": pre_clear_functions,
                    "result_helper_class": result_helper_class,
                    "result_helper_path": result_helper_path,
                    "result_function": result_function,
                    "spawn_if_missing": spawn_if_missing,
                }),
            )],
            Vec::new(),
            false,
        ),
    }
}

fn generate_ue4ss_standalone_project(
    req: &StandaloneExportRequest,
    payload: &Ue4ssBridgePayload,
) -> Result<GeneratedStandaloneProject, RuntimeError> {
    let mod_folder = sanitize_folder_name(&req.manifest.id);
    let binding_by_id: BTreeMap<String, &Ue4ssFeatureBinding> = payload
        .features
        .iter()
        .map(|b| (ue4ss_binding_id(b).to_owned(), b))
        .collect();

    let mut lua_body = String::from(
        "-- Auto-generated by Nekod Standalone Exporter (RE-UE4SS Lua 5.4, UTF-8 without BOM)\n\
         local M = {}\n\
         local STATES = {}\n\n\
         local function run_calls(dispatch, calls)\n\
             for _, c in ipairs(calls) do\n\
                 local ok, res = pcall(dispatch, { op = c.op, params = c.params }, \"standalone\")\n\
                 if not ok then\n\
                     print(\"[NekodStandalone] Dispatch failed: \" .. tostring(res))\n\
                 elseif type(res) == \"table\" and res.ok == false then\n\
                     print(\"[NekodStandalone] Op '\" .. tostring(c.op) .. \"' error: \" .. tostring(res.error))\n\
                 end\n\
             end\n\
         end\n\n\
         local function bind_key(key_obj, mods, fn)\n\
             if RegisterKeyBind ~= nil and key_obj ~= nil then\n\
                 pcall(RegisterKeyBind, key_obj, mods or {}, fn)\n\
             end\n\
         end\n\n\
         function M.init(dispatch)\n",
    );

    let mut keybind_notes = Vec::new();
    for feat in &req.manifest.features {
        let binding = binding_by_id.get(&feat.id).ok_or_else(|| {
            RuntimeError::InvalidPayload(format!(
                "manifest feature '{}' has no matching binding in ue4ss_bridge_v1 payload",
                feat.id
            ))
        })?;
        let (enable_calls, disable_calls, auto_enable) =
            translate_ue4ss_feature_calls(binding, feat);

        let en_lua = format!(
            "{{ {} }}",
            enable_calls
                .iter()
                .map(|(op, p)| format!(
                    "{{ op = {}, params = {} }}",
                    lua_quote(op),
                    json_to_lua_expr(p)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let dis_lua = format!(
            "{{ {} }}",
            disable_calls
                .iter()
                .map(|(op, p)| format!(
                    "{{ op = {}, params = {} }}",
                    lua_quote(op),
                    json_to_lua_expr(p)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        );

        let hotkey = req
            .profile_hotkeys
            .get(&feat.id)
            .cloned()
            .or_else(|| feat.default_hotkey.clone());

        if auto_enable {
            lua_body.push_str(&format!(
                "    -- Auto-enable {}\n    run_calls(dispatch, {en_lua})\n    STATES[{}] = true\n",
                feat.id,
                lua_quote(&feat.id)
            ));
        }

        if let Some(hk_raw) = hotkey
            && let Some((ue_key, mods)) = parse_ue4ss_hotkey_lua(&hk_raw)
        {
            let mods_lua = format!("{{ {} }}", mods.join(", "));
            if feat.control_type == FeatureControlType::Action {
                lua_body.push_str(&format!(
                    "    bind_key({ue_key}, {mods_lua}, function()\n        print(\"[NekodStandalone] Trigger: \" .. {})\n        run_calls(dispatch, {en_lua})\n    end)\n",
                    lua_quote(&feat.name)
                ));
            } else {
                let fid_q = lua_quote(&feat.id);
                let name_q = lua_quote(&feat.name);
                lua_body.push_str(&format!(
                    "    bind_key({ue_key}, {mods_lua}, function()\n        local next_on = not (STATES[{fid_q}] == true)\n        STATES[{fid_q}] = next_on\n        print(\"[NekodStandalone] \" .. {name_q} .. \": \" .. (next_on and \"ON\" or \"OFF\"))\n        run_calls(dispatch, next_on and {en_lua} or {dis_lua})\n    end)\n"
                ));
            }
            keybind_notes.push(format!("- `{}` ({}) -> `{hk_raw}`", feat.name, feat.id));
        } else {
            keybind_notes.push(format!(
                "- `{}` ({}) -> {}",
                feat.name,
                feat.id,
                if auto_enable {
                    "Auto-enabled on startup"
                } else {
                    "Unbound (configure a hotkey in Nekod before export to bind automatically)"
                }
            ));
        }
    }

    lua_body.push_str(&format!(
        "    print(\"[NekodStandalone] Loaded {} ({} features)\")\nend\n\nreturn M\n",
        req.manifest.name.replace('"', "'"),
        req.manifest.features.len()
    ));

    let standalone_main_lua = format!(
        "_G.NEKOD_STANDALONE_MODE = true\n{}",
        UE4SS_MAIN_LUA.trim_start_matches('\u{feff}')
    );
    let mod_version = format_three_part_version(&req.manifest.version);
    let readme = format!(
        "{name} v{ver} (Standalone RE-UE4SS Mod)\n\
         ========================================\n\n\
         Extract `{mod_folder}/` into `<Game>/<Project>/Binaries/Win64/ue4ss/Mods/`\n\
         (with RE-UE4SS installed) and launch the game.\n\n\
         Hotkeys & Features:\n{notes}\n\n\
         Built with Nekod ({repo}).\n",
        name = req.manifest.name,
        ver = mod_version,
        notes = keybind_notes.join("\n"),
        repo = req.manifest.source_repository,
    );

    let files = vec![
        (format!("{mod_folder}/enabled.txt"), Vec::new()),
        (
            format!("{mod_folder}/Scripts/main.lua"),
            standalone_main_lua.into_bytes(),
        ),
        (
            format!("{mod_folder}/Scripts/nekod_standalone_mod.lua"),
            lua_body.into_bytes(),
        ),
        (format!("{mod_folder}/README.txt"), readme.into_bytes()),
    ];

    Ok(GeneratedStandaloneProject {
        target_kind: StandaloneTargetKind::UnrealUe4ss,
        plugin_guid: req.manifest.id.clone(),
        plugin_name: req.manifest.name.clone(),
        plugin_version: mod_version,
        assembly_name: mod_folder.clone(),
        unique_namespace: String::new(),
        ue4ss_mod_folder: mod_folder,
        feature_count: req.manifest.features.len(),
        embedded_asset_count: 0,
        has_imgui_reference: false,
        files,
    })
}

/// Compiles a generated Unity standalone project into a self-contained single-file `.dll`
/// using `dotnet build` and read-only game/BepInEx references.
pub fn compile_unity_standalone_dll(
    project: &GeneratedStandaloneProject,
    game_install_dir: &Path,
    fallback_bepinex_core_dir: Option<&Path>,
) -> Result<CompiledUnityDll, RuntimeError> {
    if project.target_kind == StandaloneTargetKind::UnrealUe4ss {
        return Err(RuntimeError::InvalidPayload(
            "cannot compile an Unreal UE4SS Lua project into a .NET DLL".to_owned(),
        ));
    }

    let readiness = inspect_unity_standalone_readiness(
        project.target_kind,
        Some(game_install_dir),
        fallback_bepinex_core_dir,
    );
    if !readiness.can_compile {
        return Err(RuntimeError::ExecutionFailed(format!(
            "cannot compile standalone Unity DLL: {}",
            readiness.missing_reasons.join("; ")
        )));
    }

    let dotnet = readiness.dotnet_bin.ok_or_else(|| {
        RuntimeError::ExecutionFailed(
            "dotnet CLI unavailable for standalone DLL compile".to_owned(),
        )
    })?;
    let dotnet_version = readiness
        .dotnet_version
        .unwrap_or_else(|| "unknown".to_owned());
    let bep_core = readiness.bepinex_core_dir.ok_or_else(|| {
        RuntimeError::ExecutionFailed("BepInEx core directory missing".to_owned())
    })?;
    let unity_refs = readiness.unity_refs_dir.ok_or_else(|| {
        RuntimeError::ExecutionFailed("Unity reference assemblies missing".to_owned())
    })?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let work_dir = std::env::temp_dir().join(format!(
        "nekod_standalone_build_{}_{}",
        std::process::id(),
        nanos
    ));
    fs::create_dir_all(&work_dir).map_err(|e| {
        RuntimeError::ExecutionFailed(format!(
            "failed creating temp build directory '{}': {e}",
            work_dir.display()
        ))
    })?;

    let compile_res = (|| -> Result<CompiledUnityDll, RuntimeError> {
        for (rel, bytes) in &project.files {
            validate_relative_path(rel).map_err(|e| {
                RuntimeError::InvalidPayload(format!("unsafe generated file '{rel}': {e}"))
            })?;
            let dest = work_dir.join(rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    RuntimeError::ExecutionFailed(format!(
                        "failed creating parent directory '{}': {e}",
                        parent.display()
                    ))
                })?;
            }
            fs::write(&dest, bytes).map_err(|e| {
                RuntimeError::ExecutionFailed(format!(
                    "failed writing generated file '{}': {e}",
                    dest.display()
                ))
            })?;
        }

        let csproj_path = work_dir.join(format!("{}.csproj", project.assembly_name));
        let (cfg, dist_sub, ref_prop) = match project.target_kind {
            StandaloneTargetKind::UnityIl2cpp => (
                "Release_IL2CPP",
                "il2cpp",
                format!("-p:UnityInteropDir={}", unity_refs.display()),
            ),
            StandaloneTargetKind::UnityMono => (
                "Release_Mono",
                "mono",
                format!("-p:UnityManagedDir={}", unity_refs.display()),
            ),
            StandaloneTargetKind::UnrealUe4ss => unreachable!(),
        };

        let out = Command::new(&dotnet)
            .arg("build")
            .arg(&csproj_path)
            .arg("-c")
            .arg(cfg)
            .arg("--nologo")
            .arg("-v")
            .arg("minimal")
            .arg(format!("-p:UnityGameDir={}", game_install_dir.display()))
            .arg(format!("-p:BepInExCoreDir={}", bep_core.display()))
            .arg(ref_prop)
            .arg(format!(
                "-p:HasUnityImgui={}",
                if readiness.has_imgui { "true" } else { "false" }
            ))
            .output()
            .map_err(|e| {
                RuntimeError::ExecutionFailed(format!("failed launching dotnet build: {e}"))
            })?;

        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        let combined = format!("{stdout}\n{stderr}").trim().to_owned();

        if !out.status.success() {
            return Err(RuntimeError::ExecutionFailed(format!(
                "dotnet build failed (exit {:?}):\n{combined}",
                out.status.code()
            )));
        }

        let dll_path = work_dir
            .join("dist")
            .join(dist_sub)
            .join(format!("{}.dll", project.assembly_name));
        let dll_bytes = fs::read(&dll_path).map_err(|e| {
            RuntimeError::ExecutionFailed(format!(
                "compiled DLL not found at '{}': {e}\n{combined}",
                dll_path.display()
            ))
        })?;

        Ok(CompiledUnityDll {
            dll_bytes,
            has_imgui_menu: readiness.has_imgui,
            dotnet_version,
            compiler_output: combined,
        })
    })();

    let _ = fs::remove_dir_all(&work_dir);
    compile_res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_sha(seed: u8) -> String {
        format!("{seed:02x}").repeat(32)
    }

    fn sample_unity_manifest(
        id: &str,
        entrypoint: &str,
        entrypoint_bytes: &[u8],
        extra_assets: Vec<(&str, &[u8])>,
    ) -> TrainerManifest {
        let mut artifacts = vec![json!({
            "filename": entrypoint,
            "sha256": dummy_sha(0xaa),
            "size_bytes": entrypoint_bytes.len() as u64
        })];
        for (idx, (name, bytes)) in extra_assets.into_iter().enumerate() {
            artifacts.push(json!({
                "filename": name,
                "sha256": dummy_sha((idx as u8).wrapping_add(1)),
                "size_bytes": bytes.len() as u64
            }));
        }
        serde_json::from_value(json!({
            "schema_version": "1.0.0",
            "id": id,
            "version": "1.2.0",
            "name": "Standalone Unity Test",
            "description": "Tests standalone DLL generation",
            "authors": [{ "name": "Tester" }],
            "license": "MIT",
            "source_repository": "https://github.com/example/standalone",
            "target_game": {
                "game_id": "sample-singleplayer-rpg",
                "game_name": "Sample RPG"
            },
            "supported_versions": [],
            "runtime": {
                "kind": "unity_bridge_v1",
                "api_version": "1.0.0",
                "min_nekod_version": "0.1.0",
                "entrypoint": entrypoint,
                "supported_platforms": ["windows-x64"]
            },
            "permissions": [{
                "scope": "process.write_memory",
                "reason": "Apply mod features",
                "required": true
            }],
            "features": [
                {
                    "id": "god-mode",
                    "name": "God Mode",
                    "description": "Infinite HP",
                    "category": "player",
                    "control_type": "toggle",
                    "default_hotkey": "F1",
                    "mutates_memory": true,
                    "supports_rollback": true,
                    "risk_level": "low"
                },
                {
                    "id": "move-speed",
                    "name": "Move Speed",
                    "description": "Speed multiplier",
                    "category": "player",
                    "control_type": "float",
                    "value_range": { "min": 1.0, "max": 5.0, "step": 0.5, "default": 2.0 },
                    "mutates_memory": true,
                    "supports_rollback": true,
                    "risk_level": "low"
                },
                {
                    "id": "swap-skin",
                    "name": "Swap Skin",
                    "description": "Replace texture",
                    "category": "other",
                    "control_type": "toggle",
                    "default_hotkey": "F2",
                    "mutates_memory": false,
                    "supports_rollback": true,
                    "risk_level": "low"
                },
                {
                    "id": "unlock-char",
                    "name": "Unlock Char",
                    "description": "Hook method",
                    "category": "other",
                    "control_type": "toggle",
                    "default_hotkey": "F3",
                    "mutates_memory": true,
                    "supports_rollback": true,
                    "risk_level": "medium"
                }
            ],
            "compatibility": {
                "singleplayer_only": true,
                "requires_offline_mode": true,
                "anti_cheat_incompatible": []
            },
            "artifacts": artifacts
        }))
        .unwrap()
    }

    #[test]
    fn generates_unity_il2cpp_standalone_project_with_embedded_assets_and_unique_namespace() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pkg = std::env::temp_dir().join(format!("nekod_sa_unity_{nanos}"));
        fs::create_dir_all(pkg.join("scripts")).unwrap();
        fs::create_dir_all(pkg.join("assets")).unwrap();

        let tex_bytes = b"\x89PNG\r\n\x1a\nFAKEPNG";
        fs::write(pkg.join("assets").join("lily.png"), tex_bytes).unwrap();

        let payload = json!({
            "schema_version": "1.0.0",
            "protocol": "nekod_json_line_v1",
            "flavor": "il2cpp",
            "loader": "bepinex_il2cpp",
            "host": "127.0.0.1",
            "port": 19540,
            "auto_discover_by_pid": true,
            "features": [
                {
                    "kind": "toggle_field",
                    "feature_id": "god-mode",
                    "class_name": "PlayerStats",
                    "field_name": "godMode",
                    "enabled_value": true,
                    "disabled_value": false,
                    "persist": true
                },
                {
                    "kind": "set_field",
                    "feature_id": "move-speed",
                    "class_name": "PlayerMove",
                    "field_name": "speed",
                    "persist": true,
                    "scale": 1.0
                },
                {
                    "kind": "replace_texture_material",
                    "feature_id": "swap-skin",
                    "material_name_prefix": "MatBody",
                    "asset_path": "assets/lily.png"
                },
                {
                    "kind": "hook_set_field",
                    "feature_id": "unlock-char",
                    "hook_class": "StageManager",
                    "hook_method": "Awake",
                    "timing": "prefix",
                    "apply_immediately": true,
                    "writes": [
                        {
                            "class_name": "StageManager",
                            "field_name": "playerId",
                            "value": 1
                        }
                    ]
                }
            ]
        });
        let ep_bytes = serde_json::to_vec_pretty(&payload).unwrap();
        fs::write(pkg.join("scripts").join("unity_bridge.json"), &ep_bytes).unwrap();

        let manifest = sample_unity_manifest(
            "dev.example.lily-mod",
            "scripts/unity_bridge.json",
            &ep_bytes,
            vec![("assets/lily.png", tex_bytes)],
        );

        let proj = generate_standalone_project(&StandaloneExportRequest {
            package_dir: pkg.clone(),
            manifest,
            game_install_dir: None,
            fallback_bepinex_core_dir: None,
            profile_hotkeys: BTreeMap::from([("move-speed".to_owned(), "Alt+1".to_owned())]),
        })
        .unwrap();

        assert_eq!(proj.target_kind, StandaloneTargetKind::UnityIl2cpp);
        assert_eq!(proj.plugin_guid, "dev.example.lily-mod");
        assert_eq!(proj.feature_count, 4);
        assert_eq!(proj.embedded_asset_count, 1);
        assert_ne!(proj.unique_namespace, "Nekod.UnityBridge");

        let plan_bytes = proj
            .files
            .iter()
            .find(|(n, _)| n == "nekod_standalone_plan.json")
            .unwrap()
            .1
            .clone();
        let plan_str = String::from_utf8(plan_bytes).unwrap();
        assert!(plan_str.contains("nekod_assets/assets/lily.png"));
        assert!(plan_str.contains("pin_method_hook"));
        assert!(plan_str.contains("Alt+1"));
        assert!(plan_str.contains("\"game_name\": \"Sample RPG\""));
        assert!(plan_str.contains("\"flavor_tag\": \"IL2CPP\""));
        assert!(plan_str.contains("\"hud_label\": \"MoveSpeed\""));
        assert!(plan_str.contains("\"category\": \""));

        let csproj = String::from_utf8(
            proj.files
                .iter()
                .find(|(n, _)| n.ends_with(".csproj"))
                .unwrap()
                .1
                .clone(),
        )
        .unwrap();
        assert!(csproj.contains("<LogicalName>nekod_assets/assets/lily.png</LogicalName>"));
        assert!(csproj.contains("Release_IL2CPP"));
        assert!(csproj.contains("UnityEngine.TextRenderingModule.dll"));

        let host_cs = String::from_utf8(
            proj.files
                .iter()
                .find(|(n, _)| n == "StandaloneModHost.cs")
                .unwrap()
                .1
                .clone(),
        )
        .unwrap();
        assert!(host_cs.contains(&proj.unique_namespace));
        assert!(host_cs.contains("dev.example.lily-mod"));

        let _ = fs::remove_dir_all(&pkg);
    }

    #[test]
    fn generates_ue4ss_standalone_lua_package_without_bom() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pkg = std::env::temp_dir().join(format!("nekod_sa_ue4ss_{nanos}"));
        fs::create_dir_all(pkg.join("scripts")).unwrap();

        let payload = json!({
            "schema_version": "1.0.0",
            "engine_version": "4.27",
            "features": [
                {
                    "kind": "ui_text_localization",
                    "feature_id": "zh-cn",
                    "entries": { "Start": "开始" }
                },
                {
                    "kind": "target_lock",
                    "feature_id": "aimbot",
                    "enemy_class": "BP_Enemy_C"
                },
                {
                    "kind": "trigger_goal",
                    "feature_id": "clear-stage",
                    "goal_class": "BP_Goal_C",
                    "goal_function": "Clear"
                }
            ]
        });
        let ep_bytes = serde_json::to_vec_pretty(&payload).unwrap();
        fs::write(pkg.join("scripts").join("ue4ss.json"), &ep_bytes).unwrap();

        let manifest: TrainerManifest = serde_json::from_value(json!({
            "schema_version": "1.0.0",
            "id": "dev.example.ue4ss-standalone",
            "version": "1.0.0",
            "name": "UE4SS Standalone",
            "description": "UE4SS test",
            "authors": [{ "name": "Tester" }],
            "license": "MIT",
            "source_repository": "https://github.com/example/ue4ss",
            "target_game": {
                "game_id": "sample-singleplayer-rpg",
                "game_name": "Sample UE"
            },
            "supported_versions": [],
            "runtime": {
                "kind": "ue4ss_bridge_v1",
                "api_version": "1.0.0",
                "min_nekod_version": "0.1.0",
                "entrypoint": "scripts/ue4ss.json",
                "supported_platforms": ["windows-x64"]
            },
            "permissions": [{
                "scope": "process.write_memory",
                "reason": "UE4SS reflection",
                "required": true
            }],
            "features": [
                {
                    "id": "zh-cn",
                    "name": "Chinese UI",
                    "description": "Translate UI",
                    "category": "other",
                    "control_type": "toggle",
                    "mutates_memory": false,
                    "supports_rollback": true,
                    "risk_level": "low"
                },
                {
                    "id": "aimbot",
                    "name": "Target Lock",
                    "description": "Lock enemies",
                    "category": "player",
                    "control_type": "toggle",
                    "default_hotkey": "F2",
                    "mutates_memory": true,
                    "supports_rollback": true,
                    "risk_level": "medium"
                },
                {
                    "id": "clear-stage",
                    "name": "Clear Stage",
                    "description": "Finish level",
                    "category": "world",
                    "control_type": "action",
                    "default_hotkey": "Ctrl+F3",
                    "mutates_memory": true,
                    "supports_rollback": false,
                    "risk_level": "medium"
                }
            ],
            "compatibility": {
                "singleplayer_only": true,
                "requires_offline_mode": true,
                "anti_cheat_incompatible": []
            },
            "artifacts": [{
                "filename": "scripts/ue4ss.json",
                "sha256": dummy_sha(0xbb),
                "size_bytes": ep_bytes.len() as u64
            }]
        }))
        .unwrap();

        let proj = generate_standalone_project(&StandaloneExportRequest {
            package_dir: pkg.clone(),
            manifest,
            game_install_dir: None,
            fallback_bepinex_core_dir: None,
            profile_hotkeys: BTreeMap::new(),
        })
        .unwrap();

        assert_eq!(proj.target_kind, StandaloneTargetKind::UnrealUe4ss);
        let main_lua = &proj
            .files
            .iter()
            .find(|(n, _)| n.ends_with("/Scripts/main.lua"))
            .unwrap()
            .1;
        assert!(!main_lua.starts_with(b"\xef\xbb\xbf"));
        let main_str = std::str::from_utf8(main_lua).unwrap();
        assert!(main_str.starts_with("_G.NEKOD_STANDALONE_MODE = true\n"));

        let mod_lua = String::from_utf8(
            proj.files
                .iter()
                .find(|(n, _)| n.ends_with("/Scripts/nekod_standalone_mod.lua"))
                .unwrap()
                .1
                .clone(),
        )
        .unwrap();
        assert!(mod_lua.contains("apply_localization"));
        assert!(mod_lua.contains("bind_key(Key.F2,"));
        assert!(mod_lua.contains("ModifierKey.CONTROL"));
        assert!(mod_lua.contains("trigger_goal"));

        let _ = fs::remove_dir_all(&pkg);
    }

    #[test]
    fn generates_unity_mono_and_rejects_traversal_asset_path() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pkg = std::env::temp_dir().join(format!("nekod_sa_mono_{nanos}"));
        fs::create_dir_all(pkg.join("scripts")).unwrap();

        let payload = json!({
            "schema_version": "1.0.0",
            "protocol": "nekod_json_line_v1",
            "flavor": "mono",
            "loader": "bepinex_mono",
            "host": "127.0.0.1",
            "port": 19540,
            "auto_discover_by_pid": true,
            "features": [
                {
                    "kind": "invoke_method",
                    "feature_id": "heal-now",
                    "class_name": "PlayerStats",
                    "method_name": "Heal",
                    "args": [100]
                },
                {
                    "kind": "target_lock",
                    "feature_id": "aim-lock",
                    "player_class": "PlayerController",
                    "camera_class": "CameraController",
                    "target_class": "EnemyUnit"
                },
                {
                    "kind": "damage_aura",
                    "feature_id": "kill-aura",
                    "player_class": "PlayerController",
                    "target_class": "EnemyUnit",
                    "damage_amount": 9999,
                    "handlers": [{ "component_class": "EnemyUnit", "method_name": "TakeDamage", "args": ["$damage"] }]
                },
                {
                    "kind": "spin_bot",
                    "feature_id": "spin-bot",
                    "player_class": "PlayerController",
                    "spin_node_path": "MeshRoot"
                },
                {
                    "kind": "set_game_object_active",
                    "feature_id": "hide-hud",
                    "game_object_name": "HUDCanvas",
                    "enabled_active": false
                },
                {
                    "kind": "copy_field",
                    "feature_id": "clone-pos",
                    "from_class": "SavedSpawn",
                    "from_field": "pos",
                    "to_class": "PlayerController",
                    "to_field": "pos"
                }
            ]
        });
        let ep_bytes = serde_json::to_vec_pretty(&payload).unwrap();
        fs::write(pkg.join("scripts").join("mono.json"), &ep_bytes).unwrap();

        let manifest: TrainerManifest = serde_json::from_value(json!({
            "schema_version": "1.0.0",
            "id": "dev.example.mono-pack",
            "version": "2.0.1",
            "name": "Mono Pack",
            "description": "Mono export test",
            "authors": [{ "name": "Tester" }],
            "license": "MIT",
            "source_repository": "https://github.com/example/mono",
            "target_game": {
                "game_id": "sample-singleplayer-rpg",
                "game_name": "Sample Mono"
            },
            "supported_versions": [],
            "runtime": {
                "kind": "unity_bridge_v1",
                "api_version": "1.0.0",
                "min_nekod_version": "0.1.0",
                "entrypoint": "scripts/mono.json",
                "supported_platforms": ["windows-x64"]
            },
            "permissions": [{
                "scope": "process.write_memory",
                "reason": "Mono features",
                "required": true
            }],
            "features": [
                { "id": "heal-now", "name": "Heal", "description": "Heal player", "category": "player", "control_type": "action", "mutates_memory": true, "supports_rollback": false, "risk_level": "low" },
                { "id": "aim-lock", "name": "Aim Lock", "description": "Lock target", "category": "other", "control_type": "toggle", "mutates_memory": true, "supports_rollback": true, "risk_level": "medium" },
                { "id": "kill-aura", "name": "Kill Aura", "description": "Aura", "category": "other", "control_type": "toggle", "mutates_memory": true, "supports_rollback": true, "risk_level": "high" },
                { "id": "spin-bot", "name": "SpinBot", "description": "Spin", "category": "other", "control_type": "toggle", "mutates_memory": true, "supports_rollback": true, "risk_level": "medium" },
                { "id": "hide-hud", "name": "Hide HUD", "description": "Toggle HUD", "category": "other", "control_type": "toggle", "mutates_memory": false, "supports_rollback": true, "risk_level": "low" },
                { "id": "clone-pos", "name": "Clone Pos", "description": "Copy field", "category": "player", "control_type": "action", "mutates_memory": true, "supports_rollback": false, "risk_level": "low" }
            ],
            "compatibility": {
                "singleplayer_only": true,
                "requires_offline_mode": true,
                "anti_cheat_incompatible": []
            },
            "artifacts": [{
                "filename": "scripts/mono.json",
                "sha256": dummy_sha(0xcc),
                "size_bytes": ep_bytes.len() as u64
            }]
        }))
        .unwrap();

        let proj = generate_standalone_project(&StandaloneExportRequest {
            package_dir: pkg.clone(),
            manifest,
            game_install_dir: None,
            fallback_bepinex_core_dir: None,
            profile_hotkeys: BTreeMap::new(),
        })
        .unwrap();

        assert_eq!(proj.target_kind, StandaloneTargetKind::UnityMono);
        assert!(proj.assembly_name.ends_with(".Mono"));
        assert_eq!(proj.feature_count, 6);

        let bad_payload = json!({
            "schema_version": "1.0.0",
            "protocol": "nekod_json_line_v1",
            "flavor": "mono",
            "loader": "bepinex_mono",
            "host": "127.0.0.1",
            "port": 19540,
            "features": [{
                "kind": "replace_texture_material",
                "feature_id": "bad-tex",
                "material_name_prefix": "Mat",
                "asset_path": "../secret.png"
            }]
        });
        fs::write(
            pkg.join("scripts").join("bad.json"),
            serde_json::to_vec(&bad_payload).unwrap(),
        )
        .unwrap();
        let bad_manifest: TrainerManifest = serde_json::from_value(json!({
            "schema_version": "1.0.0",
            "id": "dev.example.bad-tex",
            "version": "1.0.0",
            "name": "Bad Tex",
            "description": "Reject traversal",
            "authors": [{ "name": "Tester" }],
            "license": "MIT",
            "source_repository": "https://github.com/example/bad",
            "target_game": { "game_id": "sample-singleplayer-rpg", "game_name": "Sample" },
            "supported_versions": [],
            "runtime": { "kind": "unity_bridge_v1", "api_version": "1.0.0", "min_nekod_version": "0.1.0", "entrypoint": "scripts/bad.json", "supported_platforms": ["windows-x64"] },
            "permissions": [{ "scope": "process.write_memory", "reason": "Test", "required": true }],
            "features": [{ "id": "bad-tex", "name": "Bad Tex", "description": "Bad", "category": "other", "control_type": "toggle", "mutates_memory": false, "supports_rollback": true, "risk_level": "low" }],
            "compatibility": { "singleplayer_only": true, "requires_offline_mode": true, "anti_cheat_incompatible": [] },
            "artifacts": [{ "filename": "scripts/bad.json", "sha256": dummy_sha(0xdd), "size_bytes": 10 }]
        })).unwrap();
        assert!(
            generate_standalone_project(&StandaloneExportRequest {
                package_dir: pkg.clone(),
                manifest: bad_manifest,
                game_install_dir: None,
                fallback_bepinex_core_dir: None,
                profile_hotkeys: BTreeMap::new(),
            })
            .is_err()
        );

        let _ = fs::remove_dir_all(&pkg);
    }
}
