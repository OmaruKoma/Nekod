import {
  ArrowLeft,
  FolderOpen,
  Moon,
  Play,
  Plus,
  Sun,
} from "lucide-react";
import type {
  CompanionBridgeCatalogEntry,
  CustomGamePathRecord,
  SecurityPolicyConfig,
} from "../api/nekod";
import { LOCALE_OPTIONS, useI18n } from "../i18n";
import { ENGINE_LABELS, type ThemeMode } from "../types/ui";

interface SettingsViewProps {
  hasSelectedGame: boolean;
  appVersion: string;
  theme: ThemeMode;
  policy: SecurityPolicyConfig;
  minimizeToTray: boolean;
  autoAttachEnabled: boolean;
  hudOverlayEnabled: boolean;
  soundEnabled: boolean;
  customPaths: CustomGamePathRecord[];
  customDir: string;
  customLabel: string;
  bridgeCatalog: CompanionBridgeCatalogEntry[];
  busyAction: string | null;
  onBackToWorkbench: () => void;
  onSetTheme: (theme: ThemeMode) => void;
  onTogglePolicy: (next: SecurityPolicyConfig) => void;
  onToggleMinimizeToTray: () => void;
  onToggleAutoAttach: () => void;
  onToggleHudOverlay: () => void;
  onToggleSound: () => void;
  onCustomDirChange: (v: string) => void;
  onCustomLabelChange: (v: string) => void;
  onPickCustomFolder: () => void;
  onPickCustomExe: () => void;
  onAddCustomPath: () => void;
  onRemoveCustomPath: (path: string) => void;
}

export function SettingsView({
  hasSelectedGame,
  appVersion,
  theme,
  policy,
  minimizeToTray,
  autoAttachEnabled,
  hudOverlayEnabled,
  soundEnabled,
  customPaths,
  customDir,
  customLabel,
  bridgeCatalog,
  busyAction,
  onBackToWorkbench,
  onSetTheme,
  onTogglePolicy,
  onToggleMinimizeToTray,
  onToggleAutoAttach,
  onToggleHudOverlay,
  onToggleSound,
  onCustomDirChange,
  onCustomLabelChange,
  onPickCustomFolder,
  onPickCustomExe,
  onAddCustomPath,
  onRemoveCustomPath,
}: SettingsViewProps) {
  const { locale, setLocale, m } = useI18n();

  return (
    <div className="page-scroll">
      <div className="page-inner stack" style={{ gap: 24 }}>
        <header className="page-header">
          <div className="page-header-main">
            {hasSelectedGame && (
              <div>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  style={{ marginLeft: -11 }}
                  onClick={onBackToWorkbench}
                >
                  <ArrowLeft size={14} strokeWidth={1.5} />
                  <span>{m.settings.backToWorkbench}</span>
                </button>
              </div>
            )}
            <h2 className="page-display-title">{m.settings.title}</h2>
          </div>
          <span className="muted mono">v{appVersion}</span>
        </header>

        {/* Appearance & Language */}
        <div className="surface-panel stack" style={{ gap: 0 }}>
          <div className="flat-row">
            <div className="stack" style={{ gap: 4 }}>
              <div className="section-title">{m.settings.themeSection}</div>
              <div className="muted">{m.settings.themeDesc}</div>
            </div>

            <div className="locale-selector" role="group" aria-label={m.settings.themeSection}>
              <button
                type="button"
                className={`locale-pill ${theme === "dark" ? "active" : ""}`}
                onClick={() => onSetTheme("dark")}
              >
                <Moon size={13} strokeWidth={1.5} aria-hidden="true" />
                <span>{m.settings.themeDark}</span>
              </button>
              <button
                type="button"
                className={`locale-pill ${theme === "light" ? "active" : ""}`}
                onClick={() => onSetTheme("light")}
              >
                <Sun size={13} strokeWidth={1.5} aria-hidden="true" />
                <span>{m.settings.themeLight}</span>
              </button>
            </div>
          </div>

          <div className="flat-row">
            <div className="stack" style={{ gap: 4 }}>
              <div className="section-title">{m.settings.languageSection}</div>
              <div className="muted">{m.settings.languageDesc}</div>
            </div>

            <div className="locale-selector" role="group" aria-label={m.settings.languageLabel}>
              {LOCALE_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  className={`locale-pill ${locale === opt.id ? "active" : ""}`}
                  onClick={() => setLocale(opt.id)}
                >
                  {opt.nativeLabel}
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Desktop Behavior */}
        <div className="surface-panel stack">
          <div className="section-title">{m.settings.desktopBehavior}</div>

          <label className="setting-toggle-row">
            <input
              type="checkbox"
              checked={minimizeToTray}
              onChange={onToggleMinimizeToTray}
            />
            <div>
              <div>{m.settings.minimizeToTrayTitle}</div>
              <div className="muted">{m.settings.minimizeToTrayDesc}</div>
            </div>
          </label>

          <label className="setting-toggle-row">
            <input
              type="checkbox"
              checked={autoAttachEnabled}
              onChange={onToggleAutoAttach}
            />
            <div>
              <div>{m.settings.autoAttachTitle}</div>
              <div className="muted">{m.settings.autoAttachDesc}</div>
            </div>
          </label>

          <label className="setting-toggle-row">
            <input
              type="checkbox"
              checked={hudOverlayEnabled}
              onChange={onToggleHudOverlay}
            />
            <div>
              <div>{m.settings.hudOverlayTitle}</div>
              <div className="muted">{m.settings.hudOverlayDesc}</div>
            </div>
          </label>

          <label className="setting-toggle-row">
            <input
              type="checkbox"
              checked={soundEnabled}
              onChange={onToggleSound}
            />
            <div>
              <div>{m.settings.soundTitle}</div>
              <div className="muted">{m.settings.soundDesc}</div>
            </div>
          </label>
        </div>

        {/* Security Policy */}
        <div className="surface-panel stack">
          <div className="section-title">{m.settings.securitySection}</div>

          <label className="setting-toggle-row">
            <input
              type="checkbox"
              checked={policy.allow_unverified_sources}
              onChange={(e) =>
                onTogglePolicy({
                  ...policy,
                  allow_unverified_sources: e.target.checked,
                })
              }
            />
            <div>
              <div>{m.settings.allowUnverifiedTitle}</div>
              <div className="muted">{m.settings.allowUnverifiedDesc}</div>
            </div>
          </label>

          <label className="setting-toggle-row">
            <input
              type="checkbox"
              checked={policy.allow_third_party_native_modules}
              onChange={(e) =>
                onTogglePolicy({
                  ...policy,
                  allow_third_party_native_modules: e.target.checked,
                })
              }
            />
            <div>
              <div>{m.settings.allowNativeTitle}</div>
              <div className="muted">{m.settings.allowNativeDesc}</div>
            </div>
          </label>
        </div>

        {/* Custom Game Folders */}
        <div className="surface-panel stack">
          <div className="section-title">{m.settings.customFoldersTitle}</div>
          <div className="row">
            <input
              className="text-input mono"
              style={{ flex: 1, minWidth: 220 }}
              placeholder={m.settings.pathPlaceholder}
              value={customDir}
              onChange={(e) => onCustomDirChange(e.target.value)}
            />
            <button
              type="button"
              className="btn btn-outline btn-sm"
              onClick={onPickCustomFolder}
            >
              <FolderOpen size={14} strokeWidth={1.5} />
              <span>{m.settings.chooseFolder}</span>
            </button>
            <button
              type="button"
              className="btn btn-outline btn-sm"
              onClick={onPickCustomExe}
            >
              <Play size={14} strokeWidth={1.5} />
              <span>{m.settings.chooseExe}</span>
            </button>
          </div>
          <div className="row">
            <input
              className="text-input"
              style={{ flex: 1 }}
              placeholder={m.settings.labelPlaceholder}
              value={customLabel}
              onChange={(e) => onCustomLabelChange(e.target.value)}
            />
            <button
              type="button"
              className="btn btn-primary"
              disabled={!customDir.trim() || busyAction === "add-game"}
              onClick={onAddCustomPath}
            >
              <Plus size={14} strokeWidth={1.5} />
              <span>{m.settings.addFolderBtn}</span>
            </button>
          </div>

          {customPaths.map((cp) => (
            <div key={cp.path} className="flat-row">
              <div>
                <div style={{ fontWeight: 600 }}>{cp.label ?? cp.path}</div>
                <div className="muted mono">{cp.path}</div>
              </div>
              <button
                type="button"
                className="btn btn-danger-outline btn-sm"
                onClick={() => onRemoveCustomPath(cp.path)}
              >
                {m.settings.removeBtn}
              </button>
            </div>
          ))}
        </div>

        {/* Builtin Companion Bridges Overview */}
        <div className="surface-panel stack">
          <div className="section-title">
            {m.settings.bridgesMatrixTitle(bridgeCatalog.length)}
          </div>
          {bridgeCatalog.map((b) => (
            <div key={b.id} className="flat-row">
              <div>
                <div className="row">
                  <span style={{ fontWeight: 600 }}>{b.display_name}</span>
                  <span className="mono muted">
                    {ENGINE_LABELS[b.engine]} · v{b.version}
                  </span>
                  <span
                    className={`tag ${b.ready_locally ? "official" : "unverified"}`}
                  >
                    {b.ready_locally ? "ready" : "missing"}
                  </span>
                </div>
                <div className="muted mono" style={{ marginTop: 2 }}>
                  {b.target_relative_path}
                </div>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
