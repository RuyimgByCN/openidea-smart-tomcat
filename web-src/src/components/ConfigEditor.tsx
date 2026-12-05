import { useState } from "react";
import { formatAppUrl, validateConfigForm } from "../bridge";
import type { I18nStrings } from "../i18n";
import type {
  DetectedJdk,
  DetectedWebapp,
  RunningSession,
  SmartTomcatConfig,
  TomcatServer,
} from "../types";
import { ConfigSections } from "./ConfigSections";

interface Props {
  t: I18nStrings;
  configs: SmartTomcatConfig[];
  selectedId: string;
  servers: TomcatServer[];
  sessions: RunningSession[];
  detectedJdks: DetectedJdk[];
  detectedWebapps: DetectedWebapp[];
  modulePaths: string[];
  busy: boolean;
  onCreateConfig: () => Promise<void>;
  onImportIdeaConfigs: () => Promise<void>;
  onSaveConfig: (cfg: SmartTomcatConfig) => Promise<void>;
  onDuplicateConfig: (id: string) => Promise<void>;
  onDeleteConfig: (id: string) => Promise<void>;
  onRunConfig: (id: string, debug: boolean) => Promise<void>;
  onStopConfig: (id: string) => Promise<void>;
  onRestartConfig: (id: string) => Promise<void>;
  onBuildModule: (id: string) => Promise<void>;
  onOpenBrowser: (id: string) => Promise<void>;
  onBrowseDir: (title: string, initial: string, relative: boolean) => Promise<string | null>;
  onBrowseFile?: (
    title: string,
    extensions: string[],
    filterName: string,
    relative: boolean,
  ) => Promise<string | null>;
  onOpenInRunConfigs?: (id: string) => Promise<void>;
  onRefreshJdks: (modulePath?: string) => Promise<void>;
  onGoToServers: () => void;
}

export function ConfigEditor({
  t,
  configs,
  selectedId,
  servers,
  sessions,
  detectedJdks,
  detectedWebapps,
  modulePaths,
  busy,
  onCreateConfig,
  onImportIdeaConfigs,
  onSaveConfig,
  onDuplicateConfig,
  onDeleteConfig,
  onRunConfig,
  onStopConfig,
  onRestartConfig,
  onBuildModule,
  onOpenBrowser,
  onBrowseDir,
  onBrowseFile,
  onOpenInRunConfigs,
  onRefreshJdks,
  onGoToServers,
}: Props) {
  const active = configs.find((c) => c.id === selectedId) ?? configs[0] ?? null;
  const [draft, setDraft] = useState<SmartTomcatConfig | null>(active);
  const [draftId, setDraftId] = useState<string>(active?.id ?? "");
  const [dirty, setDirty] = useState(false);
  const [validationError, setValidationError] = useState<string | null>(null);

  if (active && active.id !== draftId) {
    setDraft(active);
    setDraftId(active.id);
    setDirty(false);
    setValidationError(null);
  } else if (!active && draft !== null) {
    setDraft(null);
    setDraftId("");
    setDirty(false);
  }

  const update = (patch: Partial<SmartTomcatConfig>) => {
    if (!draft) return;
    setDraft({ ...draft, ...patch });
    setDirty(true);
    setValidationError(null);
  };

  const handleSave = async (): Promise<boolean> => {
    if (!draft) return false;
    const err = validateConfigForm(draft, servers);
    if (err) {
      setValidationError(err);
      return false;
    }
    await onSaveConfig(draft);
    setDirty(false);
    return true;
  };

  const handleRunOrDebug = async (debug: boolean) => {
    if (!draft) return;
    if (dirty) {
      const ok = await handleSave();
      if (!ok) return;
    }
    await onRunConfig(draft.id, debug);
  };

  const handleBuildOnly = async () => {
    if (!draft) return;
    if (dirty) {
      const ok = await handleSave();
      if (!ok) return;
    }
    await onBuildModule(draft.id);
  };

  if (!draft) {
    return (
      <div className="empty-state">
        <p>{t.noConfigs}</p>
        <div className="chip-row" style={{ justifyContent: "center" }}>
          <button
            type="button"
            className="btn primary"
            onClick={() => void onCreateConfig()}
            disabled={busy}
          >
            + {t.newConfig}
          </button>
          <button
            type="button"
            className="btn"
            onClick={() => void onImportIdeaConfigs()}
            disabled={busy}
          >
            ⇣ {t.importIdea}
          </button>
        </div>
      </div>
    );
  }

  const session = sessions.find((s) => s.configId === draft.id);

  return (
    <div className="config-editor">
      <div className="action-bar">
        <div className="action-group">
          <button
            type="button"
            className="btn ok sm"
            onClick={() => void handleRunOrDebug(false)}
            disabled={busy}
          >
            ▶ {t.run}
          </button>
          <button
            type="button"
            className="btn primary sm"
            onClick={() => void handleRunOrDebug(true)}
            disabled={busy}
          >
            🐞 {t.debug}
          </button>
          {session ? (
            <>
              <button
                type="button"
                className="btn icon-btn sm"
                title={t.restart}
                aria-label={t.restart}
                onClick={() => void onRestartConfig(draft.id)}
                disabled={busy}
              >
                ↻
              </button>
              <button
                type="button"
                className="btn icon-btn sm danger"
                title={t.stop}
                aria-label={t.stop}
                onClick={() => void onStopConfig(draft.id)}
                disabled={busy}
              >
                ■
              </button>
            </>
          ) : null}
        </div>

        <div className="action-group">
          <button
            type="button"
            className="btn icon-btn sm"
            onClick={() => void handleBuildOnly()}
            disabled={busy}
            title={t.buildModule}
            aria-label={t.buildModule}
          >
            ⚙
          </button>
          <button
            type="button"
            className="btn icon-btn sm"
            onClick={() => void onOpenBrowser(draft.id)}
            disabled={busy}
            title={`${t.openBrowser}: ${formatAppUrl(draft)}`}
            aria-label={t.openBrowser}
          >
            🌐
          </button>
          <button
            type="button"
            className={`btn sm ${dirty ? "primary" : ""}`}
            onClick={() => void handleSave()}
            disabled={busy}
          >
            {dirty ? `${t.save} *` : `✓ ${t.saved}`}
          </button>
          <button
            type="button"
            className="btn icon-btn sm"
            onClick={() => void onDuplicateConfig(draft.id)}
            disabled={busy}
            title={t.duplicate}
            aria-label={t.duplicate}
          >
            ⧉
          </button>
          {onOpenInRunConfigs ? (
            <button
              type="button"
              className="btn icon-btn sm"
              onClick={() => void onOpenInRunConfigs(draft.id)}
              disabled={busy}
              title={t.editInRunConfigs}
              aria-label={t.editInRunConfigs}
            >
              ↗
            </button>
          ) : null}
          <button
            type="button"
            className="btn icon-btn sm danger"
            onClick={() => void onDeleteConfig(draft.id)}
            disabled={busy}
            title={t.delete}
            aria-label={t.delete}
          >
            🗑
          </button>
        </div>
      </div>

      {validationError ? (
        <div className="banner error">
          <span>{validationError}</span>
        </div>
      ) : null}

      <ConfigSections
        t={t}
        draft={draft}
        servers={servers}
        detectedJdks={detectedJdks}
        detectedWebapps={detectedWebapps}
        modulePaths={modulePaths}
        busy={busy}
        onUpdate={update}
        onBrowseDir={onBrowseDir}
        onBrowseFile={onBrowseFile}
        onRefreshJdks={onRefreshJdks}
        onGoToServers={onGoToServers}
      />
    </div>
  );
}
