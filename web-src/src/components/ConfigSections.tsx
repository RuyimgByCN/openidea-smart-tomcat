import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  formatAppUrl,
  formatExtraClasspathText,
  formatJdkOptionTag,
  inferModulePathForDeploymentDir,
  parseExtraClasspathText,
} from "../bridge";
import type { I18nStrings } from "../i18n";
import type {
  BeforeLaunchBuild,
  DetectedJdk,
  DetectedWebapp,
  SmartTomcatConfig,
  TomcatServer,
} from "../types";

export interface ConfigSectionsProps {
  t: I18nStrings;
  draft: SmartTomcatConfig;
  servers: TomcatServer[];
  detectedJdks: DetectedJdk[];
  detectedWebapps: DetectedWebapp[];
  modulePaths: string[];
  busy: boolean;
  variant?: "panel" | "native";
  hideNameField?: boolean;
  serverHeaderActions?: ReactNode;
  onUpdate: (patch: Partial<SmartTomcatConfig>) => void;
  onBrowseDir: (title: string, initial: string, relative: boolean) => Promise<string | null>;
  onBrowseFile?: (
    title: string,
    extensions: string[],
    filterName: string,
    relative: boolean,
  ) => Promise<string | null>;
  onRefreshJdks: (modulePath?: string) => Promise<void>;
  onGoToServers?: () => void;
}

export function ConfigSections({
  t,
  draft,
  servers,
  detectedJdks,
  detectedWebapps,
  modulePaths,
  busy,
  variant = "panel",
  hideNameField = false,
  serverHeaderActions,
  onUpdate,
  onBrowseDir,
  onBrowseFile,
  onRefreshJdks,
  onGoToServers,
}: ConfigSectionsProps) {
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
  const jdkTagLabels = {
    project: t.fields.jreProjectTag,
    module: t.fields.jreModuleTag,
    auto: t.fields.jreAutoTag,
    openIdea: t.fields.jreOpenIdeaTag,
  };
  const jvmSummary = [
    selectedJdk?.name ??
      (draft.jreHome.trim()
        ? t.fields.jreCustomPrefix
        : projectDefaultJdk?.name ?? null),
    draft.vmOptions.trim() ? "VM" : null,
    envEntries.length > 0 ? `${envEntries.length} env` : null,
  ]
    .filter(Boolean)
    .join(" · ");

  const jdkSummary =
    selectedJdk?.name ??
    (draft.jreHome.trim()
      ? `${t.fields.jreCustomPrefix}: ${draft.jreHome.trim()}`
      : projectDefaultJdk?.name ?? undefined);

  const [extraCpText, setExtraCpText] = useState(() =>
    formatExtraClasspathText(draft.extraClasspath),
  );
  const lastEmittedCpJsonRef = useRef(JSON.stringify(draft.extraClasspath));

  useEffect(() => {
    const incomingJson = JSON.stringify(draft.extraClasspath);
    if (incomingJson !== lastEmittedCpJsonRef.current) {
      lastEmittedCpJsonRef.current = incomingJson;
      setExtraCpText(formatExtraClasspathText(draft.extraClasspath));
    }
  }, [draft.id, draft.extraClasspath]);

  const handleDeploymentDirChange = (nextDir: string) => {
    const inferredMod = inferModulePathForDeploymentDir(
      nextDir,
      detectedWebapps,
      modulePaths,
    );
    if (inferredMod !== null && inferredMod !== draft.modulePath) {
      onUpdate({ deploymentDir: nextDir, modulePath: inferredMod });
    } else {
      onUpdate({ deploymentDir: nextDir });
    }
  };

  const appendExtraClasspathEntry = (entry: string) => {
    const trimmed = entry.trim();
    if (!trimmed) return;
    const next = draft.extraClasspath.includes(trimmed)
      ? draft.extraClasspath
      : [...draft.extraClasspath, trimmed];
    const formatted = formatExtraClasspathText(next);
    lastEmittedCpJsonRef.current = JSON.stringify(next);
    setExtraCpText(formatted);
    onUpdate({ extraClasspath: next });
  };

  const serverSelectEl = (
    <select
      value={draft.serverId}
      onChange={(e) => onUpdate({ serverId: e.target.value })}
    >
      <option value="">{t.fields.selectServer}</option>
      {servers.map((srv) => (
        <option key={srv.id} value={srv.id}>
          {srv.name} ({srv.version || srv.tomcatHome})
        </option>
      ))}
    </select>
  );

  const detectedWebappsSelectEl = (
    <select
      value=""
      onChange={(e) => {
        const hit = detectedWebapps.find((w) => w.deploymentDir === e.target.value);
        if (hit) {
          onUpdate({
            deploymentDir: hit.deploymentDir,
            modulePath: hit.modulePath,
            contextPath: hit.suggestedContextPath,
          });
        }
      }}
    >
      <option value="">
        {variant === "native"
          ? `${t.fields.selectDetectedWebapp} (${detectedWebapps.length})`
          : t.fields.selectDetectedWebapp}
      </option>
      {detectedWebapps.map((w) => (
        <option key={w.deploymentDir} value={w.deploymentDir}>
          {w.moduleName} — {w.deploymentDir} ({w.suggestedContextPath})
        </option>
      ))}
    </select>
  );

  const deploymentDirRowEl = (
    <div className="input-row">
      <input
        type="text"
        className="mono"
        value={draft.deploymentDir}
        onChange={(e) => handleDeploymentDirChange(e.target.value)}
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
          if (p) handleDeploymentDirChange(p);
        }}
      >
        {t.browse}
      </button>
    </div>
  );

  const modulePathControlEl = (
    <>
      <input
        type="text"
        className="mono"
        list="smart-tomcat-modules"
        value={draft.modulePath}
        onChange={(e) => onUpdate({ modulePath: e.target.value })}
      />
      <datalist id="smart-tomcat-modules">
        {modulePaths.map((m) => (
          <option key={m} value={m} />
        ))}
      </datalist>
    </>
  );

  const beforeLaunchSelectEl = (
    <select
      value={draft.beforeLaunchBuild}
      onChange={(e) =>
        onUpdate({ beforeLaunchBuild: e.target.value as BeforeLaunchBuild })
      }
    >
      <option value="auto">{t.buildModes.auto}</option>
      <option value="none">{t.buildModes.none}</option>
      <option value="maven-compile">{t.buildModes["maven-compile"]}</option>
      <option value="gradle-classes">{t.buildModes["gradle-classes"]}</option>
    </select>
  );

  const jdkSelectEl = (
    <select
      value={draft.jreHome}
      onChange={(e) => onUpdate({ jreHome: e.target.value })}
    >
      <option value="">
        {projectDefaultJdk
          ? `${t.fields.jreDefaultFollowProject} (${projectDefaultJdk.name}${formatJdkOptionTag(projectDefaultJdk, jdkTagLabels)})`
          : t.fields.jreDefaultOption}
      </option>
      {detectedJdks.map((jdk) => {
        const tag = formatJdkOptionTag(jdk, jdkTagLabels);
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
  );

  const jdkManualRowEl = (
    <div className="input-row">
      <input
        type="text"
        className="mono"
        value={draft.jreHome}
        placeholder={t.fields.jrePlaceholder}
        title={t.fields.jreManualHint}
        onChange={(e) => onUpdate({ jreHome: e.target.value })}
      />
      <button
        type="button"
        className="btn sm"
        onClick={async () => {
          const p = await onBrowseDir(t.fields.jreHome, draft.jreHome, false);
          if (p) onUpdate({ jreHome: p });
        }}
      >
        {t.browse}
      </button>
    </div>
  );

  const vmOptionsEl = (
    <textarea
      rows={2}
      className="mono"
      value={draft.vmOptions}
      onChange={(e) => onUpdate({ vmOptions: e.target.value })}
      placeholder="-Dfile.encoding=UTF-8 -Xmx1024m"
    />
  );

  const addEnvVar = () => {
    let key = "NEW_VAR";
    let n = 2;
    while (key in draft.envVars) {
      key = `NEW_VAR_${n++}`;
    }
    onUpdate({ envVars: { ...draft.envVars, [key]: "" } });
  };

  const passParentEnvsEl = (
    <label className="checkbox-label">
      <input
        type="checkbox"
        checked={draft.passParentEnvs}
        onChange={(e) => onUpdate({ passParentEnvs: e.target.checked })}
      />
      {t.fields.passParentEnvs}
    </label>
  );

  const envKvListEl = envEntries.length > 0 ? (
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
              onUpdate({ envVars: next });
            }}
          />
          <input
            type="text"
            className="mono"
            value={v}
            onChange={(e) => {
              onUpdate({ envVars: { ...draft.envVars, [k]: e.target.value } });
            }}
          />
          <button
            type="button"
            className="btn sm danger"
            onClick={() => {
              const next = { ...draft.envVars };
              delete next[k];
              onUpdate({ envVars: next });
            }}
          >
            ✕
          </button>
        </div>
      ))}
    </div>
  ) : null;

  const keystorePathRowEl = (
    <div className="input-row">
      <input
        type="text"
        className="mono"
        value={draft.sslKeystorePath}
        placeholder={t.fields.sslKeystorePlaceholder}
        onChange={(e) => onUpdate({ sslKeystorePath: e.target.value })}
      />
      {onBrowseFile ? (
        <button
          type="button"
          className="btn sm"
          disabled={busy}
          onClick={async () => {
            const picked = await onBrowseFile(
              t.fields.selectKeystoreFile,
              ["p12", "pfx", "jks", "keystore"],
              "Keystore",
              false,
            );
            if (picked) onUpdate({ sslKeystorePath: picked });
          }}
        >
          {t.browse}
        </button>
      ) : null}
    </div>
  );

  const catalinaBaseRowEl = (
    <div className="input-row">
      <input
        type="text"
        className="mono"
        value={draft.catalinaBase}
        placeholder={t.fields.catalinaBasePlaceholder}
        onChange={(e) => onUpdate({ catalinaBase: e.target.value })}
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
          if (p) onUpdate({ catalinaBase: p });
        }}
      >
        {t.browse}
      </button>
    </div>
  );

  const contextXmlRowEl = (
    <div className="input-row">
      <input
        type="text"
        className="mono"
        value={draft.contextXmlPath}
        placeholder={t.fields.contextXmlPlaceholder}
        onChange={(e) => onUpdate({ contextXmlPath: e.target.value })}
      />
      {onBrowseFile ? (
        <button
          type="button"
          className="btn sm"
          disabled={busy}
          onClick={async () => {
            const picked = await onBrowseFile(
              t.fields.selectContextXml,
              ["xml"],
              "XML",
              true,
            );
            if (picked) onUpdate({ contextXmlPath: picked });
          }}
        >
          {t.browse}
        </button>
      ) : null}
    </div>
  );

  const flagsGridEl = (
    <div className="checkbox-grid" style={variant === "panel" ? { marginBottom: 10 } : undefined}>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.reloadable}
          onChange={(e) => onUpdate({ reloadable: e.target.checked })}
        />
        {t.fields.reloadable}
      </label>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.allowLinking}
          onChange={(e) => onUpdate({ allowLinking: e.target.checked })}
        />
        {t.fields.allowLinking}
      </label>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.cachingAllowed}
          onChange={(e) => onUpdate({ cachingAllowed: e.target.checked })}
        />
        {t.fields.cachingAllowed}
      </label>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.openBrowser}
          onChange={(e) => onUpdate({ openBrowser: e.target.checked })}
        />
        {t.fields.openBrowserOpt}
      </label>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.cleanWorkDir}
          onChange={(e) => onUpdate({ cleanWorkDir: e.target.checked })}
        />
        {t.fields.cleanWorkDir}
      </label>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.includeProvided}
          onChange={(e) => onUpdate({ includeProvided: e.target.checked })}
        />
        {t.fields.includeProvided}
      </label>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.deployTomcatApps}
          onChange={(e) => onUpdate({ deployTomcatApps: e.target.checked })}
        />
        {t.fields.deployTomcatApps}
      </label>
      <label className="checkbox-label">
        <input
          type="checkbox"
          checked={draft.preserveCustomConf}
          onChange={(e) => onUpdate({ preserveCustomConf: e.target.checked })}
        />
        {t.fields.preserveCustomConf}
      </label>
    </div>
  );

  const extraClasspathListEl = draft.extraClasspath.length > 0 ? (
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
              onUpdate({ extraClasspath: next });
            }}
          />
          <button
            type="button"
            className="btn sm danger"
            onClick={() =>
              onUpdate({
                extraClasspath: draft.extraClasspath.filter((_, i) => i !== idx),
              })
            }
          >
            ✕
          </button>
        </div>
      ))}
    </div>
  ) : null;

  if (variant === "native") {
    return (
      <>
        <div className="native-form">
          {!hideNameField ? (
            <div className="native-row">
              <span className="native-label">{t.fields.name}</span>
              <input
                type="text"
                value={draft.name}
                onChange={(e) => onUpdate({ name: e.target.value })}
              />
            </div>
          ) : null}

          <div className="native-row">
            <span className="native-label">{t.fields.server}</span>
            <div className="input-row">
              {serverSelectEl}
              {serverHeaderActions}
              {onGoToServers ? (
                <button type="button" className="btn sm" onClick={onGoToServers}>
                  {t.manageServers}
                </button>
              ) : null}
            </div>
          </div>

          <div className="native-row">
            <span className="native-label">{t.fields.catalinaBase}</span>
            {catalinaBaseRowEl}
          </div>

          {detectedWebapps.length > 0 ? (
            <div className="native-row">
              <span className="native-label">{t.fields.detectedWebapps}</span>
              {detectedWebappsSelectEl}
            </div>
          ) : null}

          <div className="native-row">
            <span className="native-label">{t.fields.deploymentDir}</span>
            {deploymentDirRowEl}
          </div>

          <div className="native-row">
            <span className="native-label">{t.fields.modulePath}</span>
            {modulePathControlEl}
          </div>

          <div className="native-row">
            <span className="native-label">{t.fields.contextPath}</span>
            <div className="native-inline">
              <input
                type="text"
                className="mono"
                style={{ flex: "1 1 120px" }}
                value={draft.contextPath}
                onChange={(e) => onUpdate({ contextPath: e.target.value })}
                placeholder="/"
              />
              <span className="native-hint-url">{formatAppUrl(draft)}</span>
            </div>
          </div>

          <div className="native-row">
            <span className="native-label">{t.fields.httpPort}</span>
            <div className="native-inline wrap">
              <input
                type="number"
                className="native-port-input"
                min={1}
                max={65535}
                value={draft.httpPort}
                onChange={(e) => onUpdate({ httpPort: Number(e.target.value) || 0 })}
              />
              <span className="native-inline-label">{t.fields.sslPort}</span>
              <input
                type="number"
                className="native-port-input"
                min={1}
                max={65535}
                placeholder={t.fields.sslPortOptional}
                value={draft.sslEnabled ? draft.sslPort : ""}
                onChange={(e) => {
                  const raw = e.target.value.trim();
                  if (!raw) {
                    onUpdate({ sslEnabled: false });
                  } else {
                    onUpdate({ sslEnabled: true, sslPort: Number(raw) || 0 });
                  }
                }}
              />
              <span className="native-inline-label">{t.fields.adminPort}</span>
              <input
                type="number"
                className="native-port-input"
                min={1}
                max={65535}
                value={draft.adminPort}
                onChange={(e) => onUpdate({ adminPort: Number(e.target.value) || 0 })}
              />
            </div>
          </div>

          <div className="native-row top">
            <span className="native-label">{t.fields.vmOptions}</span>
            {vmOptionsEl}
          </div>

          <div className="native-row top">
            <span className="native-label">{t.fields.envVars}</span>
            <div className="native-control">
              <div className="native-inline wrap">
                {passParentEnvsEl}
                <button type="button" className="btn sm" onClick={addEnvVar}>
                  {t.fields.addEnv}
                </button>
              </div>
              {envKvListEl}
            </div>
          </div>

          <div className="native-row top">
            <span className="native-label">{t.fields.extraClasspath}</span>
            <div className="native-control">
              <div className="input-row">
                <input
                  type="text"
                  className="mono"
                  value={extraCpText}
                  placeholder={t.fields.extraClasspathPlaceholder}
                  onChange={(e) => {
                    const nextText = e.target.value;
                    setExtraCpText(nextText);
                    const parsed = parseExtraClasspathText(nextText);
                    lastEmittedCpJsonRef.current = JSON.stringify(parsed);
                    onUpdate({ extraClasspath: parsed });
                  }}
                />
                <button
                  type="button"
                  className="btn sm"
                  disabled={busy}
                  onClick={async () => {
                    const picked = await onBrowseDir(
                      t.fields.extraClasspath,
                      draft.projectRoot,
                      true,
                    );
                    if (picked) appendExtraClasspathEntry(picked);
                  }}
                >
                  {t.fields.addFolder}
                </button>
                {onBrowseFile ? (
                  <button
                    type="button"
                    className="btn sm"
                    disabled={busy}
                    onClick={async () => {
                      const picked = await onBrowseFile(
                        t.fields.extraClasspath,
                        ["jar"],
                        "JAR",
                        true,
                      );
                      if (picked) appendExtraClasspathEntry(picked);
                    }}
                  >
                    {t.fields.addJar}
                  </button>
                ) : null}
              </div>
            </div>
          </div>
        </div>

        <details className="native-disclosure">
          <summary className="native-disclosure-summary">
            <span className="native-disclosure-title">{t.sections.jdkAndBuild}</span>
            <span className="native-disclosure-line" />
            {jdkSummary ? (
              <span className="native-disclosure-meta">{jdkSummary}</span>
            ) : null}
          </summary>
          <div className="native-disclosure-body">
            <div className="native-row">
              <span className="native-label">{t.fields.beforeLaunchBuild}</span>
              {beforeLaunchSelectEl}
            </div>

            <div className="native-row top">
              <span className="native-label">{t.fields.jreHome}</span>
              <div className="native-control">
                <div className="input-row">
                  {jdkSelectEl}
                  <button
                    type="button"
                    className="btn sm"
                    disabled={busy}
                    onClick={() => void onRefreshJdks(draft.modulePath)}
                  >
                    {t.fields.jreRefresh}
                  </button>
                </div>
                {jdkManualRowEl}
              </div>
            </div>
          </div>
        </details>

        <details className="native-disclosure">
          <summary className="native-disclosure-summary">
            <span className="native-disclosure-title">{t.sections.protocols}</span>
            <span className="native-disclosure-line" />
            {protocolsSummary ? (
              <span className="native-disclosure-meta">{protocolsSummary}</span>
            ) : null}
          </summary>
          <div className="native-disclosure-body">
            <div className="native-row">
              <span className="native-label">{t.fields.ajpPort}</span>
              <div className="native-inline wrap">
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={draft.ajpEnabled}
                    onChange={(e) => onUpdate({ ajpEnabled: e.target.checked })}
                  />
                  {t.fields.ajpEnabled}
                </label>
                <input
                  type="number"
                  className="native-port-input"
                  min={1}
                  max={65535}
                  disabled={!draft.ajpEnabled}
                  value={draft.ajpPort}
                  onChange={(e) => onUpdate({ ajpPort: Number(e.target.value) || 0 })}
                />
              </div>
            </div>

            {draft.sslEnabled ? (
              <>
                <div className="native-row">
                  <span className="native-label">{t.fields.sslKeystorePath}</span>
                  {keystorePathRowEl}
                </div>
                <div className="native-row">
                  <span className="native-label">{t.fields.sslKeystorePass}</span>
                  <input
                    type="text"
                    className="mono"
                    value={draft.sslKeystorePass}
                    placeholder="changeit"
                    onChange={(e) => onUpdate({ sslKeystorePass: e.target.value })}
                  />
                </div>
              </>
            ) : null}

            <div className="native-row">
              <span className="native-label">{t.fields.uriEncoding}</span>
              <input
                type="text"
                className="mono"
                style={{ maxWidth: 160 }}
                value={draft.uriEncoding}
                onChange={(e) => onUpdate({ uriEncoding: e.target.value })}
              />
            </div>
          </div>
        </details>

        <details className="native-disclosure">
          <summary className="native-disclosure-summary">
            <span className="native-disclosure-title">{t.sections.advanced}</span>
            <span className="native-disclosure-line" />
            {draft.allowLinking ? (
              <span className="native-disclosure-meta">allowLinking</span>
            ) : null}
          </summary>
          <div className="native-disclosure-body">
            <div className="native-row">
              <span className="native-label">{t.fields.contextXmlPath}</span>
              {contextXmlRowEl}
            </div>

            <div className="native-row">
              <span className="native-label">{t.fields.cacheMaxSize}</span>
              <input
                type="number"
                className="native-port-input"
                style={{ width: 120, flexBasis: 120 }}
                min={1024}
                value={draft.cacheMaxSize}
                onChange={(e) => onUpdate({ cacheMaxSize: Number(e.target.value) || 0 })}
              />
            </div>

            <div className="native-row top">
              <span className="native-label">{t.fields.flagsTitle}</span>
              {flagsGridEl}
            </div>
          </div>
        </details>
      </>
    );
  }

  return (
    <>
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
            {!hideNameField ? (
              <div className="field">
                <label className="field-label">{t.fields.name}</label>
                <input
                  type="text"
                  value={draft.name}
                  onChange={(e) => onUpdate({ name: e.target.value })}
                />
              </div>
            ) : null}

            <div className={`field ${hideNameField ? "full" : ""}`}>
              <label className="field-label">
                <span>{t.fields.server}</span>
                <span className="chip-row">
                  {serverHeaderActions}
                  {onGoToServers ? (
                    <button type="button" className="link-btn" onClick={onGoToServers}>
                      {t.manageServers}
                    </button>
                  ) : null}
                </span>
              </label>
              {serverSelectEl}
            </div>

            {detectedWebapps.length > 0 ? (
              <div className="field full">
                <label className="field-label">
                  <span>{t.fields.detectedWebapps}</span>
                  <span className="topbar-sub">{detectedWebapps.length}</span>
                </label>
                {detectedWebappsSelectEl}
              </div>
            ) : null}

            <div className="field full">
              <label className="field-label">{t.fields.deploymentDir}</label>
              {deploymentDirRowEl}
            </div>

            <div className="field">
              <label className="field-label">{t.fields.modulePath}</label>
              {modulePathControlEl}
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
                onChange={(e) => onUpdate({ contextPath: e.target.value })}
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
                    onChange={(e) => onUpdate({ httpPort: Number(e.target.value) || 0 })}
                  />
                </div>
                <div className="field">
                  <label className="field-label">{t.fields.adminPort}</label>
                  <input
                    type="number"
                    min={1}
                    max={65535}
                    value={draft.adminPort}
                    onChange={(e) => onUpdate({ adminPort: Number(e.target.value) || 0 })}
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
                    onChange={(e) => onUpdate({ ajpEnabled: e.target.checked })}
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
                onChange={(e) => onUpdate({ ajpPort: Number(e.target.value) || 0 })}
              />
            </div>

            <div className="field">
              <label className="field-label">
                <span>{t.fields.sslPort}</span>
                <label className="checkbox-label">
                  <input
                    type="checkbox"
                    checked={draft.sslEnabled}
                    onChange={(e) => onUpdate({ sslEnabled: e.target.checked })}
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
                onChange={(e) => onUpdate({ sslPort: Number(e.target.value) || 0 })}
              />
            </div>

            {draft.sslEnabled ? (
              <>
                <div className="field">
                  <label className="field-label">{t.fields.sslKeystorePath}</label>
                  {keystorePathRowEl}
                </div>
                <div className="field">
                  <label className="field-label">{t.fields.sslKeystorePass}</label>
                  <input
                    type="text"
                    className="mono"
                    value={draft.sslKeystorePass}
                    placeholder="changeit"
                    onChange={(e) => onUpdate({ sslKeystorePass: e.target.value })}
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
                onChange={(e) => onUpdate({ uriEncoding: e.target.value })}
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
              {beforeLaunchSelectEl}
            </div>

            <div className="field full">
              <label className="field-label">
                <span>{t.fields.jreHome}</span>
                <button
                  type="button"
                  className="link-btn"
                  disabled={busy}
                  onClick={() => void onRefreshJdks(draft.modulePath)}
                >
                  {t.fields.jreRefresh}
                </button>
              </label>
              {jdkSelectEl}
              <div style={{ marginTop: 6 }}>{jdkManualRowEl}</div>
            </div>

            <div className="field full">
              <label className="field-label">{t.fields.vmOptions}</label>
              {vmOptionsEl}
            </div>
          </div>

          <div className="field-label" style={{ marginBottom: 6 }}>
            <span>{t.fields.envVars}</span>
            {passParentEnvsEl}
            <button type="button" className="btn sm" onClick={addEnvVar}>
              {t.fields.addEnv}
            </button>
          </div>
          {envKvListEl}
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
              {catalinaBaseRowEl}
            </div>

            <div className="field">
              <label className="field-label">{t.fields.contextXmlPath}</label>
              {contextXmlRowEl}
            </div>

            <div className="field">
              <label className="field-label">{t.fields.cacheMaxSize}</label>
              <input
                type="number"
                min={1024}
                value={draft.cacheMaxSize}
                onChange={(e) => onUpdate({ cacheMaxSize: Number(e.target.value) || 0 })}
              />
            </div>
          </div>

          <div className="field-label">{t.fields.flagsTitle}</div>
          {flagsGridEl}

          <div className="field-label" style={{ marginBottom: 6 }}>
            <span>{t.fields.extraClasspath}</span>
            <button
              type="button"
              className="btn sm"
              onClick={() => onUpdate({ extraClasspath: [...draft.extraClasspath, ""] })}
            >
              {t.fields.addClasspath}
            </button>
          </div>
          {extraClasspathListEl}
        </div>
      </details>
    </>
  );
}
