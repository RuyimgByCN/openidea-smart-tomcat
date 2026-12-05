import { Suspense, lazy, useEffect, useState } from "react";
import { applyHostTheme, bridge } from "./bridge";
import { ConfigEditor } from "./components/ConfigEditor";
import { ProjectSwitcher } from "./components/ProjectSwitcher";
import { detectUiLocale, getMessages } from "./i18n";
import {
  EMPTY_SNAPSHOT,
  type ConfigPreview,
  type LogsResult,
  type SmartTomcatConfig,
  type TabKey,
  type UiSnapshot,
} from "./types";

const LogsTab = lazy(() => import("./components/LogsTab").then((m) => ({ default: m.LogsTab })));
const PreviewTab = lazy(() =>
  import("./components/PreviewTab").then((m) => ({ default: m.PreviewTab })),
);
const ServersTab = lazy(() =>
  import("./components/ServersTab").then((m) => ({ default: m.ServersTab })),
);

function parseTab(raw?: string): TabKey {
  if (raw === "servers" || raw === "preview" || raw === "logs") {
    return raw;
  }
  return "config";
}

export function App() {
  const [snapshot, setSnapshot] = useState<UiSnapshot>(EMPTY_SNAPSHOT);
  const [locale, setLocale] = useState(() => detectUiLocale());
  const [tab, setTab] = useState<TabKey>("config");
  const [selectedConfigId, setSelectedConfigId] = useState<string>("");
  const [livePreviews, setLivePreviews] = useState<Record<string, ConfigPreview>>({});
  const [logsByConfig, setLogsByConfig] = useState<Record<string, LogsResult>>({});
  const [busy, setBusy] = useState(false);
  const [banner, setBanner] = useState<{ kind: "error" | "info"; text: string } | null>(null);

  const t = getMessages(locale);

  useEffect(() => {
    const hostApi = typeof window !== "undefined" ? window.openidea : undefined;
    applyHostTheme(hostApi?.theme);
    hostApi?.onThemeChange?.((theme) => applyHostTheme(theme));

    const off = bridge.onPush((msg) => {
      if (msg.op === "snapshot" || msg.op === "open-tab") {
        if (typeof msg.locale === "string") {
          setLocale(detectUiLocale(msg.locale));
        }
        if (msg.snapshot && typeof msg.snapshot === "object") {
          const next = msg.snapshot as UiSnapshot;
          setSnapshot(next);
          setSelectedConfigId((cur) =>
            next.configs.some((c) => c.id === cur) ? cur : (next.configs[0]?.id ?? ""),
          );
        }
        if (msg.op === "open-tab") {
          setTab(parseTab(typeof msg.tab === "string" ? msg.tab : undefined));
          const extra = msg.extra as Record<string, unknown> | undefined;
          if (extra && typeof extra.configId === "string") {
            setSelectedConfigId(extra.configId);
          }
        }
      }
    });

    void bridge
      .requestInit()
      .then((init) => {
        setLocale(detectUiLocale(init.locale));
        setSnapshot(init.snapshot);
        const firstId = init.snapshot.configs[0]?.id ?? "";
        const extraCfg = init.pending?.extra?.configId;
        setSelectedConfigId(typeof extraCfg === "string" ? extraCfg : firstId);
        if (init.pending?.tab) {
          setTab(parseTab(init.pending.tab));
        }
      })
      .catch((err: unknown) => {
        setBanner({
          kind: "error",
          text: err instanceof Error ? err.message : String(err),
        });
      });

    return () => {
      off();
    };
  }, []);

  const activeConfig =
    snapshot.configs.find((c) => c.id === selectedConfigId) ?? snapshot.configs[0] ?? null;
  const activePreview = activeConfig
    ? (livePreviews[activeConfig.id] ?? snapshot.previews[activeConfig.id] ?? null)
    : null;
  const activeLogs = activeConfig ? (logsByConfig[activeConfig.id] ?? null) : null;

  const runRpc = async <T,>(fn: () => Promise<T>): Promise<T | null> => {
    setBusy(true);
    setBanner(null);
    try {
      return await fn();
    } catch (err: unknown) {
      setBanner({
        kind: "error",
        text: err instanceof Error ? err.message : String(err),
      });
      return null;
    } finally {
      setBusy(false);
    }
  };

  const applySnapshot = (next: UiSnapshot) => {
    setSnapshot(next);
    setSelectedConfigId((cur) =>
      next.configs.some((c) => c.id === cur) ? cur : (next.configs[0]?.id ?? ""),
    );
  };

  const handleRefreshAll = async () => {
    const next = await runRpc(() => bridge.rpc<UiSnapshot>("refreshAll"));
    if (next) applySnapshot(next);
  };

  const handleRefreshJdks = async (modulePath?: string) => {
    const res = await runRpc(() =>
      bridge.rpc<{ snapshot: UiSnapshot }>(
        "detectJdks",
        modulePath ? { modulePath } : {},
      ),
    );
    if (res?.snapshot) applySnapshot(res.snapshot);
  };

  const handleCreateConfig = async () => {
    const res = await runRpc(() =>
      bridge.rpc<{ config: SmartTomcatConfig; snapshot: UiSnapshot }>("createConfig"),
    );
    if (res) {
      applySnapshot(res.snapshot);
      setSelectedConfigId(res.config.id);
    }
  };

  const handleImportIdeaConfigs = async () => {
    const res = await runRpc(() =>
      bridge.rpc<{ imported: number; snapshot: UiSnapshot }>("importIdeaConfigs"),
    );
    if (res) {
      applySnapshot(res.snapshot);
      setBanner({
        kind: "info",
        text: res.imported > 0 ? `${t.importedCount} ${res.imported}` : t.importedNone,
      });
    }
  };

  const handleSaveConfig = async (cfg: SmartTomcatConfig) => {
    const res = await runRpc(() =>
      bridge.rpc<{ config: SmartTomcatConfig; snapshot: UiSnapshot }>("saveConfig", {
        config: cfg,
      }),
    );
    if (res) {
      applySnapshot(res.snapshot);
      setSelectedConfigId(res.config.id);
      setBanner({ kind: "info", text: t.saved });
    }
  };

  const handleDuplicateConfig = async (configId: string) => {
    const res = await runRpc(() =>
      bridge.rpc<{ config: SmartTomcatConfig; snapshot: UiSnapshot }>("duplicateConfig", {
        configId,
      }),
    );
    if (res) {
      applySnapshot(res.snapshot);
      setSelectedConfigId(res.config.id);
    }
  };

  const handleDeleteConfig = async (configId: string) => {
    const next = await runRpc(() =>
      bridge.rpc<UiSnapshot>("deleteConfig", { configId }),
    );
    if (next) applySnapshot(next);
  };

  const handleRunConfig = async (configId: string, debug: boolean) => {
    const res = await runRpc(() =>
      bridge.rpc<{ operationId: string; snapshot: UiSnapshot }>("runConfig", {
        configId,
        debug,
      }),
    );
    if (res) applySnapshot(res.snapshot);
  };

  const handleStopConfig = async (configId: string) => {
    const next = await runRpc(() => bridge.rpc<UiSnapshot>("stopConfig", { configId }));
    if (next) applySnapshot(next);
  };

  const handleRestartConfig = async (configId: string) => {
    const res = await runRpc(() =>
      bridge.rpc<{ operationId: string; snapshot: UiSnapshot }>("restartConfig", { configId }),
    );
    if (res) applySnapshot(res.snapshot);
  };

  const handleBuildModule = async (configId: string) => {
    const res = await runRpc(() =>
      bridge.rpc<{ build: { ok: boolean; command: string } }>("buildModule", { configId }),
    );
    if (res) {
      setBanner({
        kind: "info",
        text: res.build.command ? `${t.buildSuccess} (${res.build.command})` : t.buildSuccess,
      });
    }
  };

  const handleOpenBrowser = async (configId: string) => {
    await runRpc(() => bridge.rpc("openBrowser", { configId }));
  };

  const handleBrowseDir = async (
    title: string,
    initial: string,
    relative: boolean,
  ): Promise<string | null> => {
    const res = await runRpc(() =>
      bridge.rpc<{ path: string | null }>("browseDirectory", { title, initial, relative }),
    );
    return res?.path ?? null;
  };

  const handleBrowseFile = async (
    title: string,
    extensions: string[],
    filterName: string,
    relative: boolean,
  ): Promise<string | null> => {
    const res = await runRpc(() =>
      bridge.rpc<{ path: string | null }>("browseFile", {
        title,
        extensions,
        filterName,
        relative,
      }),
    );
    return res?.path ?? null;
  };

  const handleOpenInRunConfigs = async (configId: string) => {
    await runRpc(() => bridge.rpc("openInRunConfigs", { configId }));
  };

  const handleDetectServers = async () => {
    const next = await runRpc(() => bridge.rpc<UiSnapshot>("detectServers"));
    if (next) applySnapshot(next);
  };

  const handleAddServer = async (path?: string) => {
    const res = await runRpc(() =>
      bridge.rpc<{ snapshot: UiSnapshot }>("addServer", path ? { path } : {}),
    );
    if (res) applySnapshot(res.snapshot);
  };

  const handleSetDefaultServer = async (serverId: string) => {
    const next = await runRpc(() =>
      bridge.rpc<UiSnapshot>("setDefaultServer", { serverId }),
    );
    if (next) applySnapshot(next);
  };

  const handleDeleteServer = async (serverId: string) => {
    const next = await runRpc(() =>
      bridge.rpc<UiSnapshot>("deleteServer", { serverId }),
    );
    if (next) applySnapshot(next);
  };

  const handleRefreshPreview = async (configId: string) => {
    const res = await runRpc(() =>
      bridge.rpc<{ preview: ConfigPreview; portsSummary: string }>("previewConfig", {
        configId,
      }),
    );
    if (res) {
      setLivePreviews((prev) => ({
        ...prev,
        [configId]: { ...res.preview, portsSummary: res.portsSummary },
      }));
    }
  };

  const handleOpenConfigFile = async (
    configId: string,
    target: "server.xml" | "context.xml",
  ) => {
    await runRpc(() => bridge.rpc("openConfigFile", { configId, target }));
  };

  const handleCleanCache = async (configId: string) => {
    const res = await runRpc(() => bridge.rpc("cleanCache", { configId }));
    if (res) {
      setLogsByConfig((prev) => {
        const next = { ...prev };
        delete next[configId];
        return next;
      });
      setBanner({ kind: "info", text: t.previewTab.cleanCache });
    }
  };

  const handleReadLogs = async (
    configId: string,
    file: string,
    tail: number,
    clear: boolean,
  ) => {
    const res = await runRpc(() =>
      bridge.rpc<{ logs: LogsResult }>("readLogs", { configId, file, tail, clear }),
    );
    if (res) {
      setLogsByConfig((prev) => ({ ...prev, [configId]: res.logs }));
    }
  };

  const handleCopyText = async (text: string) => {
    await runRpc(() => bridge.rpc("copyText", { text }));
  };

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="topbar-title">
          <span className="topbar-emblem" aria-hidden="true">
            🐱
          </span>
          <span className="topbar-name">{t.appTitle}</span>
          {snapshot.sessions.length > 0 ? (
            <span className="badge running">
              {snapshot.sessions.length} {t.switcher.runningCount}
            </span>
          ) : snapshot.projectName ? (
            <span className="topbar-sub" title={`${snapshot.projectName} · ${snapshot.buildTool}`}>
              {snapshot.projectName} · {snapshot.buildTool}
            </span>
          ) : null}
        </div>
        <button
          type="button"
          className="btn icon-btn"
          onClick={() => void handleRefreshAll()}
          disabled={busy}
          title={t.refresh}
          aria-label={t.refresh}
        >
          ↻
        </button>
      </header>

      <div className="workspace-body">
        <ProjectSwitcher
          t={t}
          configs={snapshot.configs}
          selectedId={selectedConfigId}
          sessions={snapshot.sessions}
          busy={busy}
          onSelectConfig={setSelectedConfigId}
          onCreateConfig={handleCreateConfig}
          onImportIdeaConfigs={handleImportIdeaConfigs}
          onRunConfig={handleRunConfig}
          onStopConfig={handleStopConfig}
        />

        <div className="main-pane">
          <nav className="tabs" role="tablist">
            {(["config", "servers", "preview", "logs"] as TabKey[]).map((key) => (
              <button
                key={key}
                type="button"
                role="tab"
                aria-selected={tab === key}
                className={`tab-btn ${tab === key ? "active" : ""}`}
                onClick={() => setTab(key)}
              >
                <span className="tab-btn-label">{t.tabs[key]}</span>
                {key === "servers" && snapshot.servers.length > 0 ? (
                  <span className="tab-count">{snapshot.servers.length}</span>
                ) : null}
              </button>
            ))}
          </nav>

          <main className="content">
            {banner ? (
              <div className={`banner ${banner.kind}`}>
                <span>{banner.text}</span>
                <button type="button" className="link-btn" onClick={() => setBanner(null)}>
                  ✕
                </button>
              </div>
            ) : null}

            {tab === "config" ? (
              <ConfigEditor
                t={t}
                configs={snapshot.configs}
                selectedId={selectedConfigId}
                servers={snapshot.servers}
                sessions={snapshot.sessions}
                detectedJdks={snapshot.detectedJdks ?? []}
                detectedWebapps={snapshot.detectedWebapps}
                modulePaths={snapshot.modulePaths}
                busy={busy}
                onCreateConfig={handleCreateConfig}
                onImportIdeaConfigs={handleImportIdeaConfigs}
                onSaveConfig={handleSaveConfig}
                onDuplicateConfig={handleDuplicateConfig}
                onDeleteConfig={handleDeleteConfig}
                onRunConfig={handleRunConfig}
                onStopConfig={handleStopConfig}
                onRestartConfig={handleRestartConfig}
                onBuildModule={handleBuildModule}
                onOpenBrowser={handleOpenBrowser}
                onBrowseDir={handleBrowseDir}
                onBrowseFile={handleBrowseFile}
                onOpenInRunConfigs={handleOpenInRunConfigs}
                onRefreshJdks={handleRefreshJdks}
                onGoToServers={() => setTab("servers")}
              />
            ) : null}

            {tab === "servers" ? (
              <Suspense fallback={null}>
                <ServersTab
                  t={t}
                  servers={snapshot.servers}
                  busy={busy}
                  onDetectServers={handleDetectServers}
                  onAddServer={handleAddServer}
                  onSetDefault={handleSetDefaultServer}
                  onDeleteServer={handleDeleteServer}
                />
              </Suspense>
            ) : null}

            {tab === "preview" ? (
              <Suspense fallback={null}>
                <PreviewTab
                  t={t}
                  config={activeConfig}
                  preview={activePreview}
                  busy={busy}
                  onRefreshPreview={handleRefreshPreview}
                  onCleanCache={handleCleanCache}
                  onOpenConfigFile={handleOpenConfigFile}
                  onCopyText={handleCopyText}
                />
              </Suspense>
            ) : null}

            {tab === "logs" ? (
              <Suspense fallback={null}>
                <LogsTab
                  t={t}
                  config={activeConfig}
                  logs={activeLogs}
                  busy={busy}
                  onReadLogs={handleReadLogs}
                  onCopyText={handleCopyText}
                />
              </Suspense>
            ) : null}
          </main>
        </div>
      </div>
    </div>
  );
}
