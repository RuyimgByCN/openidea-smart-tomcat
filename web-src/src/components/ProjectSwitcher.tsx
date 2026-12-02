import { useMemo, useState } from "react";
import type { I18nStrings } from "../i18n";
import type { RunningSession, SmartTomcatConfig } from "../types";

interface Props {
  t: I18nStrings;
  configs: SmartTomcatConfig[];
  selectedId: string;
  sessions: RunningSession[];
  busy: boolean;
  onSelectConfig: (id: string) => void;
  onCreateConfig: () => Promise<void>;
  onImportIdeaConfigs: () => Promise<void>;
  onRunConfig: (id: string, debug: boolean) => Promise<void>;
  onStopConfig: (id: string) => Promise<void>;
}

export function ProjectSwitcher({
  t,
  configs,
  selectedId,
  sessions,
  busy,
  onSelectConfig,
  onCreateConfig,
  onImportIdeaConfigs,
  onRunConfig,
  onStopConfig,
}: Props) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");

  const activeIndex = configs.findIndex((c) => c.id === selectedId);
  const active = activeIndex >= 0 ? configs[activeIndex] : (configs[0] ?? null);
  const activeSession = active ? sessions.find((s) => s.configId === active.id) : undefined;
  const activePort = active ? (active.sslEnabled ? active.sslPort : active.httpPort) : 0;

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return configs;
    return configs.filter(
      (c) =>
        c.name.toLowerCase().includes(q) ||
        c.contextPath.toLowerCase().includes(q) ||
        c.modulePath.toLowerCase().includes(q),
    );
  }, [configs, query]);

  return (
    <aside className="project-panel" aria-label={t.switcher.projectsLabel}>
      <div className="project-compact-bar">
        <button
          type="button"
          className="project-trigger"
          aria-expanded={open}
          title={open ? t.switcher.collapseProjects : t.switcher.expandProjects}
          onClick={() => setOpen((v) => !v)}
        >
          <span
            className={`status-dot ${
              activeSession ? (activeSession.debug ? "debug" : "running") : "stopped"
            }`}
          />
          <span className="project-trigger-name">
            {active ? active.name : t.switcher.selectConfig}
          </span>
          {active ? (
            <span className="project-trigger-meta">
              :{activePort}
              {active.contextPath}
            </span>
          ) : null}
          <span className="project-trigger-count">
            {configs.length > 0 ? `${activeIndex >= 0 ? activeIndex + 1 : 1}/${configs.length}` : "0"}
          </span>
          <span className="project-trigger-caret">{open ? "▴" : "▾"}</span>
        </button>

        <div className="project-bar-btns">
          <button
            type="button"
            className="btn icon-btn primary"
            title={t.newConfig}
            aria-label={t.newConfig}
            disabled={busy}
            onClick={() => void onCreateConfig()}
          >
            +
          </button>
          <button
            type="button"
            className="btn icon-btn"
            title={t.importIdea}
            aria-label={t.importIdea}
            disabled={busy}
            onClick={() => void onImportIdeaConfigs()}
          >
            ⇣
          </button>
        </div>
      </div>

      <div className="project-sidebar-head">
        <span className="project-sidebar-title">
          {t.switcher.projectsLabel} ({configs.length})
        </span>
        <div className="project-bar-btns">
          <button
            type="button"
            className="btn icon-btn primary"
            title={t.newConfig}
            aria-label={t.newConfig}
            disabled={busy}
            onClick={() => void onCreateConfig()}
          >
            +
          </button>
          <button
            type="button"
            className="btn icon-btn"
            title={t.importIdea}
            aria-label={t.importIdea}
            disabled={busy}
            onClick={() => void onImportIdeaConfigs()}
          >
            ⇣
          </button>
        </div>
      </div>

      <div className={`project-list-wrap ${open ? "open" : ""}`}>
        {configs.length >= 4 ? (
          <div className="project-search-wrap">
            <input
              type="text"
              className="project-search"
              placeholder={t.switcher.searchConfigs}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
          </div>
        ) : null}

        <div className="project-list">
          {configs.length === 0 ? (
            <div className="project-empty">{t.noConfigs}</div>
          ) : filtered.length === 0 ? (
            <div className="project-empty">{t.switcher.noMatchingConfigs}</div>
          ) : (
            filtered.map((cfg) => {
              const runState = sessions.find((s) => s.configId === cfg.id);
              const port = cfg.sslEnabled ? cfg.sslPort : cfg.httpPort;
              const isSelected = active?.id === cfg.id;
              return (
                <div
                  key={cfg.id}
                  className={`project-row ${isSelected ? "active" : ""}`}
                >
                  <button
                    type="button"
                    className="project-row-select"
                    title={`${cfg.name} (:${port}${cfg.contextPath})`}
                    onClick={() => {
                      onSelectConfig(cfg.id);
                      setOpen(false);
                    }}
                  >
                    <span
                      className={`status-dot ${
                        runState ? (runState.debug ? "debug" : "running") : "stopped"
                      }`}
                    />
                    <span className="project-row-text">
                      <span className="project-row-name">{cfg.name}</span>
                      <span className="project-row-sub">
                        :{port}
                        {cfg.contextPath}
                      </span>
                    </span>
                  </button>
                  {runState ? (
                    <button
                      type="button"
                      className="btn icon-btn sm danger"
                      title={t.stop}
                      aria-label={`${t.stop} ${cfg.name}`}
                      disabled={busy}
                      onClick={(e) => {
                        e.stopPropagation();
                        void onStopConfig(cfg.id);
                      }}
                    >
                      ■
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="btn icon-btn sm ok-ghost"
                      title={t.run}
                      aria-label={`${t.run} ${cfg.name}`}
                      disabled={busy}
                      onClick={(e) => {
                        e.stopPropagation();
                        void onRunConfig(cfg.id, false);
                      }}
                    >
                      ▶
                    </button>
                  )}
                </div>
              );
            })
          )}
        </div>
      </div>
    </aside>
  );
}
