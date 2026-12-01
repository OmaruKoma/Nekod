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
        public double CurrentValue;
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
        private static ConfigEntry<string> _menuKeyEntry;
        private static ConfigEntry<bool> _showBannerEntry;
        private static ConfigEntry<bool> _autoApplyEntry;
        private static ConfigEntry<bool> _keepRunningEntry;

        private static ParsedKeyCombo _menuKeyCombo;
        private static string _lastMenuKeySpec;
        private static bool _wasMenuKeyDown;
        private static readonly bool[] _prevFeatureKeyDown = new bool[256];

        private static bool _initialized;
        private static bool _menuOpen;
        private static bool _cleanedUp;
        private static int _processExitHooked;
        private static string _statusBanner = "Ready · Press [Insert] for menu";
        private static long _bootElapsedMs;
        private static readonly Stopwatch Clock = Stopwatch.StartNew();

#if HAS_IMGUI
        private const float PanelWidth = 420f;
        private const float HeaderHeight = 38f;
        private const float FooterHeight = 36f;
        private const float PanelMaxHeight = 560f;
        private float _winX = 36f;
        private float _winY = 36f;
        private bool _dragging;
        private float _dragOffX;
        private float _dragOffY;
        private Vector2 _scrollPos;
        private Texture2D _solidTex;
        private bool _texTried;
        private long _lastSliderRpcMs;

        private static readonly Color BgHeader = new Color(0.043f, 0.106f, 0.086f, 0.96f);   // #0B1B16
        private static readonly Color BgCanvas = new Color(0.043f, 0.055f, 0.051f, 0.95f);   // #0B0E0D
        private static readonly Color BgCard = new Color(0.067f, 0.082f, 0.078f, 0.96f);     // #111514
        private static readonly Color BorderSubtle = new Color(1f, 1f, 1f, 0.10f);
        private static readonly Color AccentEmerald = new Color(0.220f, 0.718f, 0.533f, 1f); // #38B788
        private static readonly Color TextPrimary = new Color(0.92f, 0.96f, 0.94f, 1f);
        private static readonly Color TextMuted = new Color(0.490f, 0.549f, 0.525f, 1f);    // #7D8C86
        private static readonly Color TextError = new Color(0.95f, 0.42f, 0.42f, 1f);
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
            _showBannerEntry = config.Bind("General", "ShowBootBanner", true, "Show a brief corner banner on startup.");
            _autoApplyEntry = config.Bind("General", "AutoApplySavedToggles", false, "Automatically enable toggles saved as true in config on startup.");
            _keepRunningEntry = config.Bind("General", "KeepRunningInBackground", true, "Keep Unity running in background.");

            RefreshMenuKey();
            EnsureBackgroundRun();

            string harmonyId = "org.nekod.standalone." + ModGuid + "." + Process.GetCurrentProcess().Id;
            Server = new BridgeServer(0, "", LogFn, harmonyId);
            Server.StartStandalone();

            LoadPlanFromEmbeddedResource(config);

            if (System.Threading.Interlocked.Exchange(ref _processExitHooked, 1) == 0)
            {
                AppDomain.CurrentDomain.ProcessExit += (_, _) => ShutdownAll();
            }

            _bootElapsedMs = Clock.ElapsedMilliseconds;
            _statusBanner = $"{ModName} v{ModVersion} ready ({Features.Count} features)";
            LogFn($"[NekodStandalone] Loaded '{ModName}' ({ModGuid} v{ModVersion}), {Features.Count} features, MenuKey={_menuKeyEntry.Value}");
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

        private static void LoadPlanFromEmbeddedResource(ConfigFile config)
        {
            Features.Clear();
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

            for (int i = 0; i < rawFeatures.Count; i++)
            {
                var fd = rawFeatures[i] as Dictionary<string, object>;
                if (fd == null) continue;

                var feat = new StandaloneFeatureModel
                {
                    Id = GetStr(fd, "id") ?? ("feature_" + i),
                    Name = GetStr(fd, "name") ?? GetStr(fd, "id") ?? ("Feature " + (i + 1)),
                    Description = GetStr(fd, "description") ?? "",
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
                        ToggleFeature(feat, true);
                    }
                }
                else if (feat.ControlType == "integer" || feat.ControlType == "float")
                {
                    feat.ValueConfig = config.Bind(section, "Value", feat.DefaultValue, feat.Description);
                    feat.CurrentValue = Clamp(feat.ValueConfig.Value, feat.MinValue, feat.MaxValue);
                }

                Features.Add(feat);
            }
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

        private static void ToggleFeature(StandaloneFeatureModel feat, bool enable)
        {
            if (feat == null) return;
            List<RpcCallSpec> batch = enable ? feat.EnableCalls : feat.DisableCalls;
            if (ExecuteRpcBatch(batch, out string err))
            {
                feat.Active = enable;
                feat.LastError = null;
                if (feat.EnabledConfig != null) feat.EnabledConfig.Value = enable;
                _statusBanner = $"{feat.Name}: {(enable ? "ON" : "OFF")}";
            }
            else
            {
                feat.LastError = err;
                _statusBanner = $"{feat.Name} error: {err}";
                LogFn("[NekodStandalone] " + _statusBanner);
            }
        }

        private static void TriggerAction(StandaloneFeatureModel feat)
        {
            if (feat == null) return;
            if (ExecuteRpcBatch(feat.ActionCalls, out string err))
            {
                feat.LastError = null;
                _statusBanner = $"{feat.Name}: executed";
            }
            else
            {
                feat.LastError = err;
                _statusBanner = $"{feat.Name} error: {err}";
                LogFn("[NekodStandalone] " + _statusBanner);
            }
        }

        private static void ApplyNumeric(StandaloneFeatureModel feat, double rawVal, bool persistConfig)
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
                    return;
                }
            }

            feat.LastError = null;
            _statusBanner = feat.ControlType == "integer"
                ? $"{feat.Name} = {(long)Math.Round(clamped)}"
                : $"{feat.Name} = {clamped.ToString("0.##", CultureInfo.InvariantCulture)}";
        }

        private static void ShutdownAll()
        {
            if (_cleanedUp) return;
            _cleanedUp = true;

            if (Server != null)
            {
                for (int i = 0; i < Features.Count; i++)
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
                _menuOpen = !_menuOpen;
            }
            _wasMenuKeyDown = menuDown;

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
                    if (feat.ControlType == "toggle") ToggleFeature(feat, !feat.Active);
                    else if (feat.ControlType == "action") TriggerAction(feat);
                    else if (feat.ControlType == "integer" || feat.ControlType == "float") ApplyNumeric(feat, feat.CurrentValue, true);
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
        private Texture2D EnsureSolidTexture()
        {
            if (_solidTex != null || _texTried) return _solidTex;
            _texTried = true;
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

        private void DrawRect(Rect rect, Color col)
        {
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

        private void OnGUI()
        {
            bool showBootBanner = !_menuOpen && _showBannerEntry != null && _showBannerEntry.Value &&
                                  (Clock.ElapsedMilliseconds - _bootElapsedMs) < 8500;
            if (showBootBanner)
            {
                float bw = 340f;
                float bh = 28f;
                Rect br = new Rect(Screen.width - bw - 16f, 16f, bw, bh);
                DrawRect(br, BgHeader);
                DrawBorder(br, AccentEmerald);
                Color prev = GUI.contentColor;
                GUI.contentColor = TextPrimary;
                GUI.Label(new Rect(br.x + 10f, br.y + 4f, br.width - 20f, 20f),
                    $"{ModName} · Press [{(_menuKeyEntry != null ? _menuKeyEntry.Value : "Insert")}]");
                GUI.contentColor = prev;
            }

            if (!_menuOpen) return;

            float contentHeight = 14f + Features.Count * 54f;
            float viewHeight = Mathf.Min(contentHeight, PanelMaxHeight - HeaderHeight - FooterHeight);
            if (viewHeight < 120f) viewHeight = 120f;
            float totalHeight = HeaderHeight + viewHeight + FooterHeight;

            _winX = Mathf.Clamp(_winX, 8f, Mathf.Max(8f, Screen.width - PanelWidth - 8f));
            _winY = Mathf.Clamp(_winY, 8f, Mathf.Max(8f, Screen.height - totalHeight - 8f));

            Rect panelRect = new Rect(_winX, _winY, PanelWidth, totalHeight);
            Rect headerRect = new Rect(_winX, _winY, PanelWidth, HeaderHeight);

            Event ev = Event.current;
            if (ev != null)
            {
                if (ev.type == EventType.MouseDown && ev.button == 0 && headerRect.Contains(ev.mousePosition))
                {
                    _dragging = true;
                    _dragOffX = ev.mousePosition.x - _winX;
                    _dragOffY = ev.mousePosition.y - _winY;
                    ev.Use();
                }
                else if (ev.type == EventType.MouseDrag && _dragging)
                {
                    _winX = Mathf.Clamp(ev.mousePosition.x - _dragOffX, 8f, Mathf.Max(8f, Screen.width - PanelWidth - 8f));
                    _winY = Mathf.Clamp(ev.mousePosition.y - _dragOffY, 8f, Mathf.Max(8f, Screen.height - totalHeight - 8f));
                    ev.Use();
                }
                else if (ev.type == EventType.MouseUp && _dragging)
                {
                    _dragging = false;
                }
            }

            panelRect = new Rect(_winX, _winY, PanelWidth, totalHeight);
            headerRect = new Rect(_winX, _winY, PanelWidth, HeaderHeight);
            Rect bodyRect = new Rect(_winX, _winY + HeaderHeight, PanelWidth, viewHeight);
            Rect footerRect = new Rect(_winX, _winY + HeaderHeight + viewHeight, PanelWidth, FooterHeight);

            DrawRect(panelRect, BgCanvas);
            DrawRect(headerRect, BgHeader);
            DrawBorder(panelRect, BorderSubtle);
            DrawRect(new Rect(headerRect.x, headerRect.yMax - 1f, headerRect.width, 1f), AccentEmerald);

            Color prevContent = GUI.contentColor;
            Color prevBg = GUI.backgroundColor;

            GUI.contentColor = TextPrimary;
            GUI.Label(new Rect(headerRect.x + 12f, headerRect.y + 8f, headerRect.width - 62f, 22f),
                $"{ModName}  v{ModVersion}");

            GUI.backgroundColor = BgCard;
            GUI.contentColor = TextMuted;
            if (GUI.Button(new Rect(headerRect.xMax - 44f, headerRect.y + 7f, 34f, 24f), "X"))
            {
                _menuOpen = false;
            }

            Rect scrollViewRect = new Rect(bodyRect.x + 8f, bodyRect.y + 6f, bodyRect.width - 16f, bodyRect.height - 12f);
            Rect scrollContentRect = new Rect(0f, 0f, scrollViewRect.width - 18f, Mathf.Max(scrollViewRect.height, contentHeight));
            _scrollPos = GUI.BeginScrollView(scrollViewRect, _scrollPos, scrollContentRect);

            float y = 4f;
            for (int i = 0; i < Features.Count; i++)
            {
                StandaloneFeatureModel feat = Features[i];
                Rect row = new Rect(0f, y, scrollContentRect.width, 48f);
                DrawRect(row, BgCard);
                DrawBorder(row, feat.Active ? AccentEmerald : BorderSubtle);

                string label = string.IsNullOrEmpty(feat.LastHotkeySpec)
                    ? feat.Name
                    : $"{feat.Name} [{feat.LastHotkeySpec}]";
                GUI.contentColor = TextPrimary;
                GUI.Label(new Rect(row.x + 10f, row.y + 5f, row.width - 140f, 20f), label);

                GUI.contentColor = !string.IsNullOrEmpty(feat.LastError) ? TextError : TextMuted;
                string sub = !string.IsNullOrEmpty(feat.LastError) ? feat.LastError : feat.Description;
                if (sub.Length > 54) sub = sub.Substring(0, 51) + "...";
                GUI.Label(new Rect(row.x + 10f, row.y + 24f, row.width - 140f, 18f), sub);

                if (feat.ControlType == "toggle")
                {
                    GUI.backgroundColor = feat.Active ? AccentEmerald : BgCanvas;
                    GUI.contentColor = TextPrimary;
                    if (GUI.Button(new Rect(row.xMax - 82f, row.y + 10f, 72f, 28f), feat.Active ? "ON" : "OFF"))
                    {
                        ToggleFeature(feat, !feat.Active);
                    }
                }
                else if (feat.ControlType == "action")
                {
                    GUI.backgroundColor = AccentEmerald;
                    GUI.contentColor = TextPrimary;
                    if (GUI.Button(new Rect(row.xMax - 82f, row.y + 10f, 72f, 28f), "RUN"))
                    {
                        TriggerAction(feat);
                    }
                }
                else
                {
                    GUI.contentColor = AccentEmerald;
                    string valText = feat.ControlType == "integer"
                        ? ((long)Math.Round(feat.CurrentValue)).ToString(CultureInfo.InvariantCulture)
                        : feat.CurrentValue.ToString("0.##", CultureInfo.InvariantCulture);
                    GUI.Label(new Rect(row.xMax - 134f, row.y + 4f, 52f, 18f), valText);

                    float nextVal = GUI.HorizontalSlider(
                        new Rect(row.xMax - 134f, row.y + 25f, 84f, 16f),
                        (float)feat.CurrentValue,
                        (float)feat.MinValue,
                        (float)feat.MaxValue);
                    if (Mathf.Abs(nextVal - (float)feat.CurrentValue) >= 0.001f)
                    {
                        long nowMs = Clock.ElapsedMilliseconds;
                        feat.CurrentValue = Clamp(nextVal, feat.MinValue, feat.MaxValue);
                        if (nowMs - _lastSliderRpcMs >= 75)
                        {
                            _lastSliderRpcMs = nowMs;
                            ApplyNumeric(feat, feat.CurrentValue, false);
                        }
                    }

                    GUI.backgroundColor = BgCanvas;
                    GUI.contentColor = TextPrimary;
                    if (GUI.Button(new Rect(row.xMax - 46f, row.y + 11f, 38f, 26f), "SET"))
                    {
                        ApplyNumeric(feat, feat.CurrentValue, true);
                    }
                }

                y += 54f;
            }

            GUI.EndScrollView();

            DrawRect(new Rect(footerRect.x, footerRect.y, footerRect.width, 1f), BorderSubtle);
            GUI.contentColor = TextMuted;
            GUI.Label(new Rect(footerRect.x + 12f, footerRect.y + 8f, footerRect.width - 132f, 20f), _statusBanner);
            GUI.contentColor = AccentEmerald;
            GUI.Label(new Rect(footerRect.xMax - 116f, footerRect.y + 8f, 106f, 20f), "Built with Nekod");

            GUI.contentColor = prevContent;
            GUI.backgroundColor = prevBg;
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
