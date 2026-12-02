import { useState } from "react";
import type { I18nStrings } from "../i18n";
import type { ConfigPreview, SmartTomcatConfig } from "../types";

interface Props {
  t: I18nStrings;
  config: SmartTomcatConfig | null;
  preview: ConfigPreview | null;
  busy: boolean;
  onRefreshPreview: (configId: string) => Promise<void>;
  onCleanCache: (configId: string) => Promise<void>;
  onOpenConfigFile: (configId: string, target: "server.xml" | "context.xml") => Promise<void>;
  onCopyText: (text: string) => Promise<void>;
}

export function PreviewTab({
  t,
  config,
  preview,
  busy,
  onRefreshPreview,
  onCleanCache,
  onOpenConfigFile,
  onCopyText,
}: Props) {
  const [filter, setFilter] = useState("");
  const [xmlView, setXmlView] = useState<"context" | "server">("context");

  if (!config) {
    return <div className="empty-state">{t.previewTab.noConfig}</div>;
  }

  const q = filter.trim().toLowerCase();
  const classesDirs = (preview?.classesDirs ?? []).filter((x) => !q || x.toLowerCase().includes(q));
  const jarFiles = (preview?.jarFiles ?? []).filter((x) => !q || x.toLowerCase().includes(q));
  const missing = preview?.missingArtifacts ?? [];
  const activeXml =
    xmlView === "server" ? (preview?.serverXml ?? "") : (preview?.contextXml ?? "");

  return (
    <div className="tab-stack">
      <div className="action-bar">
        <button
          className="btn primary"
          onClick={() => void onRefreshPreview(config.id)}
          disabled={busy}
        >
          ↻ {t.previewTab.refreshPreview}
        </button>
        <button
          className="btn"
          onClick={() => void onOpenConfigFile(config.id, "server.xml")}
          disabled={busy}
        >
          ✎ {t.previewTab.openServerXml}
        </button>
        <button
          className="btn"
          onClick={() => void onOpenConfigFile(config.id, "context.xml")}
          disabled={busy}
        >
          ✎ {t.previewTab.openContextXml}
        </button>
        <button
          className="btn"
          onClick={() => void onCleanCache(config.id)}
          disabled={busy}
        >
          🧹 {t.previewTab.cleanCache}
        </button>
        {activeXml ? (
          <button
            className="btn"
            onClick={() => void onCopyText(activeXml)}
            disabled={busy}
          >
            {t.previewTab.copyActive}
          </button>
        ) : null}
      </div>

      {preview ? (
        <>
          <div className="card">
            <div className="field-label" style={{ marginBottom: 6 }}>
              <div className="chip-row">
                <button
                  type="button"
                  className={`btn sm ${xmlView === "context" ? "primary" : ""}`}
                  onClick={() => setXmlView("context")}
                >
                  {t.previewTab.contextXmlTab} ({preview.contextFileName})
                </button>
                <button
                  type="button"
                  className={`btn sm ${xmlView === "server" ? "primary" : ""}`}
                  onClick={() => setXmlView("server")}
                >
                  {t.previewTab.serverXmlTab}
                </button>
              </div>
              <span className="topbar-sub path-wrap">{preview.catalinaBase}</span>
            </div>
            <pre className="code-box">
              {activeXml ||
                (xmlView === "server" ? t.previewTab.serverXmlEmptyHint : "")}
            </pre>
          </div>

          <div className="card">
            <div className="field-label" style={{ marginBottom: 6 }}>
              {t.previewTab.serverPortsTitle}
            </div>
            <pre className="code-box">{preview.portsSummary}</pre>
          </div>

          <div className="card">
            <div className="input-row" style={{ marginBottom: 8 }}>
              <input
                type="text"
                placeholder={t.previewTab.filterPlaceholder}
                value={filter}
                onChange={(e) => setFilter(e.target.value)}
              />
            </div>

            <div className="field-label" style={{ marginBottom: 4 }}>
              {t.previewTab.classesTitle} ({classesDirs.length})
            </div>
            <pre className="code-box" style={{ marginBottom: 10 }}>
              {classesDirs.length ? classesDirs.join("\n") : "(empty)"}
            </pre>

            <div className="field-label" style={{ marginBottom: 4 }}>
              {t.previewTab.jarsTitle} ({jarFiles.length})
            </div>
            <pre className="code-box">
              {jarFiles.length ? jarFiles.join("\n") : "(empty)"}
            </pre>

            {missing.length > 0 ? (
              <>
                <div className="field-label" style={{ marginTop: 10, marginBottom: 4 }}>
                  <span className="badge warn">
                    {t.previewTab.missingTitle} ({missing.length})
                  </span>
                </div>
                <pre className="code-box">{missing.join("\n")}</pre>
              </>
            ) : null}
          </div>
        </>
      ) : null}
    </div>
  );
}
