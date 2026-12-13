import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import HudOverlay from "./HudOverlay";
import { I18nProvider } from "./i18n";
import { loadStoredTheme } from "./types/ui";
import "./styles.css";

interface ErrorBoundaryState {
  error: Error | null;
}

class RootErrorBoundary extends React.Component<
  { children: React.ReactNode },
  ErrorBoundaryState
> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  render() {
    if (this.state.error) {
      return (
        <div
          style={{
            minHeight: "100vh",
            background: "#090A0D",
            color: "#F2F3F5",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            padding: 24,
            fontFamily: "system-ui, -apple-system, Segoe UI, sans-serif",
            gap: 12,
          }}
        >
          <div style={{ fontSize: 16, fontWeight: 600, color: "#38B788" }}>
            Nekod UI Render Error
          </div>
          <pre
            style={{
              maxWidth: 720,
              whiteSpace: "pre-wrap",
              wordBreak: "break-word",
              background: "#13151B",
              border: "1px solid rgba(255,255,255,0.08)",
              borderRadius: 12,
              padding: 16,
              fontSize: 12,
              color: "#E06C6C",
              margin: 0,
            }}
          >
            {this.state.error.message}
          </pre>
          <button
            type="button"
            onClick={() => window.location.reload()}
            style={{
              background: "#38B788",
              color: "#05130E",
              border: "none",
              borderRadius: 8,
              padding: "8px 16px",
              fontWeight: 600,
              cursor: "pointer",
            }}
          >
            Reload Nekod
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}

const isHudOverlay =
  new URLSearchParams(window.location.search).get("overlay") === "hud";

if (isHudOverlay) {
  document.documentElement.classList.add("hud-overlay-mode");
  document.body.classList.add("hud-overlay-mode");
} else {
  document.documentElement.dataset.theme = loadStoredTheme();
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <RootErrorBoundary>
      {isHudOverlay ? (
        <HudOverlay />
      ) : (
        <I18nProvider>
          <App />
        </I18nProvider>
      )}
    </RootErrorBoundary>
  </React.StrictMode>,
);
