using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using BepInEx;
using BepInEx.Configuration;
using UnityEngine;
#if IL2CPP
using BepInEx.Unity.IL2CPP;
using Il2CppInterop.Runtime.Injection;
#endif

namespace __NEKOD_NAMESPACE__
{
    internal sealed class RpcCallSpec
    {
        public string Op;
        public Dictionary<string, object> Params;
    }

    internal sealed class NumericTargetSpec
    {
        public string Op;
        public string PinId;
        public string ClassName;
        public string FieldName;
        public double? Scale;
        public bool Reciprocal;
    }

    internal sealed class StandaloneFeatureModel
    {
        public string Id;
        public string Name;
        public string Description;
        public string Category; // player | inventory | world | time | economy | camera | other
        public string HudLabel;
        public string HudTag;
        public string ControlType; // toggle | action | integer | float
        public string DefaultHotkey;
        public double DefaultValue;
        public double MinValue;
        public double MaxValue;
        public double Step;
        public readonly List<RpcCallSpec> EnableCalls = new List<RpcCallSpec>();
        public readonly List<RpcCallSpec> DisableCalls = new List<RpcCallSpec>();
        public readonly List<RpcCallSpec> ActionCalls = new List<RpcCallSpec>();
        public readonly List<NumericTargetSpec> NumericTargets = new List<NumericTargetSpec>();

        public ConfigEntry<bool> EnabledConfig;
        public ConfigEntry<double> ValueConfig;
        public ConfigEntry<string> HotkeyConfig;

        public bool Active;
        public bool HasAppliedValue;
        public double CurrentValue;
        public long LastActionMs = -100000;
        public ParsedKeyCombo ParsedHotkey;
        public string LastHotkeySpec;
        public string LastError;
    }

    internal struct ParsedKeyCombo
    {
        public bool Valid;
        public int Vk;
        public bool Ctrl;
        public bool Alt;
        public bool Shift;
    }

    internal sealed class HudToastEntry
    {
        public string Text;
        public int Tone; // 0 = info, 1 = ok, 2 = warn/error
        public long CreatedMs;
    }

    internal sealed class HudDisplayItem
    {
        public string Label;
        public string Tag;
        public string Hotkey;
        public bool Muted;
        public float MeasureWidth;
    }

    internal static class Win32Keys
    {
        private const int VkShift = 0x10;
        private const int VkControl = 0x11;
        private const int VkMenu = 0x12;

        [DllImport("user32.dll")]
        private static extern short GetAsyncKeyState(int vKey);

        public static bool IsVkDown(int vk)
        {
            if (vk <= 0) return false;
            try
            {
                return (GetAsyncKeyState(vk) & 0x8000) != 0;
            }
            catch
            {
                return false;
            }
        }

        public static bool IsComboDown(ParsedKeyCombo combo)
        {
            if (!combo.Valid) return false;
            if (!IsVkDown(combo.Vk)) return false;
            if (combo.Ctrl != IsVkDown(VkControl)) return false;
            if (combo.Alt != IsVkDown(VkMenu)) return false;
            if (combo.Shift != IsVkDown(VkShift)) return false;
            return true;
        }

        public static ParsedKeyCombo Parse(string raw)
        {
            var result = new ParsedKeyCombo();
            if (string.IsNullOrWhiteSpace(raw)) return result;

            string[] parts = raw.Split(new[] { '+' }, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length == 0) return result;

            int mainVk = 0;
            for (int i = 0; i < parts.Length; i++)
            {
                string tok = parts[i].Trim();
                if (tok.Length == 0) continue;
                string upper = tok.ToUpperInvariant();
                if (upper == "CTRL" || upper == "CONTROL") { result.Ctrl = true; continue; }
                if (upper == "ALT" || upper == "MENU") { result.Alt = true; continue; }
                if (upper == "SHIFT") { result.Shift = true; continue; }

                int vk = TokenToVk(upper);
                if (vk <= 0) return new ParsedKeyCombo();
                mainVk = vk;
            }

            if (mainVk <= 0) return new ParsedKeyCombo();
            result.Vk = mainVk;
            result.Valid = true;
            return result;
        }

        private static int TokenToVk(string upper)
        {
            switch (upper)
            {
                case "INS":
                case "INSERT": return 0x2D;
                case "DEL":
                case "DELETE": return 0x2E;
                case "HOME": return 0x24;
                case "END": return 0x23;
                case "PGUP":
                case "PAGEUP": return 0x21;
                case "PGDN":
                case "PAGEDOWN": return 0x22;
                case "TAB": return 0x09;
                case "SPACE": return 0x20;
                case "BACK":
                case "BACKSPACE": return 0x08;
                case "ENTER":
                case "RETURN": return 0x0D;
                case "TILDE":
                case "OEM3":
                case "`": return 0xC0;
                case "MINUS":
                case "-": return 0xBD;
                case "PLUS":
                case "EQUALS":
                case "=": return 0xBB;
                case "LEFTBRACKET":
                case "[": return 0xDB;
                case "RIGHTBRACKET":
                case "]": return 0xDD;
            }

            if (upper.Length == 1)
            {
                char c = upper[0];
                if ((c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z'))
                    return (int)c;
            }

            if (upper.StartsWith("F", StringComparison.Ordinal) &&
                int.TryParse(upper.Substring(1), NumberStyles.Integer, CultureInfo.InvariantCulture, out int fNum) &&
                fNum >= 1 && fNum <= 24)
            {
                return 0x70 + (fNum - 1);
            }

            if (upper.StartsWith("NUMPAD", StringComparison.Ordinal) &&
                int.TryParse(upper.Substring(6), NumberStyles.Integer, CultureInfo.InvariantCulture, out int npNum) &&
                npNum >= 0 && npNum <= 9)
            {
                return 0x60 + npNum;
            }

            if (upper.StartsWith("NUM", StringComparison.Ordinal) &&
                int.TryParse(upper.Substring(3), NumberStyles.Integer, CultureInfo.InvariantCulture, out int numDigit) &&
                numDigit >= 0 && numDigit <= 9)
            {
                return 0x60 + numDigit;
            }

            return 0;
        }
    }

    public sealed class NekodStandaloneBehaviour : MonoBehaviour
    {
        private const string ModGuid = "__NEKOD_PLUGIN_GUID__";
        private const string ModName = "__NEKOD_PLUGIN_NAME__";
        private const string ModVersion = "__NEKOD_PLUGIN_VERSION__";
        private const string PlanResourceName = "nekod_standalone_plan.json";

        internal static BridgeServer Server;
        internal static Action<string> LogFn = _ => { };
        internal static ConfigFile PluginConfig;

        private static readonly List<StandaloneFeatureModel> Features = new List<StandaloneFeatureModel>();
        private static readonly List<HudToastEntry> Toasts = new List<HudToastEntry>();
        private static readonly List<HudDisplayItem> HudItemsScratch = new List<HudDisplayItem>();
        private static readonly List<string> AvailableCategories = new List<string>();
        private static readonly List<StandaloneFeatureModel> FilteredFeatures = new List<StandaloneFeatureModel>();

        private static ConfigEntry<string> _menuKeyEntry;
        private static ConfigEntry<bool> _showBootBannerEntry;
        private static ConfigEntry<bool> _autoApplyEntry;
        private static ConfigEntry<bool> _keepRunningEntry;
        private static ConfigEntry<bool> _showHudOverlayEntry;
        private static ConfigEntry<string> _hudKeyEntry;
        private static ConfigEntry<bool> _showEmptyHudHintEntry;
        private static ConfigEntry<bool> _hudRgbAnimEntry;
        private static ConfigEntry<float> _uiScaleEntry;
        private static ConfigEntry<bool> _unlockCursorEntry;

        private static string _gameName = ModName;
        private static string _flavorTag = "STANDALONE";

        private static ParsedKeyCombo _menuKeyCombo;
        private static string _lastMenuKeySpec;
        private static bool _wasMenuKeyDown;
        private static ParsedKeyCombo _hudKeyCombo;
        private static string _lastHudKeySpec;
        private static bool _wasHudKeyDown;
        private static readonly bool[] _prevFeatureKeyDown = new bool[256];

        private static bool _initialized;
        private static bool _menuOpen;
        private static bool _cleanedUp;
        private static int _processExitHooked;
        private static string _statusBanner = "Ready";
        private static readonly Stopwatch Clock = Stopwatch.StartNew();

        private static bool _cursorCaptured;
        private static CursorLockMode _savedLockMode = CursorLockMode.None;
        private static bool _savedCursorVisible = true;

#if HAS_IMGUI
        private const float PanelWidth = 540f;
        private const float HeaderHeight = 48f;
        private const float TabBarHeight = 34f;
        private const float FooterHeight = 34f;
        private const float PanelMaxHeight = 620f;
        private const float CardHeight = 58f;
        private const float CardGap = 6f;

        private float _winX = 36f;
        private float _winY = 36f;
        private static bool _dragging;
        private float _dragOffX;
        private float _dragOffY;
        private static int _activeSliderIndex = -1;
        private string _selectedTab = "all";
        private Vector2 _scrollPos;
        private long _lastSliderRpcMs;

        private Texture2D _solidTex;
        private bool _solidTexTried;
        private Texture2D _hudGradTex;
        private bool _hudGradTexTried;
        private bool _stylesReady;

        private GUIStyle _styleHeaderTitle;
        private GUIStyle _styleChipText;
        private GUIStyle _styleTab;
        private GUIStyle _styleTabActive;
        private GUIStyle _styleCardTitle;
        private GUIStyle _styleCardDesc;
        private GUIStyle _styleHotkeyChip;
        private GUIStyle _styleButtonFlat;
        private GUIStyle _styleFooterText;
        private GUIStyle _styleFooterBrand;
        private GUIStyle _styleHudPlain;
        private GUIStyle _styleHudRich;
        private GUIStyle _styleHudTag;
        private GUIStyle _styleHudHotkey;
        private GUIStyle _styleHudWmText;
        private GUIStyle _styleHudBadge;
        private GUIStyle _styleToastText;

        private readonly StringBuilder _rgbSb = new StringBuilder(256);
        private readonly GUIContent _measureContent = new GUIContent();

        // Deep Emerald Obsidian + Nekod RGB Overlay Palette
        private static readonly Color BgHeader = new Color(0.043f, 0.106f, 0.086f, 0.97f);       // #0B1B16
        private static readonly Color BgTabBar = new Color(0.055f, 0.075f, 0.071f, 0.97f);       // #0E1312
        private static readonly Color BgCanvas = new Color(0.043f, 0.055f, 0.051f, 0.96f);       // #0B0E0D
        private static readonly Color BgCard = new Color(0.067f, 0.082f, 0.078f, 0.96f);         // #111514
        private static readonly Color BgCardHover = new Color(0.090f, 0.125f, 0.114f, 0.98f);    // #17201D
        private static readonly Color BgCardActive = new Color(0.071f, 0.125f, 0.106f, 0.98f);   // #12201B
        private static readonly Color BgSwitchOff = new Color(0.118f, 0.153f, 0.141f, 1f);       // #1E2724
        private static readonly Color BgSliderTrack = new Color(0.106f, 0.137f, 0.129f, 1f);     // #1B2321
        private static readonly Color BorderSubtle = new Color(1f, 1f, 1f, 0.09f);
        private static readonly Color BorderActive = new Color(0.220f, 0.718f, 0.533f, 0.55f);
        private static readonly Color AccentEmerald = new Color(0.220f, 0.718f, 0.533f, 1f);     // #38B788
        private static readonly Color AccentEmeraldDark = new Color(0.157f, 0.541f, 0.400f, 1f); // #288A66
        private static readonly Color TextPrimary = new Color(0.925f, 0.960f, 0.945f, 1f);
        private static readonly Color TextSecondary = new Color(0.831f, 0.855f, 0.847f, 1f);
        private static readonly Color TextMuted = new Color(0.490f, 0.549f, 0.525f, 1f);         // #7D8C86
        private static readonly Color TextSlateMuted = new Color(0.631f, 0.631f, 0.667f, 1f);    // #A1A1AA
        private static readonly Color TextError = new Color(0.949f, 0.420f, 0.420f, 1f);
        private static readonly Color HudWatermarkBg = new Color(0.039f, 0.047f, 0.071f, 0.80f);
        private static readonly Color HudWatermarkBorder = new Color(1f, 1f, 1f, 0.14f);
        private static readonly Color HudLiveBg = new Color(0.133f, 0.773f, 0.369f, 0.22f);
        private static readonly Color HudLiveBorder = new Color(0.290f, 0.871f, 0.502f, 0.45f);
        private static readonly Color HudLiveText = new Color(0.290f, 0.871f, 0.502f, 1f);       // #4ADE80
        private static readonly Color HudHotkeyBg = new Color(1f, 1f, 1f, 0.11f);
        private static readonly Color HudHotkeyMutedBg = new Color(1f, 1f, 1f, 0.06f);
        private static readonly Color ShadowBlack = new Color(0f, 0f, 0f, 0.88f);

        private static readonly Color[] RgbStops =
        {
            new Color(1.000f, 0.302f, 0.427f, 1f), // #FF4D6D
            new Color(1.000f, 0.745f, 0.043f, 1f), // #FFBE0B
            new Color(0.024f, 0.839f, 0.627f, 1f), // #06D6A0
            new Color(0.220f, 0.741f, 0.973f, 1f), // #38BDF8
            new Color(0.659f, 0.333f, 0.969f, 1f), // #A855F7
            new Color(1.000f, 0.302f, 0.427f, 1f)  // wrap #FF4D6D
        };
#endif

#if IL2CPP
        public NekodStandaloneBehaviour(IntPtr ptr) : base(ptr) { }
#endif

        internal static void Bootstrap(ConfigFile config, Action<string> log)
        {
            PluginConfig = config;
            LogFn = log ?? (_ => { });

            if (_initialized) return;
            _initialized = true;
            _cleanedUp = false;

            _menuKeyEntry = config.Bind("General", "MenuKey", "Insert", "Hotkey to toggle the Nekod standalone mod menu.");
            _hudKeyEntry = config.Bind("General", "HudKey", "End", "Hotkey to toggle the top-right RGB floating HUD overlay.");
            _showHudOverlayEntry = config.Bind("General", "ShowHudOverlay", true, "Show the top-right RGB ArrayList floating HUD overlay.");
            _showEmptyHudHintEntry = config.Bind("General", "ShowEmptyHudHint", true, "Show subtle hotkey hint below the HUD watermark when no modules are active.");
            _hudRgbAnimEntry = config.Bind("General", "HudRgbAnimation", true, "Animate flowing RGB colors on the HUD overlay.");
            _showBootBannerEntry = config.Bind("General", "ShowBootBanner", true, "Show a brief startup toast notification.");
            _autoApplyEntry = config.Bind("General", "AutoApplySavedToggles", false, "Automatically enable toggles saved as true in config on startup.");
            _keepRunningEntry = config.Bind("General", "KeepRunningInBackground", true, "Keep Unity running in background.");
            _uiScaleEntry = config.Bind("General", "UiScale", 0.0f, "UI scale factor (0 = automatic based on screen height, otherwise 0.5 - 2.5).");
            _unlockCursorEntry = config.Bind("General", "UnlockCursorWhenMenuOpen", true, "Unlock and show the mouse cursor while the Insert menu is open.");

            RefreshMenuKey();
            RefreshHudKey();
            EnsureBackgroundRun();

            string harmonyId = "org.nekod.standalone." + ModGuid + "." + Process.GetCurrentProcess().Id;
            Server = new BridgeServer(0, "", LogFn, harmonyId);
            Server.StartStandalone();

            LoadPlanFromEmbeddedResource(config);

            if (System.Threading.Interlocked.Exchange(ref _processExitHooked, 1) == 0)
            {
                AppDomain.CurrentDomain.ProcessExit += (_, _) => ShutdownAll();
            }

            _statusBanner = $"{ModName} v{ModVersion} · {Features.Count} modules";
            if (_showBootBannerEntry.Value)
            {
                PushToast($"{ModName} ready · [{_menuKeyEntry.Value}] Menu", 1);
            }
            LogFn($"[NekodStandalone] Loaded '{ModName}' ({ModGuid} v{ModVersion}, {_flavorTag}), {Features.Count} features, MenuKey={_menuKeyEntry.Value}, HudKey={_hudKeyEntry.Value}");
        }

        private static void EnsureBackgroundRun()
        {
            if (_keepRunningEntry != null && _keepRunningEntry.Value && !Application.runInBackground)
            {
                Application.runInBackground = true;
            }
        }

        private static void RefreshMenuKey()
        {
            string spec = _menuKeyEntry != null ? (_menuKeyEntry.Value ?? "Insert") : "Insert";
            if (!string.Equals(spec, _lastMenuKeySpec, StringComparison.Ordinal))
            {
                _lastMenuKeySpec = spec;
                _menuKeyCombo = Win32Keys.Parse(spec);
            }
        }

        private static void RefreshHudKey()
        {
            string spec = _hudKeyEntry != null ? (_hudKeyEntry.Value ?? "End") : "End";
            if (!string.Equals(spec, _lastHudKeySpec, StringComparison.Ordinal))
            {
                _lastHudKeySpec = spec;
                _hudKeyCombo = Win32Keys.Parse(spec);
            }
        }

        private static void PushToast(string text, int tone)
        {
            if (string.IsNullOrEmpty(text)) return;
            Toasts.Add(new HudToastEntry
            {
                Text = text,
                Tone = tone,
                CreatedMs = Clock.ElapsedMilliseconds
            });
            while (Toasts.Count > 4)
            {
                Toasts.RemoveAt(0);
            }
        }

        private static void LoadPlanFromEmbeddedResource(ConfigFile config)
        {
            Features.Clear();
            AvailableCategories.Clear();
            string rawJson = null;
            var asm = typeof(NekodStandaloneBehaviour).Assembly;

            using (Stream direct = asm.GetManifestResourceStream(PlanResourceName))
            {
                if (direct != null)
                {
                    using (var reader = new StreamReader(direct, Encoding.UTF8))
                    {
                        rawJson = reader.ReadToEnd();
                    }
                }
            }

            if (rawJson == null)
            {
                foreach (string resName in asm.GetManifestResourceNames())
                {
                    if (resName.EndsWith(PlanResourceName, StringComparison.OrdinalIgnoreCase))
                    {
                        using (Stream s = asm.GetManifestResourceStream(resName))
                        {
                            if (s != null)
                            {
                                using (var reader = new StreamReader(s, Encoding.UTF8))
                                {
                                    rawJson = reader.ReadToEnd();
                                }
                                break;
                            }
                        }
                    }
                }
            }

            if (string.IsNullOrEmpty(rawJson))
            {
                LogFn("[NekodStandalone] Embedded resource '" + PlanResourceName + "' not found.");
                return;
            }

            var root = MiniJson.Deserialize(rawJson) as Dictionary<string, object>;
            if (root == null) return;

            string parsedGame = GetStr(root, "game_name");
            if (!string.IsNullOrWhiteSpace(parsedGame)) _gameName = parsedGame.Trim();
            else _gameName = ModName;

            string parsedFlavor = GetStr(root, "flavor_tag");
            if (!string.IsNullOrWhiteSpace(parsedFlavor)) _flavorTag = parsedFlavor.Trim().ToUpperInvariant();
            else
            {
#if IL2CPP
                _flavorTag = "IL2CPP";
#else
                _flavorTag = "MONO";
#endif
            }

            if (root.TryGetValue("default_menu_key", out object rawMenuKey) && rawMenuKey is string mk && !string.IsNullOrWhiteSpace(mk))
            {
                if (_menuKeyEntry != null && string.Equals(_menuKeyEntry.Value, "Insert", StringComparison.Ordinal))
                {
                    _menuKeyEntry.Value = mk.Trim();
                    RefreshMenuKey();
                }
            }

            if (!root.TryGetValue("features", out object rawFeaturesObj) || !(rawFeaturesObj is List<object> rawFeatures))
                return;

            var catSeen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            for (int i = 0; i < rawFeatures.Count; i++)
            {
                var fd = rawFeatures[i] as Dictionary<string, object>;
                if (fd == null) continue;

                string fid = GetStr(fd, "id") ?? ("feature_" + i);
                string fname = GetStr(fd, "name") ?? fid;
                string fcat = (GetStr(fd, "category") ?? "other").ToLowerInvariant();
                if (string.IsNullOrWhiteSpace(fcat)) fcat = "other";

                string fHudLabel = GetStr(fd, "hud_label");
                if (string.IsNullOrWhiteSpace(fHudLabel)) fHudLabel = MakeFallbackHudLabel(fid);
                string fHudTag = GetStr(fd, "hud_tag") ?? "";

                var feat = new StandaloneFeatureModel
                {
                    Id = fid,
                    Name = fname,
                    Description = GetStr(fd, "description") ?? "",
                    Category = fcat,
                    HudLabel = fHudLabel,
                    HudTag = fHudTag,
                    ControlType = (GetStr(fd, "control_type") ?? "toggle").ToLowerInvariant(),
                    DefaultHotkey = GetStr(fd, "hotkey") ?? "",
                    DefaultValue = GetDouble(fd, "default_value", 1.0),
                    MinValue = GetDouble(fd, "min_value", 0.0),
                    MaxValue = GetDouble(fd, "max_value", 10.0),
                    Step = GetDouble(fd, "step", 0.5)
                };

                if (feat.MaxValue <= feat.MinValue) feat.MaxValue = feat.MinValue + 10.0;
                if (feat.Step <= 0.0) feat.Step = 0.5;
                feat.CurrentValue = feat.DefaultValue;

                ParseCalls(fd, "enable_calls", feat.EnableCalls);
                ParseCalls(fd, "disable_calls", feat.DisableCalls);
                ParseCalls(fd, "action_calls", feat.ActionCalls);
                ParseNumericTargets(fd, feat.NumericTargets);

                string section = "Feature." + SanitizeConfigSection(feat.Id);
                feat.HotkeyConfig = config.Bind(section, "Hotkey", feat.DefaultHotkey, "Optional Win32 hotkey for " + feat.Name);
                feat.LastHotkeySpec = feat.HotkeyConfig.Value;
                feat.ParsedHotkey = Win32Keys.Parse(feat.HotkeyConfig.Value);

                if (feat.ControlType == "toggle")
                {
                    feat.EnabledConfig = config.Bind(section, "Enabled", false, feat.Description);
                    if (_autoApplyEntry != null && _autoApplyEntry.Value && feat.EnabledConfig.Value)
                    {
                        ToggleFeature(feat, true, false);
                    }
                }
                else if (feat.ControlType == "integer" || feat.ControlType == "float")
                {
                    feat.ValueConfig = config.Bind(section, "Value", feat.DefaultValue, feat.Description);
                    feat.CurrentValue = Clamp(feat.ValueConfig.Value, feat.MinValue, feat.MaxValue);
                }

                if (catSeen.Add(fcat))
                {
                    AvailableCategories.Add(fcat);
                }
                Features.Add(feat);
            }
        }

        private static string MakeFallbackHudLabel(string id)
        {
            if (string.IsNullOrWhiteSpace(id)) return "Module";
            var sb = new StringBuilder(id.Length);
            bool cap = true;
            for (int i = 0; i < id.Length; i++)
            {
                char ch = id[i];
                if (ch == '-' || ch == '_' || ch == '.')
                {
                    cap = true;
                    continue;
                }
                if (cap)
                {
                    sb.Append(char.ToUpperInvariant(ch));
                    cap = false;
                }
                else
                {
                    sb.Append(ch);
                }
            }
            return sb.Length > 0 ? sb.ToString() : "Module";
        }

        private static void ParseCalls(Dictionary<string, object> fd, string key, List<RpcCallSpec> dest)
        {
            if (!fd.TryGetValue(key, out object rawObj) || !(rawObj is List<object> list)) return;
            foreach (object item in list)
            {
                if (!(item is Dictionary<string, object> map)) continue;
                string op = GetStr(map, "op");
                if (string.IsNullOrEmpty(op)) continue;
                var p = map.TryGetValue("params", out object pObj) && pObj is Dictionary<string, object> pMap
                    ? pMap
                    : new Dictionary<string, object>(StringComparer.Ordinal);
                dest.Add(new RpcCallSpec { Op = op, Params = p });
            }
        }

        private static void ParseNumericTargets(Dictionary<string, object> fd, List<NumericTargetSpec> dest)
        {
            if (!fd.TryGetValue("numeric_targets", out object rawObj) || !(rawObj is List<object> list)) return;
            foreach (object item in list)
            {
                if (!(item is Dictionary<string, object> map)) continue;
                string cls = GetStr(map, "class_name");
                string fld = GetStr(map, "field_name");
                if (string.IsNullOrEmpty(cls) || string.IsNullOrEmpty(fld)) continue;
                double? scale = null;
                if (map.TryGetValue("scale", out object scObj) && scObj != null)
                {
                    scale = ToDouble(scObj, 1.0);
                }
                dest.Add(new NumericTargetSpec
                {
                    Op = GetStr(map, "op") ?? "set_field",
                    PinId = GetStr(map, "pin_id") ?? "",
                    ClassName = cls,
                    FieldName = fld,
                    Scale = scale,
                    Reciprocal = GetBool(map, "reciprocal", false)
                });
            }
        }

        private static bool ExecuteRpcBatch(List<RpcCallSpec> calls, out string error)
        {
            error = null;
            if (Server == null)
            {
                error = "standalone engine not started";
                return false;
            }
            for (int i = 0; i < calls.Count; i++)
            {
                string reply = Server.ExecuteDirect(calls[i].Op, calls[i].Params);
                if (!TryCheckOk(reply, out string callErr))
                {
                    error = callErr;
                    return false;
                }
            }
            return true;
        }

        private static void ToggleFeature(StandaloneFeatureModel feat, bool enable, bool notify = true)
        {
            if (feat == null) return;
            List<RpcCallSpec> batch = enable ? feat.EnableCalls : feat.DisableCalls;
            if (ExecuteRpcBatch(batch, out string err))
            {
                feat.Active = enable;
                feat.LastError = null;
                if (feat.EnabledConfig != null) feat.EnabledConfig.Value = enable;
                _statusBanner = $"{feat.Name}: {(enable ? "ON" : "OFF")}";
                if (notify) PushToast($"{feat.HudLabel} {(enable ? "ON" : "OFF")}", enable ? 1 : 0);
            }
            else
            {
                feat.LastError = err;
                _statusBanner = $"{feat.Name} error: {err}";
                if (notify) PushToast($"{feat.HudLabel}: {err}", 2);
                LogFn("[NekodStandalone] " + _statusBanner);
            }
        }

        private static void TriggerAction(StandaloneFeatureModel feat, bool notify = true)
        {
            if (feat == null) return;
            if (ExecuteRpcBatch(feat.ActionCalls, out string err))
            {
                feat.LastError = null;
                feat.LastActionMs = Clock.ElapsedMilliseconds;
                _statusBanner = $"{feat.Name}: executed";
                if (notify) PushToast($"{feat.HudLabel} executed", 1);
            }
            else
            {
                feat.LastError = err;
                _statusBanner = $"{feat.Name} error: {err}";
                if (notify) PushToast($"{feat.HudLabel}: {err}", 2);
                LogFn("[NekodStandalone] " + _statusBanner);
            }
        }

        private static void ApplyNumeric(StandaloneFeatureModel feat, double rawVal, bool persistConfig, bool notify = false)
        {
            if (feat == null || Server == null) return;
            if (double.IsNaN(rawVal) || double.IsInfinity(rawVal)) return;

            double clamped = Clamp(rawVal, feat.MinValue, feat.MaxValue);
            if (feat.ControlType == "integer") clamped = Math.Round(clamped);
            feat.CurrentValue = clamped;
            if (persistConfig && feat.ValueConfig != null) feat.ValueConfig.Value = clamped;

            for (int i = 0; i < feat.NumericTargets.Count; i++)
            {
                NumericTargetSpec target = feat.NumericTargets[i];
                double baseVal = target.Reciprocal
                    ? (clamped > 0.0001 ? 1.0 / clamped : 1.0)
                    : clamped;
                double scaled = baseVal * (target.Scale ?? 1.0);
                object jsonVal = (feat.ControlType == "integer" && !target.Scale.HasValue && !target.Reciprocal)
                    ? (object)(long)Math.Round(scaled)
                    : (object)scaled;

                var p = new Dictionary<string, object>(StringComparer.Ordinal)
                {
                    { "class_name", target.ClassName },
                    { "field_name", target.FieldName },
                    { "value", jsonVal }
                };
                if (string.Equals(target.Op, "pin_field", StringComparison.Ordinal))
                {
                    p["id"] = target.PinId;
                }

                string reply = Server.ExecuteDirect(target.Op, p);
                if (!TryCheckOk(reply, out string err))
                {
                    feat.LastError = err;
                    _statusBanner = $"{feat.Name} error: {err}";
                    if (notify) PushToast($"{feat.HudLabel}: {err}", 2);
                    return;
                }
            }

            feat.HasAppliedValue = true;
            feat.LastError = null;
            string formatted = feat.ControlType == "integer"
                ? ((long)Math.Round(clamped)).ToString(CultureInfo.InvariantCulture)
                : clamped.ToString("0.##", CultureInfo.InvariantCulture);
            _statusBanner = $"{feat.Name} = {formatted}";
            if (notify) PushToast($"{feat.HudLabel} = {formatted}", 1);
        }

        private static void DisableAllActive(bool notify = true)
        {
            int count = 0;
            for (int i = Features.Count - 1; i >= 0; i--)
            {
                StandaloneFeatureModel feat = Features[i];
                if (feat.ControlType == "toggle" && feat.Active)
                {
                    ToggleFeature(feat, false, false);
                    count++;
                }
                else if (feat.HasAppliedValue)
                {
                    feat.HasAppliedValue = false;
                    count++;
                }
            }
            _statusBanner = count > 0 ? $"Disabled {count} active modules" : "No active modules";
            if (notify) PushToast(_statusBanner, 0);
        }

        private static void SetMenuOpen(bool open)
        {
            if (_menuOpen == open) return;
            _menuOpen = open;
            if (!open)
            {
#if HAS_IMGUI
                _dragging = false;
                _activeSliderIndex = -1;
#endif
                RestoreCursorIfCaptured();
            }
            else
            {
                CaptureAndUnlockCursorIfEnabled();
            }
        }

        private static void CaptureAndUnlockCursorIfEnabled()
        {
            if (_unlockCursorEntry == null || !_unlockCursorEntry.Value) return;
            try
            {
                if (!_cursorCaptured)
                {
                    _savedLockMode = Cursor.lockState;
                    _savedCursorVisible = Cursor.visible;
                    _cursorCaptured = true;
                }
                Cursor.lockState = CursorLockMode.None;
                Cursor.visible = true;
            }
            catch { }
        }

        private static void RestoreCursorIfCaptured()
        {
            if (!_cursorCaptured) return;
            _cursorCaptured = false;
            try
            {
                Cursor.lockState = _savedLockMode;
                Cursor.visible = _savedCursorVisible;
            }
            catch { }
        }

        private static void ShutdownAll()
        {
            if (_cleanedUp) return;
            _cleanedUp = true;

            RestoreCursorIfCaptured();

            if (Server != null)
            {
                for (int i = Features.Count - 1; i >= 0; i--)
                {
                    if (Features[i].ControlType == "toggle" && Features[i].Active && Features[i].DisableCalls.Count > 0)
                    {
                        try { ExecuteRpcBatch(Features[i].DisableCalls, out _); } catch { }
                        Features[i].Active = false;
                    }
                }
                try { Server.Stop(); } catch { }
            }
        }

        private void Update()
        {
            EnsureBackgroundRun();
            Server?.PumpMainThread();

            RefreshMenuKey();
            bool menuDown = Win32Keys.IsComboDown(_menuKeyCombo);
            if (menuDown && !_wasMenuKeyDown)
            {
                SetMenuOpen(!_menuOpen);
            }
            _wasMenuKeyDown = menuDown;

            RefreshHudKey();
            bool hudDown = Win32Keys.IsComboDown(_hudKeyCombo);
            if (hudDown && !_wasHudKeyDown && _showHudOverlayEntry != null)
            {
                _showHudOverlayEntry.Value = !_showHudOverlayEntry.Value;
                PushToast(_showHudOverlayEntry.Value ? "HUD Overlay: ON" : "HUD Overlay: OFF", _showHudOverlayEntry.Value ? 1 : 0);
            }
            _wasHudKeyDown = hudDown;

            if (_menuOpen)
            {
                CaptureAndUnlockCursorIfEnabled();
            }

            int count = Features.Count < _prevFeatureKeyDown.Length ? Features.Count : _prevFeatureKeyDown.Length;
            for (int i = 0; i < count; i++)
            {
                StandaloneFeatureModel feat = Features[i];
                if (feat.HotkeyConfig != null && !string.Equals(feat.HotkeyConfig.Value, feat.LastHotkeySpec, StringComparison.Ordinal))
                {
                    feat.LastHotkeySpec = feat.HotkeyConfig.Value;
                    feat.ParsedHotkey = Win32Keys.Parse(feat.LastHotkeySpec);
                }

                bool down = feat.ParsedHotkey.Valid && Win32Keys.IsComboDown(feat.ParsedHotkey);
                if (down && !_prevFeatureKeyDown[i])
                {
                    if (feat.ControlType == "toggle") ToggleFeature(feat, !feat.Active, true);
                    else if (feat.ControlType == "action") TriggerAction(feat, true);
                    else if (feat.ControlType == "integer" || feat.ControlType == "float") ApplyNumeric(feat, feat.CurrentValue, true, true);
                }
                _prevFeatureKeyDown[i] = down;
            }
        }

        private void LateUpdate()
        {
            Server?.PumpLateUpdate();
        }

        private void OnApplicationFocus(bool hasFocus)
        {
            EnsureBackgroundRun();
        }

        private void OnApplicationQuit()
        {
            ShutdownAll();
        }

#if HAS_IMGUI
        private float ComputeUiScale()
        {
            if (_uiScaleEntry != null && _uiScaleEntry.Value > 0.05f)
            {
                return Mathf.Clamp(_uiScaleEntry.Value, 0.5f, 2.5f);
            }
            float auto = Screen.height / 1080f;
            return Mathf.Clamp(auto, 0.85f, 1.75f);
        }

        private Texture2D EnsureSolidTexture()
        {
            if (_solidTex != null || _solidTexTried) return _solidTex;
            _solidTexTried = true;
            try
            {
                _solidTex = new Texture2D(1, 1);
                _solidTex.SetPixel(0, 0, Color.white);
                _solidTex.Apply();
                _solidTex.hideFlags = HideFlags.HideAndDontSave;
            }
            catch
            {
                _solidTex = null;
            }
            return _solidTex;
        }

        private Texture2D EnsureHudGradientTexture()
        {
            if (_hudGradTex != null || _hudGradTexTried) return _hudGradTex;
            _hudGradTexTried = true;
            try
            {
                const int w = 16;
                _hudGradTex = new Texture2D(w, 1);
                for (int x = 0; x < w; x++)
                {
                    float t = x / (float)(w - 1);
                    float alpha = Mathf.Lerp(0.32f, 0.84f, t);
                    _hudGradTex.SetPixel(x, 0, new Color(0.039f, 0.047f, 0.071f, alpha));
                }
                _hudGradTex.wrapMode = TextureWrapMode.Clamp;
                _hudGradTex.Apply();
                _hudGradTex.hideFlags = HideFlags.HideAndDontSave;
            }
            catch
            {
                _hudGradTex = null;
            }
            return _hudGradTex;
        }

        private void EnsureStyles()
        {
            if (_stylesReady) return;
            _stylesReady = true;

            GUIStyle baseLabel = GUI.skin != null ? GUI.skin.label : new GUIStyle();

            _styleHeaderTitle = new GUIStyle(baseLabel)
            {
                fontSize = 14,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleLeft,
                wordWrap = false,
                clipping = TextClipping.Clip,
                richText = false
            };

            _styleChipText = new GUIStyle(baseLabel)
            {
                fontSize = 10,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleCenter,
                wordWrap = false,
                richText = false
            };

            _styleTab = new GUIStyle(baseLabel)
            {
                fontSize = 11,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleCenter,
                wordWrap = false,
                richText = false
            };

            _styleTabActive = new GUIStyle(_styleTab);

            _styleCardTitle = new GUIStyle(baseLabel)
            {
                fontSize = 13,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleLeft,
                wordWrap = false,
                clipping = TextClipping.Clip,
                richText = false
            };

            _styleCardDesc = new GUIStyle(baseLabel)
            {
                fontSize = 11,
                fontStyle = FontStyle.Normal,
                alignment = TextAnchor.MiddleLeft,
                wordWrap = false,
                clipping = TextClipping.Clip,
                richText = false
            };

            _styleHotkeyChip = new GUIStyle(baseLabel)
            {
                fontSize = 10,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleCenter,
                wordWrap = false,
                richText = false
            };

            _styleButtonFlat = new GUIStyle(baseLabel)
            {
                fontSize = 11,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleCenter,
                wordWrap = false,
                richText = false
            };

            _styleFooterText = new GUIStyle(baseLabel)
            {
                fontSize = 11,
                fontStyle = FontStyle.Normal,
                alignment = TextAnchor.MiddleLeft,
                wordWrap = false,
                clipping = TextClipping.Clip,
                richText = false
            };

            _styleFooterBrand = new GUIStyle(baseLabel)
            {
                fontSize = 11,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleRight,
                wordWrap = false,
                richText = false
            };

            _styleHudPlain = new GUIStyle(baseLabel)
            {
                fontSize = 13,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleRight,
                wordWrap = false,
                richText = false
            };

            _styleHudRich = new GUIStyle(_styleHudPlain)
            {
                richText = true
            };

            _styleHudTag = new GUIStyle(baseLabel)
            {
                fontSize = 11,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleRight,
                wordWrap = false,
                richText = false
            };

            _styleHudHotkey = new GUIStyle(baseLabel)
            {
                fontSize = 10,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleCenter,
                wordWrap = false,
                richText = false
            };

            _styleHudWmText = new GUIStyle(baseLabel)
            {
                fontSize = 12,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleLeft,
                wordWrap = false,
                richText = true
            };

            _styleHudBadge = new GUIStyle(baseLabel)
            {
                fontSize = 10,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleCenter,
                wordWrap = false,
                richText = false
            };

            _styleToastText = new GUIStyle(baseLabel)
            {
                fontSize = 12,
                fontStyle = FontStyle.Bold,
                alignment = TextAnchor.MiddleLeft,
                wordWrap = false,
                clipping = TextClipping.Clip,
                richText = false
            };
        }

        private float MeasureWidth(GUIStyle style, string text)
        {
            if (string.IsNullOrEmpty(text)) return 0f;
            _measureContent.text = text;
            Vector2 sz = style.CalcSize(_measureContent);
            return sz.x;
        }

        private void DrawRect(Rect rect, Color col)
        {
            if (rect.width <= 0f || rect.height <= 0f) return;
            Texture2D tex = EnsureSolidTexture();
            Color prev = GUI.color;
            GUI.color = col;
            if (tex != null)
            {
                GUI.DrawTexture(rect, tex);
            }
            else
            {
                GUI.Box(rect, GUIContent.none);
            }
            GUI.color = prev;
        }

        private void DrawBorder(Rect rect, Color col)
        {
            DrawRect(new Rect(rect.x, rect.y, rect.width, 1f), col);
            DrawRect(new Rect(rect.x, rect.yMax - 1f, rect.width, 1f), col);
            DrawRect(new Rect(rect.x, rect.y, 1f, rect.height), col);
            DrawRect(new Rect(rect.xMax - 1f, rect.y, 1f, rect.height), col);
        }

        private static Color SampleRgbFlow(float phase)
        {
            float p = phase - Mathf.Floor(phase);
            float scaled = p * 5f;
            int idx = Mathf.Clamp((int)scaled, 0, 4);
            float frac = scaled - idx;
            return Color.Lerp(RgbStops[idx], RgbStops[idx + 1], frac);
        }

        private void DrawRgbAccentStrip(Rect rect, float basePhase, int segments)
        {
            if (segments < 1) segments = 1;
            bool anim = _hudRgbAnimEntry == null || _hudRgbAnimEntry.Value;
            if (!anim)
            {
                DrawRect(rect, AccentEmerald);
                return;
            }
            float segW = rect.width / segments;
            for (int i = 0; i < segments; i++)
            {
                float w = (i == segments - 1) ? (rect.xMax - (rect.x + i * segW)) : (segW + 0.5f);
                Color c = SampleRgbFlow(basePhase + i * (0.65f / segments));
                DrawRect(new Rect(rect.x + i * segW, rect.y, w, rect.height), c);
            }
        }

        private string BuildRgbRichText(string text, float basePhase)
        {
            if (string.IsNullOrEmpty(text)) return "";
            bool anim = _hudRgbAnimEntry == null || _hudRgbAnimEntry.Value;
            if (!anim)
            {
                return "<color=#38B788>" + EscapeRichText(text) + "</color>";
            }

            _rgbSb.Clear();
            float step = text.Length > 1 ? 0.55f / text.Length : 0.08f;
            for (int i = 0; i < text.Length; i++)
            {
                char ch = text[i];
                if (ch == ' ')
                {
                    _rgbSb.Append(' ');
                    continue;
                }
                Color c = SampleRgbFlow(basePhase + i * step);
                int r = Mathf.Clamp(Mathf.RoundToInt(c.r * 255f), 0, 255);
                int g = Mathf.Clamp(Mathf.RoundToInt(c.g * 255f), 0, 255);
                int b = Mathf.Clamp(Mathf.RoundToInt(c.b * 255f), 0, 255);
                _rgbSb.Append("<color=#");
                _rgbSb.Append(r.ToString("X2", CultureInfo.InvariantCulture));
                _rgbSb.Append(g.ToString("X2", CultureInfo.InvariantCulture));
                _rgbSb.Append(b.ToString("X2", CultureInfo.InvariantCulture));
                _rgbSb.Append('>');
                if (ch == '<') _rgbSb.Append("\u2039");
                else if (ch == '>') _rgbSb.Append("\u203A");
                else _rgbSb.Append(ch);
                _rgbSb.Append("</color>");
            }
            return _rgbSb.ToString();
        }

        private static string EscapeRichText(string raw)
        {
            if (string.IsNullOrEmpty(raw)) return "";
            return raw.Replace("<", "\u2039").Replace(">", "\u203A");
        }

        private void DrawStyledText(Rect rect, string text, GUIStyle style, Color col)
        {
            Color prev = style.normal.textColor;
            style.normal.textColor = col;
            GUI.Label(rect, text, style);
            style.normal.textColor = prev;
        }

        private bool DrawFlatButton(Rect rect, string text, Color bg, Color hoverBg, Color borderCol, Color textCol, GUIStyle style, out bool isHovered)
        {
            Event ev = Event.current;
            isHovered = ev != null && rect.Contains(ev.mousePosition);
            DrawRect(rect, isHovered ? hoverBg : bg);
            if (borderCol.a > 0.001f)
            {
                DrawBorder(rect, borderCol);
            }
            DrawStyledText(rect, text, style, textCol);

            if (ev != null && ev.type == EventType.MouseDown && ev.button == 0 && isHovered)
            {
                ev.Use();
                return true;
            }
            return false;
        }

        private void OnGUI()
        {
            EnsureStyles();
            float scale = ComputeUiScale();
            float virtW = Screen.width / scale;
            float virtH = Screen.height / scale;

            Matrix4x4 prevMatrix = GUI.matrix;
            GUI.matrix = Matrix4x4.TRS(Vector3.zero, Quaternion.identity, new Vector3(scale, scale, 1f));
            try
            {
                long nowMs = Clock.ElapsedMilliseconds;
                float flowPhase = (nowMs / 4500f) % 1f;

                if (_showHudOverlayEntry == null || _showHudOverlayEntry.Value)
                {
                    DrawHudOverlay(virtW, virtH, nowMs, flowPhase);
                }

                DrawToasts(virtW, virtH, nowMs);

                if (_menuOpen)
                {
                    DrawClickGui(virtW, virtH, nowMs, flowPhase);
                }
            }
            finally
            {
                GUI.matrix = prevMatrix;
            }
        }

        private void DrawHudOverlay(float virtW, float virtH, long nowMs, float flowPhase)
        {
            const float rightMargin = 14f;
            float topY = 14f;

            // Count active modules
            int activeCount = 0;
            for (int i = 0; i < Features.Count; i++)
            {
                if (Features[i].Active || Features[i].HasAppliedValue) activeCount++;
            }

            // Build Watermark Pill: NEKOD | GameName | IL2CPP | LIVE
            string shortGame = _gameName.Length > 20 ? _gameName.Substring(0, 19) + "…" : _gameName;
            string wmPlain = $"NEKOD  |  {shortGame}  |  {_flavorTag}";
            float wmTextW = MeasureWidth(_styleHudWmText, wmPlain);
            string badgeText = activeCount > 0 ? $"{activeCount} ON" : "LIVE";
            float badgeW = Mathf.Max(38f, MeasureWidth(_styleHudBadge, badgeText) + 12f);
            float wmW = wmTextW + badgeW + 30f;
            const float wmH = 26f;

            Rect wmRect = new Rect(virtW - rightMargin - wmW, topY, wmW, wmH);
            DrawRect(wmRect, HudWatermarkBg);
            DrawBorder(wmRect, HudWatermarkBorder);
            DrawRgbAccentStrip(new Rect(wmRect.x, wmRect.y, wmRect.width, 2f), flowPhase, 12);

            string wmRich =
                BuildRgbRichText("NEKOD", flowPhase) +
                "<color=#4B5563> | </color>" +
                "<color=#E4E4E7>" + EscapeRichText(shortGame) + "</color>" +
                "<color=#4B5563> | </color>" +
                "<color=#C4C9C7>" + EscapeRichText(_flavorTag) + "</color>";
            DrawStyledText(new Rect(wmRect.x + 10f, wmRect.y + 3f, wmTextW + 12f, wmH - 4f), wmRich, _styleHudWmText, TextPrimary);

            Rect badgeRect = new Rect(wmRect.xMax - badgeW - 7f, wmRect.y + 5f, badgeW, 17f);
            DrawRect(badgeRect, HudLiveBg);
            DrawBorder(badgeRect, HudLiveBorder);
            DrawStyledText(badgeRect, badgeText, _styleHudBadge, HudLiveText);

            // Gather HUD items: active toggles + applied numerics + recent actions (6s)
            HudItemsScratch.Clear();
            for (int i = 0; i < Features.Count; i++)
            {
                StandaloneFeatureModel f = Features[i];
                bool isToggleActive = f.ControlType == "toggle" && f.Active;
                bool isNumApplied = (f.ControlType == "integer" || f.ControlType == "float") && f.HasAppliedValue;
                bool isRecentAction = f.ControlType == "action" && (nowMs - f.LastActionMs) >= 0 && (nowMs - f.LastActionMs) < 6000;

                if (!isToggleActive && !isNumApplied && !isRecentAction) continue;

                string tag = f.HudTag ?? "";
                if (isNumApplied)
                {
                    tag = f.ControlType == "integer"
                        ? ((long)Math.Round(f.CurrentValue)).ToString(CultureInfo.InvariantCulture)
                        : f.CurrentValue.ToString("0.##", CultureInfo.InvariantCulture) + "x";
                }

                string hk = !string.IsNullOrWhiteSpace(f.LastHotkeySpec) ? f.LastHotkeySpec.Trim() : "";
                float w = MeasureWidth(_styleHudPlain, f.HudLabel)
                    + (tag.Length > 0 ? MeasureWidth(_styleHudTag, "[" + tag + "]") + 8f : 0f)
                    + (hk.Length > 0 ? MeasureWidth(_styleHudHotkey, hk) + 12f : 0f);

                HudItemsScratch.Add(new HudDisplayItem
                {
                    Label = f.HudLabel,
                    Tag = tag,
                    Hotkey = hk,
                    Muted = isRecentAction && !isToggleActive && !isNumApplied,
                    MeasureWidth = w
                });
            }

            float curY = wmRect.yMax + 7f;
            if (HudItemsScratch.Count == 0)
            {
                if (_showEmptyHudHintEntry == null || _showEmptyHudHintEntry.Value)
                {
                    string mk = _menuKeyEntry != null ? _menuKeyEntry.Value : "Insert";
                    string hk = _hudKeyEntry != null ? _hudKeyEntry.Value : "End";
                    string hint = BuildRgbRichText("READY", flowPhase) + $" <color=#9CA3AF>· [{EscapeRichText(mk)}] Menu · [{EscapeRichText(hk)}] HUD</color>";
                    float hw = MeasureWidth(_styleHudWmText, $"READY · [{mk}] Menu · [{hk}] HUD") + 18f;
                    Rect hRect = new Rect(virtW - rightMargin - hw, curY, hw, 22f);
                    DrawRect(hRect, new Color(0.039f, 0.047f, 0.071f, 0.72f));
                    DrawBorder(hRect, new Color(1f, 1f, 1f, 0.10f));
                    DrawStyledText(new Rect(hRect.x + 8f, hRect.y + 1f, hw - 16f, 20f), hint, _styleHudWmText, TextSecondary);
                }
                return;
            }

            // Sort: non-muted first, then descending measured width, then label asc
            HudItemsScratch.Sort((a, b) =>
            {
                if (a.Muted != b.Muted) return a.Muted ? 1 : -1;
                float diff = b.MeasureWidth - a.MeasureWidth;
                if (Mathf.Abs(diff) > 0.5f) return diff > 0f ? 1 : -1;
                return string.Compare(a.Label, b.Label, StringComparison.OrdinalIgnoreCase);
            });

            Texture2D gradTex = EnsureHudGradientTexture();
            float maxHudBottom = virtH - 80f;

            for (int idx = 0; idx < HudItemsScratch.Count; idx++)
            {
                if (curY + 22f > maxHudBottom) break;
                HudDisplayItem item = HudItemsScratch[idx];
                float rowPhase = flowPhase + idx * 0.07f;

                float labelW = MeasureWidth(_styleHudPlain, item.Label);
                float tagW = item.Tag.Length > 0 ? MeasureWidth(_styleHudTag, "[" + item.Tag + "]") : 0f;
                float hkW = item.Hotkey.Length > 0 ? MeasureWidth(_styleHudHotkey, item.Hotkey) + 8f : 0f;

                float contentW = 10f + (hkW > 0 ? hkW + 6f : 0f) + (tagW > 0 ? tagW + 6f : 0f) + labelW + 14f;
                float rowH = item.Muted ? 20f : 22f;
                Rect rowRect = new Rect(virtW - rightMargin - contentW, curY, contentW, rowH);

                if (gradTex != null)
                {
                    Color prev = GUI.color;
                    GUI.color = Color.white;
                    GUI.DrawTexture(rowRect, gradTex);
                    GUI.color = prev;
                }
                else
                {
                    DrawRect(rowRect, HudWatermarkBg);
                }

                // Right-edge glowing vertical bar (3px RGB or 2px muted slate)
                if (item.Muted)
                {
                    DrawRect(new Rect(rowRect.xMax - 2f, rowRect.y, 2f, rowRect.height), new Color(0.631f, 0.631f, 0.667f, 0.45f));
                }
                else
                {
                    Color barCol = (_hudRgbAnimEntry == null || _hudRgbAnimEntry.Value)
                        ? SampleRgbFlow(rowPhase)
                        : AccentEmerald;
                    DrawRect(new Rect(rowRect.xMax - 3f, rowRect.y, 3f, rowRect.height), barCol);
                }

                float cursorX = rowRect.x + 8f;
                if (hkW > 0f)
                {
                    Rect hkRect = new Rect(cursorX, rowRect.y + 3f, hkW, rowRect.height - 6f);
                    DrawRect(hkRect, item.Muted ? HudHotkeyMutedBg : HudHotkeyBg);
                    DrawStyledText(hkRect, item.Hotkey, _styleHudHotkey, item.Muted ? new Color(0.63f, 0.63f, 0.67f, 0.8f) : new Color(0.84f, 0.84f, 0.86f, 0.92f));
                    cursorX += hkW + 6f;
                }

                if (tagW > 0f)
                {
                    string bracketTag = "[" + item.Tag + "]";
                    Rect tagRect = new Rect(cursorX, rowRect.y, tagW + 2f, rowRect.height);
                    DrawStyledText(new Rect(tagRect.x + 1f, tagRect.y + 1f, tagRect.width, tagRect.height), bracketTag, _styleHudTag, ShadowBlack);
                    DrawStyledText(tagRect, bracketTag, _styleHudTag, item.Muted ? new Color(0.63f, 0.63f, 0.67f, 0.72f) : new Color(0.89f, 0.89f, 0.91f, 0.88f));
                    cursorX += tagW + 6f;
                }

                Rect labelRect = new Rect(cursorX, rowRect.y, labelW + 4f, rowRect.height);
                // 1px crisp drop shadow
                DrawStyledText(new Rect(labelRect.x + 1f, labelRect.y + 1f, labelRect.width, labelRect.height), item.Label, _styleHudPlain, ShadowBlack);
                if (item.Muted)
                {
                    DrawStyledText(labelRect, item.Label, _styleHudPlain, TextSlateMuted);
                }
                else
                {
                    DrawStyledText(labelRect, BuildRgbRichText(item.Label, rowPhase), _styleHudRich, TextPrimary);
                }

                curY += rowH + 2f;
            }
        }

        private void DrawToasts(float virtW, float virtH, long nowMs)
        {
            for (int i = Toasts.Count - 1; i >= 0; i--)
            {
                if (nowMs - Toasts[i].CreatedMs > 2800)
                {
                    Toasts.RemoveAt(i);
                }
            }
            if (Toasts.Count == 0) return;

            float y = virtH - 16f;
            for (int i = Toasts.Count - 1; i >= 0; i--)
            {
                HudToastEntry t = Toasts[i];
                long age = nowMs - t.CreatedMs;
                float alpha = age > 2350 ? Mathf.Clamp01(1f - (age - 2350) / 450f) : 1f;

                float w = Mathf.Clamp(MeasureWidth(_styleToastText, t.Text) + 28f, 150f, 340f);
                const float h = 28f;
                y -= h;

                Rect tr = new Rect(virtW - 14f - w, y, w, h);
                Color bg = new Color(BgCard.r, BgCard.g, BgCard.b, 0.92f * alpha);
                Color border = new Color(1f, 1f, 1f, 0.12f * alpha);
                Color accent = t.Tone == 2 ? TextError : (t.Tone == 1 ? AccentEmerald : TextMuted);
                accent.a *= alpha;

                DrawRect(tr, bg);
                DrawBorder(tr, border);
                DrawRect(new Rect(tr.x, tr.y, 3f, tr.height), accent);
                DrawStyledText(new Rect(tr.x + 10f, tr.y, tr.width - 16f, tr.height), t.Text, _styleToastText, new Color(TextPrimary.r, TextPrimary.g, TextPrimary.b, alpha));

                y -= 6f;
            }
        }

        private static string FormatTabLabel(string cat, int activeCount)
        {
            if (cat == "all") return "All";
            if (cat == "active") return activeCount > 0 ? $"Active ({activeCount})" : "Active";
            if (string.IsNullOrEmpty(cat)) return "Other";
            return char.ToUpperInvariant(cat[0]) + cat.Substring(1);
        }

        private void RebuildFilteredFeatures(out int activeCount)
        {
            FilteredFeatures.Clear();
            activeCount = 0;
            for (int i = 0; i < Features.Count; i++)
            {
                StandaloneFeatureModel f = Features[i];
                bool isActive = f.Active || f.HasAppliedValue;
                if (isActive) activeCount++;

                if (_selectedTab == "all")
                {
                    FilteredFeatures.Add(f);
                }
                else if (_selectedTab == "active")
                {
                    if (isActive) FilteredFeatures.Add(f);
                }
                else if (string.Equals(f.Category, _selectedTab, StringComparison.OrdinalIgnoreCase))
                {
                    FilteredFeatures.Add(f);
                }
            }
        }

        private void DrawClickGui(float virtW, float virtH, long nowMs, float flowPhase)
        {
            RebuildFilteredFeatures(out int activeCount);

            float maxPanelH = Mathf.Min(PanelMaxHeight, Mathf.Max(280f, virtH - 24f));
            float rawContentH = Mathf.Max(110f, 8f + FilteredFeatures.Count * (CardHeight + CardGap));
            float viewHeight = Mathf.Min(rawContentH, maxPanelH - HeaderHeight - TabBarHeight - FooterHeight);
            if (viewHeight < 120f) viewHeight = 120f;
            float totalHeight = HeaderHeight + TabBarHeight + viewHeight + FooterHeight;

            _winX = Mathf.Clamp(_winX, 8f, Mathf.Max(8f, virtW - PanelWidth - 8f));
            _winY = Mathf.Clamp(_winY, 8f, Mathf.Max(8f, virtH - totalHeight - 8f));

            Rect headerRect = new Rect(_winX, _winY, PanelWidth, HeaderHeight);
            // Reserve right action button zone so clicking HUD / OFF ALL / X doesn't drag
            Rect dragZone = new Rect(headerRect.x, headerRect.y, headerRect.width - 172f, headerRect.height);

            Event ev = Event.current;
            if (ev != null)
            {
                if (ev.type == EventType.MouseDown && ev.button == 0 && dragZone.Contains(ev.mousePosition))
                {
                    _dragging = true;
                    _dragOffX = ev.mousePosition.x - _winX;
                    _dragOffY = ev.mousePosition.y - _winY;
                    ev.Use();
                }
                else if (ev.type == EventType.MouseDrag && _dragging)
                {
                    _winX = Mathf.Clamp(ev.mousePosition.x - _dragOffX, 8f, Mathf.Max(8f, virtW - PanelWidth - 8f));
                    _winY = Mathf.Clamp(ev.mousePosition.y - _dragOffY, 8f, Mathf.Max(8f, virtH - totalHeight - 8f));
                    ev.Use();
                }
                else if (ev.type == EventType.MouseUp)
                {
                    _dragging = false;
                    _activeSliderIndex = -1;
                }
            }

            Rect panelRect = new Rect(_winX, _winY, PanelWidth, totalHeight);
            headerRect = new Rect(_winX, _winY, PanelWidth, HeaderHeight);
            Rect tabRect = new Rect(_winX, _winY + HeaderHeight, PanelWidth, TabBarHeight);
            Rect bodyRect = new Rect(_winX, _winY + HeaderHeight + TabBarHeight, PanelWidth, viewHeight);
            Rect footerRect = new Rect(_winX, _winY + HeaderHeight + TabBarHeight + viewHeight, PanelWidth, FooterHeight);

            // Main Canvas + Outer Subtle Border
            DrawRect(panelRect, BgCanvas);
            DrawRect(headerRect, BgHeader);
            DrawRect(tabRect, BgTabBar);
            DrawRect(footerRect, BgHeader);
            DrawBorder(panelRect, new Color(1f, 1f, 1f, 0.12f));
            DrawRgbAccentStrip(new Rect(panelRect.x, panelRect.y, panelRect.width, 2f), flowPhase, 18);

            // Header Left: Emerald Dot + Title + Version/Flavor Chip
            DrawRect(new Rect(headerRect.x + 14f, headerRect.y + 20f, 8f, 8f), AccentEmerald);
            string verChip = $"v{ModVersion} · {_flavorTag}";
            float chipW = Mathf.Max(68f, MeasureWidth(_styleChipText, verChip) + 14f);
            float titleMaxW = headerRect.width - 172f - 28f - chipW - 10f;
            float titleMeasured = Mathf.Min(titleMaxW, MeasureWidth(_styleHeaderTitle, ModName) + 6f);
            DrawStyledText(new Rect(headerRect.x + 28f, headerRect.y + 12f, titleMaxW, 24f), ModName, _styleHeaderTitle, TextPrimary);

            Rect verRect = new Rect(headerRect.x + 28f + titleMeasured + 6f, headerRect.y + 15f, chipW, 18f);
            if (verRect.xMax < headerRect.xMax - 172f)
            {
                DrawRect(verRect, BgCard);
                DrawBorder(verRect, BorderSubtle);
                DrawStyledText(verRect, verChip, _styleChipText, AccentEmerald);
            }

            // Header Right: HUD toggle pill, OFF ALL button, Close button
            bool hudOn = _showHudOverlayEntry == null || _showHudOverlayEntry.Value;
            Rect hudBtnRect = new Rect(headerRect.xMax - 164f, headerRect.y + 12f, 52f, 24f);
            if (DrawFlatButton(
                    hudBtnRect,
                    "HUD",
                    hudOn ? AccentEmeraldDark : BgCard,
                    hudOn ? AccentEmerald : BgCardHover,
                    hudOn ? AccentEmerald : BorderSubtle,
                    TextPrimary,
                    _styleButtonFlat,
                    out _))
            {
                if (_showHudOverlayEntry != null)
                {
                    _showHudOverlayEntry.Value = !hudOn;
                    PushToast(_showHudOverlayEntry.Value ? "HUD Overlay: ON" : "HUD Overlay: OFF", _showHudOverlayEntry.Value ? 1 : 0);
                }
            }

            Rect offAllRect = new Rect(headerRect.xMax - 106f, headerRect.y + 12f, 64f, 24f);
            if (DrawFlatButton(
                    offAllRect,
                    "OFF ALL",
                    BgCard,
                    BgCardHover,
                    BorderSubtle,
                    activeCount > 0 ? TextPrimary : TextMuted,
                    _styleButtonFlat,
                    out _))
            {
                DisableAllActive(true);
            }

            Rect closeRect = new Rect(headerRect.xMax - 36f, headerRect.y + 12f, 24f, 24f);
            if (DrawFlatButton(
                    closeRect,
                    "×",
                    BgCard,
                    new Color(0.55f, 0.16f, 0.18f, 0.95f),
                    BorderSubtle,
                    TextPrimary,
                    _styleButtonFlat,
                    out _))
            {
                SetMenuOpen(false);
                return;
            }

            DrawRect(new Rect(headerRect.x, headerRect.yMax - 1f, headerRect.width, 1f), BorderSubtle);

            // Category Filter Tabs
            float tx = tabRect.x + 10f;
            DrawCategoryTab(ref tx, tabRect, "all", FormatTabLabel("all", activeCount));
            DrawCategoryTab(ref tx, tabRect, "active", FormatTabLabel("active", activeCount));
            for (int c = 0; c < AvailableCategories.Count; c++)
            {
                string cat = AvailableCategories[c];
                if (tx + 56f > tabRect.xMax - 8f) break;
                DrawCategoryTab(ref tx, tabRect, cat, FormatTabLabel(cat, activeCount));
            }
            DrawRect(new Rect(tabRect.x, tabRect.yMax - 1f, tabRect.width, 1f), BorderSubtle);

            // Scrollable Card List (custom scrollbar, zero default Unity chrome)
            bool hasOverflow = rawContentH > (viewHeight - 10f);
            Rect scrollViewRect = new Rect(bodyRect.x + 10f, bodyRect.y + 6f, bodyRect.width - (hasOverflow ? 22f : 20f), bodyRect.height - 12f);
            Rect scrollContentRect = new Rect(0f, 0f, scrollViewRect.width, Mathf.Max(scrollViewRect.height, rawContentH));

            _scrollPos = GUI.BeginScrollView(scrollViewRect, _scrollPos, scrollContentRect, GUIStyle.none, GUIStyle.none);

            if (FilteredFeatures.Count == 0)
            {
                DrawStyledText(new Rect(12f, 24f, scrollContentRect.width - 24f, 24f), "No modules match this category filter.", _styleCardDesc, TextMuted);
            }
            else
            {
                float cy = 4f;
                for (int i = 0; i < FilteredFeatures.Count; i++)
                {
                    DrawFeatureCard(i, FilteredFeatures[i], new Rect(0f, cy, scrollContentRect.width, CardHeight), nowMs);
                    cy += CardHeight + CardGap;
                }
            }

            GUI.EndScrollView();

            // Custom 4px Right Scrollbar Track & Emerald Thumb
            if (hasOverflow)
            {
                Rect trackRect = new Rect(bodyRect.xMax - 8f, bodyRect.y + 8f, 4f, bodyRect.height - 16f);
                DrawRect(trackRect, BgSliderTrack);
                float ratio = Mathf.Clamp01(scrollViewRect.height / rawContentH);
                float thumbH = Mathf.Max(22f, trackRect.height * ratio);
                float maxScroll = Mathf.Max(1f, rawContentH - scrollViewRect.height);
                float scrollFrac = Mathf.Clamp01(_scrollPos.y / maxScroll);
                float thumbY = trackRect.y + (trackRect.height - thumbH) * scrollFrac;
                DrawRect(new Rect(trackRect.x, thumbY, trackRect.width, thumbH), AccentEmerald);
            }

            // Footer Bar
            DrawRect(new Rect(footerRect.x, footerRect.y, footerRect.width, 1f), BorderSubtle);
            DrawRect(new Rect(footerRect.x + 12f, footerRect.y + 14f, 6f, 6f), AccentEmerald);
            DrawStyledText(new Rect(footerRect.x + 24f, footerRect.y + 7f, footerRect.width - 216f, 20f), _statusBanner, _styleFooterText, TextSecondary);

            string mkHint = _menuKeyEntry != null ? _menuKeyEntry.Value : "Insert";
            string hkHint = _hudKeyEntry != null ? _hudKeyEntry.Value : "End";
            DrawStyledText(new Rect(footerRect.xMax - 190f, footerRect.y + 7f, 128f, 20f), $"[{mkHint}] Menu · [{hkHint}] HUD", _styleFooterBrand, TextMuted);
            DrawStyledText(new Rect(footerRect.xMax - 58f, footerRect.y + 7f, 46f, 20f), "NEKOD", _styleFooterBrand, AccentEmerald);
        }

        private void DrawCategoryTab(ref float tx, Rect tabBarRect, string key, string label)
        {
            float w = Mathf.Max(46f, MeasureWidth(_styleTab, label) + 18f);
            Rect r = new Rect(tx, tabBarRect.y + 2f, w, tabBarRect.height - 3f);
            bool selected = string.Equals(_selectedTab, key, StringComparison.OrdinalIgnoreCase);

            Event ev = Event.current;
            bool hovered = ev != null && r.Contains(ev.mousePosition);
            if (hovered && !selected)
            {
                DrawRect(new Rect(r.x, r.y + 3f, r.width, r.height - 6f), new Color(1f, 1f, 1f, 0.04f));
            }
            if (selected)
            {
                DrawRect(new Rect(r.x, r.y + 2f, r.width, r.height - 4f), new Color(0.220f, 0.718f, 0.533f, 0.12f));
                DrawRect(new Rect(r.x + 6f, r.yMax - 2f, r.width - 12f, 2f), AccentEmerald);
            }

            DrawStyledText(r, label, selected ? _styleTabActive : _styleTab, selected ? AccentEmerald : (hovered ? TextPrimary : TextMuted));

            if (ev != null && ev.type == EventType.MouseDown && ev.button == 0 && hovered)
            {
                _selectedTab = key;
                _scrollPos = Vector2.zero;
                ev.Use();
            }

            tx += w + 4f;
        }

        private void DrawFeatureCard(int idx, StandaloneFeatureModel feat, Rect row, long nowMs)
        {
            bool isOn = feat.Active || feat.HasAppliedValue;
            Event ev = Event.current;
            bool cardHovered = ev != null && row.Contains(ev.mousePosition);

            Color cardBg = isOn ? BgCardActive : (cardHovered ? BgCardHover : BgCard);
            DrawRect(row, cardBg);
            DrawBorder(row, isOn ? BorderActive : BorderSubtle);
            if (isOn)
            {
                DrawRect(new Rect(row.x, row.y, 3f, row.height), AccentEmerald);
            }

            bool isNumeric = feat.ControlType == "integer" || feat.ControlType == "float";
            float rightReserve = isNumeric ? 228f : 88f;
            float leftX = row.x + 12f;
            float leftMaxW = row.width - rightReserve - 16f;

            // Title + Inline [Hotkey] Chip
            float hkW = 0f;
            if (!string.IsNullOrWhiteSpace(feat.LastHotkeySpec))
            {
                hkW = MeasureWidth(_styleHotkeyChip, feat.LastHotkeySpec) + 12f;
            }
            float titleAvail = hkW > 0f ? Mathf.Max(60f, leftMaxW - hkW - 8f) : leftMaxW;
            float titleMeasured = Mathf.Min(titleAvail, MeasureWidth(_styleCardTitle, feat.Name) + 4f);
            DrawStyledText(new Rect(leftX, row.y + 8f, titleAvail, 22f), feat.Name, _styleCardTitle, TextPrimary);

            if (hkW > 0f)
            {
                Rect hkRect = new Rect(leftX + titleMeasured + 6f, row.y + 10f, hkW, 18f);
                DrawRect(hkRect, new Color(1f, 1f, 1f, 0.08f));
                DrawBorder(hkRect, BorderSubtle);
                DrawStyledText(hkRect, feat.LastHotkeySpec, _styleHotkeyChip, TextSecondary);
            }

            // Subtitle / Error
            string sub = !string.IsNullOrEmpty(feat.LastError) ? feat.LastError : feat.Description;
            if (string.IsNullOrEmpty(sub)) sub = feat.Id;
            DrawStyledText(
                new Rect(leftX, row.y + 31f, leftMaxW, 19f),
                sub,
                _styleCardDesc,
                !string.IsNullOrEmpty(feat.LastError) ? TextError : TextMuted);

            // Right Controls
            if (feat.ControlType == "toggle")
            {
                DrawToggleSwitch(new Rect(row.xMax - 68f, row.y + 18f, 54f, 22f), feat);
            }
            else if (feat.ControlType == "action")
            {
                bool justRan = (nowMs - feat.LastActionMs) >= 0 && (nowMs - feat.LastActionMs) < 1200;
                Rect btnRect = new Rect(row.xMax - 80f, row.y + 16f, 68f, 26f);
                if (DrawFlatButton(
                        btnRect,
                        justRan ? "DONE" : "RUN",
                        justRan ? AccentEmerald : AccentEmeraldDark,
                        AccentEmerald,
                        AccentEmerald,
                        TextPrimary,
                        _styleButtonFlat,
                        out _))
                {
                    TriggerAction(feat, true);
                }
            }
            else
            {
                DrawNumericControl(idx, feat, row);
            }
        }

        private void DrawToggleSwitch(Rect rect, StandaloneFeatureModel feat)
        {
            Event ev = Event.current;
            bool hovered = ev != null && rect.Contains(ev.mousePosition);

            Color trackCol = feat.Active
                ? (hovered ? new Color(0.259f, 0.788f, 0.592f, 1f) : AccentEmerald)
                : (hovered ? new Color(0.165f, 0.212f, 0.196f, 1f) : BgSwitchOff);

            DrawRect(rect, trackCol);
            DrawBorder(rect, feat.Active ? AccentEmerald : BorderSubtle);

            float knobSize = rect.height - 4f;
            float knobX = feat.Active ? (rect.xMax - knobSize - 2f) : (rect.x + 2f);
            DrawRect(new Rect(knobX, rect.y + 2f, knobSize, knobSize), TextPrimary);

            Rect stateRect = feat.Active
                ? new Rect(rect.x + 2f, rect.y, rect.width - knobSize - 4f, rect.height)
                : new Rect(rect.x + knobSize + 2f, rect.y, rect.width - knobSize - 4f, rect.height);
            DrawStyledText(stateRect, feat.Active ? "ON" : "OFF", _styleHotkeyChip, feat.Active ? TextPrimary : TextMuted);

            if (ev != null && ev.type == EventType.MouseDown && ev.button == 0 && hovered)
            {
                ToggleFeature(feat, !feat.Active, true);
                ev.Use();
            }
        }

        private void DrawNumericControl(int idx, StandaloneFeatureModel feat, Rect row)
        {
            // Layout right-to-left: [SET 40] [+] [-] [slider 108] [valBadge 50]
            Rect setRect = new Rect(row.xMax - 48f, row.y + 17f, 38f, 24f);
            Rect plusRect = new Rect(setRect.x - 24f, row.y + 17f, 20f, 24f);
            Rect minusRect = new Rect(plusRect.x - 23f, row.y + 17f, 20f, 24f);
            Rect sliderHit = new Rect(minusRect.x - 110f, row.y + 16f, 102f, 26f);

            string valStr = feat.ControlType == "integer"
                ? ((long)Math.Round(feat.CurrentValue)).ToString(CultureInfo.InvariantCulture)
                : feat.CurrentValue.ToString("0.##", CultureInfo.InvariantCulture);

            // Value readout above/left of slider
            Rect valRect = new Rect(sliderHit.x - 52f, row.y + 18f, 46f, 22f);
            DrawRect(valRect, BgCanvas);
            DrawBorder(valRect, feat.HasAppliedValue ? BorderActive : BorderSubtle);
            DrawStyledText(valRect, valStr, _styleChipText, feat.HasAppliedValue ? AccentEmerald : TextPrimary);

            // Custom Flat Slider Track
            float norm = (float)((feat.CurrentValue - feat.MinValue) / Math.Max(0.0001, feat.MaxValue - feat.MinValue));
            norm = Mathf.Clamp01(norm);
            Rect trackRect = new Rect(sliderHit.x, sliderHit.y + 10f, sliderHit.width, 6f);
            DrawRect(trackRect, BgSliderTrack);
            DrawRect(new Rect(trackRect.x, trackRect.y, trackRect.width * norm, trackRect.height), AccentEmerald);
            float thumbX = Mathf.Clamp(trackRect.x + trackRect.width * norm - 5f, trackRect.x, trackRect.xMax - 10f);
            DrawRect(new Rect(thumbX, sliderHit.y + 6f, 10f, 14f), TextPrimary);

            Event ev = Event.current;
            if (ev != null)
            {
                bool sliderHitTest = sliderHit.Contains(ev.mousePosition);
                if (ev.type == EventType.MouseDown && ev.button == 0 && sliderHitTest)
                {
                    _activeSliderIndex = idx;
                    UpdateSliderFromMouse(feat, trackRect, ev.mousePosition.x, false);
                    ev.Use();
                }
                else if (ev.type == EventType.MouseDrag && _activeSliderIndex == idx)
                {
                    UpdateSliderFromMouse(feat, trackRect, ev.mousePosition.x, false);
                    ev.Use();
                }
            }

            if (DrawFlatButton(minusRect, "-", BgCard, BgCardHover, BorderSubtle, TextPrimary, _styleButtonFlat, out _))
            {
                ApplyNumeric(feat, feat.CurrentValue - feat.Step, true, false);
            }
            if (DrawFlatButton(plusRect, "+", BgCard, BgCardHover, BorderSubtle, TextPrimary, _styleButtonFlat, out _))
            {
                ApplyNumeric(feat, feat.CurrentValue + feat.Step, true, false);
            }
            if (DrawFlatButton(setRect, "SET", AccentEmeraldDark, AccentEmerald, AccentEmerald, TextPrimary, _styleButtonFlat, out _))
            {
                ApplyNumeric(feat, feat.CurrentValue, true, true);
            }
        }

        private void UpdateSliderFromMouse(StandaloneFeatureModel feat, Rect trackRect, float mouseX, bool persist)
        {
            float frac = Mathf.Clamp01((mouseX - trackRect.x) / Mathf.Max(1f, trackRect.width));
            double nextVal = feat.MinValue + frac * (feat.MaxValue - feat.MinValue);
            if (feat.ControlType == "integer") nextVal = Math.Round(nextVal);
            feat.CurrentValue = Clamp(nextVal, feat.MinValue, feat.MaxValue);

            long nowMs = Clock.ElapsedMilliseconds;
            if (nowMs - _lastSliderRpcMs >= 65)
            {
                _lastSliderRpcMs = nowMs;
                ApplyNumeric(feat, feat.CurrentValue, persist, false);
            }
        }
#endif

        private static bool TryCheckOk(string replyJson, out string error)
        {
            error = null;
            if (string.IsNullOrEmpty(replyJson)) return true;
            var map = MiniJson.Deserialize(replyJson) as Dictionary<string, object>;
            if (map == null) return true;
            if (map.TryGetValue("ok", out object okObj) && okObj is bool b && !b)
            {
                error = GetStr(map, "error") ?? "unknown bridge error";
                return false;
            }
            return true;
        }

        private static string SanitizeConfigSection(string id)
        {
            if (string.IsNullOrEmpty(id)) return "Feature";
            var sb = new StringBuilder(id.Length);
            foreach (char c in id)
            {
                if (char.IsLetterOrDigit(c) || c == '.' || c == '-' || c == '_') sb.Append(c);
                else sb.Append('_');
            }
            return sb.ToString();
        }

        private static double Clamp(double val, double min, double max)
        {
            if (val < min) return min;
            if (val > max) return max;
            return val;
        }

        private static string GetStr(Dictionary<string, object> d, string key)
        {
            if (d == null || !d.TryGetValue(key, out object v) || v == null) return null;
            return v as string ?? Convert.ToString(v, CultureInfo.InvariantCulture);
        }

        private static bool GetBool(Dictionary<string, object> d, string key, bool fallback)
        {
            if (d == null || !d.TryGetValue(key, out object v) || v == null) return fallback;
            if (v is bool b) return b;
            return bool.TryParse(Convert.ToString(v, CultureInfo.InvariantCulture), out bool parsed) ? parsed : fallback;
        }

        private static double GetDouble(Dictionary<string, object> d, string key, double fallback)
        {
            return d != null && d.TryGetValue(key, out object v) ? ToDouble(v, fallback) : fallback;
        }

        private static double ToDouble(object v, double fallback)
        {
            if (v == null) return fallback;
            if (v is double d) return d;
            if (v is float f) return f;
            if (v is long l) return l;
            if (v is int i) return i;
            return double.TryParse(Convert.ToString(v, CultureInfo.InvariantCulture), NumberStyles.Float, CultureInfo.InvariantCulture, out double parsed)
                ? parsed
                : fallback;
        }
    }

#if IL2CPP
    [BepInPlugin("__NEKOD_PLUGIN_GUID__", "__NEKOD_PLUGIN_NAME__", "__NEKOD_PLUGIN_VERSION__")]
    public sealed class NekodStandalonePlugin : BasePlugin
    {
        public override void Load()
        {
            NekodStandaloneBehaviour.Bootstrap(Config, msg => Log.LogInfo(msg));

            ClassInjector.RegisterTypeInIl2Cpp<NekodStandaloneBehaviour>();
            var host = new GameObject("__NEKOD_GAMEOBJECT_NAME__");
            UnityEngine.Object.DontDestroyOnLoad(host);
            host.hideFlags = HideFlags.HideAndDontSave;
            host.AddComponent<NekodStandaloneBehaviour>();
        }
    }
#else
    [BepInPlugin("__NEKOD_PLUGIN_GUID__", "__NEKOD_PLUGIN_NAME__", "__NEKOD_PLUGIN_VERSION__")]
    public sealed class NekodStandalonePlugin : BaseUnityPlugin
    {
        private void Awake()
        {
            NekodStandaloneBehaviour.Bootstrap(Config, msg => Logger.LogInfo(msg));

            var host = new GameObject("__NEKOD_GAMEOBJECT_NAME__");
            DontDestroyOnLoad(host);
            host.hideFlags = HideFlags.HideAndDontSave;
            host.AddComponent<NekodStandaloneBehaviour>();
        }
    }
#endif
}
