import { useState } from "react";
import { formatAppUrl, validateConfigForm } from "../bridge";
import type { I18nStrings } from "../i18n";
import type {
  BeforeLaunchBuild,
  DetectedJdk,
  DetectedWebapp,
  RunningSession,
  SmartTomcatConfig,
  TomcatServer,
} from "../types";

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
  onRefreshJdks: () => Promise<void>;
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
  const envEntries = Object.entries(draft.envVars);
  const protocolsSummary = [
    draft.sslEnabled ? `HTTPS :${draft.sslPort}` : null,
    draft.ajpEnabled ? `AJP :${draft.ajpPort}` : null,
  ]
    .filter(Boolean)
    .join(" · ");
  const selectedJdk = draft.jreHome.trim()
    ? detectedJdks.find((j) => j.home === draft.jreHome.trim())
    : undefined;
  const projectDefaultJdk = detectedJdks.find((j) => j.isProjectDefault);
  const jvmSummary = [
    selectedJdk?.name ?? (draft.jreHome.trim() ? t.fields.jreCustomPrefix : null),
    draft.vmOptions.trim() ? "VM" : null,
    envEntries.length > 0 ? `${envEntries.length} env` : null,
  ]
    .filter(Boolean)
    .join(" · ");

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

      <details className="section-card" open>
        <summary className="section-summary">
          <span className="section-title">{t.sections.essentials}</span>
          <span className="section-meta path-wrap">
            :{draft.sslEnabled ? draft.sslPort : draft.httpPort}
            {draft.contextPath}
          </span>
        </summary>
        <div className="section-body">
          <div className="form-grid">
            <div className="field">
              <label className="field-label">{t.fields.name}</label>
              <input
                type="text"
                value={draft.name}
                onChange={(e) => update({ name: e.target.value })}
              />
            </div>

            <div className="field">
              <label className="field-label">
                <span>{t.fields.server}</span>
                <button type="button" className="link-btn" onClick={onGoToServers}>
                  {t.manageServers}
                </button>
              </label>
              <select
                value={draft.serverId}
                onChange={(e) => update({ serverId: e.target.value })}
              >
                <option value="">{t.fields.selectServer}</option>
                {servers.map((srv) => (
                  <option key={srv.id} value={srv.id}>
                    {srv.name} ({srv.version || srv.tomcatHome})
                  </option>
                ))}
              </select>
            </div>

            {detectedWebapps.length > 0 ? (
              <div className="field full">
                <label className="field-label">
                  <span>{t.fields.detectedWebapps}</span>
                  <span className="topbar-sub">{detectedWebapps.length}</span>
                </label>
                <select
                  value=""
                  onChange={(e) => {
                    const hit = detectedWebapps.find((w) => w.deploymentDir === e.target.value);
                    if (hit) {
                      update({
                        deploymentDir: hit.deploymentDir,
                        modulePath: hit.modulePath,
                        contextPath: hit.suggestedContextPath,
                      });
                    }
                  }}
                >
                  <option value="">{t.fields.selectDetectedWebapp}</option>
                  {detectedWebapps.map((w) => (
                    <option key={w.deploymentDir} value={w.deploymentDir}>
                      {w.moduleName} — {w.deploymentDir} ({w.suggestedContextPath})
                    </option>
                  ))}
                </select>
              </div>
            ) : null}

            <div className="field full">
              <label className="field-label">{t.fields.deploymentDir}</label>
              <div className="input-row">
                <input
                  type="text"
                  className="mono"
                  value={draft.deploymentDir}
                  onChange={(e) => update({ deploymentDir: e.target.value })}
                />
                <button
                  type="button"
                  className="btn sm"
                  onClick={async () => {
                    const p = await onBrowseDir(
                      t.fields.deploymentDir,
                      draft.projectRoot,
                      true,
                    );
                    if (p) update({ deploymentDir: p });
                  }}
                >
                  {t.browse}
                </button>
              </div>
            </div>

            <div className="field">
              <label className="field-label">{t.fields.modulePath}</label>
              <input
                type="text"
                className="mono"
                list="smart-tomcat-modules"
                value={draft.modulePath}
                onChange={(e) => update({ modulePath: e.target.value })}
              />
              <datalist id="smart-tomcat-modules">
                {modulePaths.map((m) => (
                  <option key={m} value={m} />
                ))}
              </datalist>
            </div>

            <div className="field">
              <label className="field-label">
                <span>{t.fields.contextPath}</span>
                <span className="topbar-sub path-wrap">{formatAppUrl(draft)}</span>
              </label>
              <input
                type="text"
                className="mono"
                value={draft.contextPath}
                onChange={(e) => update({ contextPath: e.target.value })}
                placeholder="/"
              />
            </div>

            <div className="field full">
              <div className="ports-grid">
                <div className="field">
                  <label className="field-label">{t.fields.httpPort}</label>
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={draft.httpPort}
                    onChange={(e) => update({ httpPort: Number(e.target.value) || 0 })}
                  />
                </div>
                <div className="field">
                  <label className="field-label">{t.fields.adminPort}</label>
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={draft.adminPort}
                    onChange={(e) => update({ adminPort: Number(e.target.value) || 0 })}
                  />
                </div>
              </div>
            </div>
          </div>
        </div>
      </details>

      <details className="section-card">
        <summary className="section-summary">
          <span className="section-title">{t.sections.protocols}</span>
          {protocolsSummary ? <span className="section-meta">{protocolsSummary}</span> : null}
        </summary>
        <div className="section-body">
          <div className="form-grid">
            <div className="field">
              <label className="field-label">
                <span>{t.fields.ajpPort}</span>
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={draft.ajpEnabled}
                    onChange={(e) => update({ ajpEnabled: e.target.checked })}
                  />
                  {t.fields.ajpEnabled}
                </label>
              </label>
              <input
                type="number"
                min={1}
                max={65535}
                disabled={!draft.ajpEnabled}
                value={draft.ajpPort}
                onChange={(e) => update({ ajpPort: Number(e.target.value) || 0 })}
              />
            </div>

            <div className="field">
              <label className="field-label">
                <span>{t.fields.sslPort}</span>
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={draft.sslEnabled}
                    onChange={(e) => update({ sslEnabled: e.target.checked })}
                  />
                  {t.fields.sslEnabled}
                </label>
              </label>
              <input
                type="number"
                min={1}
                max={65535}
                disabled={!draft.sslEnabled}
                value={draft.sslPort}
                onChange={(e) => update({ sslPort: Number(e.target.value) || 0 })}
              />
            </div>

            {draft.sslEnabled ? (
              <>
                <div className="field">
                  <label className="field-label">{t.fields.sslKeystorePath}</label>
                  <input
                    type="text"
                    className="mono"
                    value={draft.sslKeystorePath}
                    placeholder={t.fields.sslKeystorePlaceholder}
                    onChange={(e) => update({ sslKeystorePath: e.target.value })}
                  />
                </div>
                <div className="field">
                  <label className="field-label">{t.fields.sslKeystorePass}</label>
                  <input
                    type="text"
                    className="mono"
                    value={draft.sslKeystorePass}
                    placeholder="changeit"
                    onChange={(e) => update({ sslKeystorePass: e.target.value })}
                  />
                </div>
              </>
            ) : null}

            <div className="field">
              <label className="field-label">{t.fields.uriEncoding}</label>
              <input
                type="text"
                className="mono"
                value={draft.uriEncoding}
                onChange={(e) => update({ uriEncoding: e.target.value })}
              />
            </div>
          </div>
        </div>
      </details>

      <details className="section-card">
        <summary className="section-summary">
          <span className="section-title">{t.sections.jvmAndEnv}</span>
          {jvmSummary ? <span className="section-meta">{jvmSummary}</span> : null}
        </summary>
        <div className="section-body">
          <div className="form-grid" style={{ marginBottom: 10 }}>
            <div className="field">
              <label className="field-label">{t.fields.beforeLaunchBuild}</label>
              <select
                value={draft.beforeLaunchBuild}
                onChange={(e) =>
                  update({ beforeLaunchBuild: e.target.value as BeforeLaunchBuild })
                }
              >
                <option value="auto">{t.buildModes.auto}</option>
                <option value="none">{t.buildModes.none}</option>
                <option value="maven-compile">{t.buildModes["maven-compile"]}</option>
                <option value="gradle-classes">{t.buildModes["gradle-classes"]}</option>
              </select>
            </div>

            <div className="field full">
              <label className="field-label">
                <span>{t.fields.jreHome}</span>
                <button
                  type="button"
                  className="link-btn"
                  disabled={busy}
                  onClick={() => void onRefreshJdks()}
                >
                  {t.fields.jreRefresh}
                </button>
              </label>
              <select
                value={draft.jreHome}
                onChange={(e) => update({ jreHome: e.target.value })}
              >
                <option value="">
                  {projectDefaultJdk
                    ? `${t.fields.jreDefaultOption} (${t.fields.jreProjectTag}: ${projectDefaultJdk.name})`
                    : t.fields.jreDefaultOption}
                </option>
                {detectedJdks.map((jdk) => {
                  const tag = jdk.isProjectDefault
                    ? ` [${t.fields.jreProjectTag}]`
                    : jdk.source.startsWith("openidea")
                      ? ` [${t.fields.jreOpenIdeaTag}]`
                      : "";
                  return (
                    <option key={jdk.home} value={jdk.home}>
                      {jdk.name}
                      {tag} — {jdk.home}
                    </option>
                  );
                })}
                {draft.jreHome.trim() &&
                !detectedJdks.some((j) => j.home === draft.jreHome.trim()) ? (
                  <option value={draft.jreHome}>
                    {t.fields.jreCustomPrefix}: {draft.jreHome}
                  </option>
                ) : null}
              </select>
              <div className="input-row" style={{ marginTop: 6 }}>
                <input
                  type="text"
                  className="mono"
                  value={draft.jreHome}
                  placeholder={t.fields.jrePlaceholder}
                  title={t.fields.jreManualHint}
                  onChange={(e) => update({ jreHome: e.target.value })}
                />
                <button
                  type="button"
                  className="btn sm"
                  onClick={async () => {
                    const p = await onBrowseDir(t.fields.jreHome, draft.jreHome, false);
                    if (p) update({ jreHome: p });
                  }}
                >
                  {t.browse}
                </button>
              </div>
            </div>

            <div className="field full">
              <label className="field-label">{t.fields.vmOptions}</label>
              <textarea
                rows={2}
                className="mono"
                value={draft.vmOptions}
                onChange={(e) => update({ vmOptions: e.target.value })}
                placeholder="-Dfile.encoding=UTF-8 -Xmx1024m"
              />
            </div>
          </div>

          <div className="field-label" style={{ marginBottom: 6 }}>
            <span>{t.fields.envVars}</span>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.passParentEnvs}
                onChange={(e) => update({ passParentEnvs: e.target.checked })}
              />
              {t.fields.passParentEnvs}
            </label>
            <button
              type="button"
              className="btn sm"
              onClick={() => {
                let key = "NEW_VAR";
                let n = 2;
                while (key in draft.envVars) {
                  key = `NEW_VAR_${n++}`;
                }
                update({ envVars: { ...draft.envVars, [key]: "" } });
              }}
            >
              {t.fields.addEnv}
            </button>
          </div>
          <div className="kv-list">
            {envEntries.map(([k, v], idx) => (
              <div className="kv-row" key={idx}>
                <input
                  type="text"
                  className="mono"
                  value={k}
                  onChange={(e) => {
                    const next: Record<string, string> = {};
                    envEntries.forEach(([ek, ev], i) => {
                      next[i === idx ? e.target.value : ek] = ev;
                    });
                    update({ envVars: next });
                  }}
                />
                <input
                  type="text"
                  className="mono"
                  value={v}
                  onChange={(e) => {
                    update({ envVars: { ...draft.envVars, [k]: e.target.value } });
                  }}
                />
                <button
                  type="button"
                  className="btn sm danger"
                  onClick={() => {
                    const next = { ...draft.envVars };
                    delete next[k];
                    update({ envVars: next });
                  }}
                >
                  ✕
                </button>
              </div>
            ))}
          </div>
        </div>
      </details>

      <details className="section-card">
        <summary className="section-summary">
          <span className="section-title">{t.sections.advanced}</span>
          {draft.extraClasspath.length > 0 ? (
            <span className="section-meta">{draft.extraClasspath.length} cp</span>
          ) : null}
        </summary>
        <div className="section-body">
          <div className="form-grid" style={{ marginBottom: 10 }}>
            <div className="field full">
              <label className="field-label">{t.fields.catalinaBase}</label>
              <div className="input-row">
                <input
                  type="text"
                  className="mono"
                  value={draft.catalinaBase}
                  placeholder={t.fields.catalinaBasePlaceholder}
                  onChange={(e) => update({ catalinaBase: e.target.value })}
                />
                <button
                  type="button"
                  className="btn sm"
                  onClick={async () => {
                    const p = await onBrowseDir(
                      t.fields.catalinaBase,
                      draft.catalinaBase || draft.projectRoot,
                      false,
                    );
                    if (p) update({ catalinaBase: p });
                  }}
                >
                  {t.browse}
                </button>
              </div>
            </div>

            <div className="field">
              <label className="field-label">{t.fields.contextXmlPath}</label>
              <input
                type="text"
                className="mono"
                value={draft.contextXmlPath}
                placeholder={t.fields.contextXmlPlaceholder}
                onChange={(e) => update({ contextXmlPath: e.target.value })}
              />
            </div>

            <div className="field">
              <label className="field-label">{t.fields.cacheMaxSize}</label>
              <input
                type="number"
                min={1024}
                value={draft.cacheMaxSize}
                onChange={(e) => update({ cacheMaxSize: Number(e.target.value) || 0 })}
              />
            </div>
          </div>

          <div className="field-label">{t.fields.flagsTitle}</div>
          <div className="checkbox-grid" style={{ marginBottom: 10 }}>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.reloadable}
                onChange={(e) => update({ reloadable: e.target.checked })}
              />
              {t.fields.reloadable}
            </label>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.allowLinking}
                onChange={(e) => update({ allowLinking: e.target.checked })}
              />
              {t.fields.allowLinking}
            </label>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.cachingAllowed}
                onChange={(e) => update({ cachingAllowed: e.target.checked })}
              />
              {t.fields.cachingAllowed}
            </label>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.openBrowser}
                onChange={(e) => update({ openBrowser: e.target.checked })}
              />
              {t.fields.openBrowserOpt}
            </label>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.cleanWorkDir}
                onChange={(e) => update({ cleanWorkDir: e.target.checked })}
              />
              {t.fields.cleanWorkDir}
            </label>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.includeProvided}
                onChange={(e) => update({ includeProvided: e.target.checked })}
              />
              {t.fields.includeProvided}
            </label>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.deployTomcatApps}
                onChange={(e) => update({ deployTomcatApps: e.target.checked })}
              />
              {t.fields.deployTomcatApps}
            </label>
            <label className="checkbox-label">
              <input
                type="checkbox"
                checked={draft.preserveCustomConf}
                onChange={(e) => update({ preserveCustomConf: e.target.checked })}
              />
              {t.fields.preserveCustomConf}
            </label>
          </div>

          <div className="field-label" style={{ marginBottom: 6 }}>
            <span>{t.fields.extraClasspath}</span>
            <button
              type="button"
              className="btn sm"
              onClick={() => update({ extraClasspath: [...draft.extraClasspath, ""] })}
            >
              {t.fields.addClasspath}
            </button>
          </div>
          <div className="kv-list">
            {draft.extraClasspath.map((entry, idx) => (
              <div className="cp-row" key={idx}>
                <input
                  type="text"
                  className="mono"
                  value={entry}
                  onChange={(e) => {
                    const next = [...draft.extraClasspath];
                    next[idx] = e.target.value;
                    update({ extraClasspath: next });
                  }}
                />
                <button
                  type="button"
                  className="btn sm danger"
                  onClick={() =>
                    update({
                      extraClasspath: draft.extraClasspath.filter((_, i) => i !== idx),
                    })
                  }
                >
                  ✕
                </button>
              </div>
            ))}
          </div>
        </div>
      </details>
    </div>
  );
}
