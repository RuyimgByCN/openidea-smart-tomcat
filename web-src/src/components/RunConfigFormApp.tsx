import { useCallback, useEffect, useRef, useState } from "react";
import {
  applyHostTheme,
  bridge,
  buildRunConfigPatch,
  configFromRunConfigSnapshot,
  validateConfigForm,
  type RunConfigFormSnapshot,
} from "../bridge";
import { detectUiLocale, getMessages } from "../i18n";
import { EMPTY_SNAPSHOT, type SmartTomcatConfig, type UiSnapshot } from "../types";
import { ConfigSections } from "./ConfigSections";

const IMMEDIATE_PATCH_KEYS: ReadonlySet<keyof SmartTomcatConfig> = new Set([
  "serverId",
  "beforeLaunchBuild",
  "reloadable",
  "allowLinking",
  "cachingAllowed",
  "openBrowser",
  "deployTomcatApps",
  "cleanWorkDir",
  "includeProvided",
  "preserveCustomConf",
  "passParentEnvs",
  "ajpEnabled",
  "sslEnabled",
  "jreHome",
]);

export function shouldFlushPatchImmediately(patch: Partial<SmartTomcatConfig>): boolean {
  for (const key of Object.keys(patch) as (keyof SmartTomcatConfig)[]) {
    if (IMMEDIATE_PATCH_KEYS.has(key)) {
      return true;
    }
  }
  return false;
}

function deriveDraftFromSources(
  pluginSnap: UiSnapshot,
  runSnap: RunConfigFormSnapshot | null,
): SmartTomcatConfig {
  if (runSnap) {
    return configFromRunConfigSnapshot(
      runSnap,
      pluginSnap.configs,
      pluginSnap.servers,
      pluginSnap.defaults,
      pluginSnap.detectedWebapps,
    );
  }
  return pluginSnap.configs[0] ?? {
    id: "tomcat-run",
    name: "SmartTomcat",
    projectRoot: pluginSnap.projectRoot,
    serverId: pluginSnap.servers[0]?.id ?? "",
    catalinaBase: "",
    deploymentDir: pluginSnap.detectedWebapps[0]?.deploymentDir ?? "src/main/webapp",
    modulePath: pluginSnap.detectedWebapps[0]?.modulePath ?? ".",
    contextPath: pluginSnap.detectedWebapps[0]?.suggestedContextPath ?? "/",
    httpPort: pluginSnap.defaults.httpPort,
    adminPort: pluginSnap.defaults.adminPort,
    ajpEnabled: false,
    ajpPort: 8009,
    sslPort: 8443,
    sslEnabled: false,
    sslKeystorePath: "",
    sslKeystorePass: "",
    uriEncoding: "UTF-8",
    vmOptions: pluginSnap.defaults.vmOptions,
    envVars: {},
    passParentEnvs: true,
    extraClasspath: [],
    contextXmlPath: "",
    reloadable: true,
    allowLinking: false,
    cachingAllowed: true,
    cacheMaxSize: 102400,
    openBrowser: pluginSnap.defaults.openBrowser,
    deployTomcatApps: false,
    cleanWorkDir: false,
    includeProvided: false,
    preserveCustomConf: false,
    jreHome: "",
    beforeLaunchBuild: pluginSnap.defaults.beforeLaunchBuild,
  };
}

export function RunConfigFormApp() {
  const [pluginSnap, setPluginSnap] = useState<UiSnapshot>(EMPTY_SNAPSHOT);
  const [runSnap, setRunSnap] = useState<RunConfigFormSnapshot | null>(null);
  const [draft, setDraft] = useState<SmartTomcatConfig>(() =>
    deriveDraftFromSources(EMPTY_SNAPSHOT, null),
  );
  const [locale, setLocale] = useState(() => detectUiLocale());
  const [busy, setBusy] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const pluginSnapRef = useRef(pluginSnap);
  const runSnapRef = useRef(runSnap);
  const pendingPatchRef = useRef<SmartTomcatConfig | null>(null);
  const patchTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  pluginSnapRef.current = pluginSnap;
  runSnapRef.current = runSnap;

  const t = getMessages(locale);

  const syncErrorsToHost = useCallback(
    (cfg: SmartTomcatConfig, servers: UiSnapshot["servers"], isTemplate: boolean) => {
      const api = window.openidea?.runConfig;
      const err = validateConfigForm(cfg, servers);
      if (api) {
        void api.setErrors(!isTemplate && err ? { form: err } : {});
      }
      return err;
    },
    [],
  );

  const flushHostSync = useCallback(
    (explicit?: SmartTomcatConfig) => {
      if (patchTimerRef.current !== null) {
        clearTimeout(patchTimerRef.current);
        patchTimerRef.current = null;
      }
      const target = explicit ?? pendingPatchRef.current;
      pendingPatchRef.current = null;
      if (!target) {
        return;
      }
      syncErrorsToHost(
        target,
        pluginSnapRef.current.servers,
        runSnapRef.current?.template ?? false,
      );
      const api = window.openidea?.runConfig;
      if (api) {
        void api.patch(buildRunConfigPatch(target));
      }
    },
    [syncErrorsToHost],
  );

  useEffect(() => {
    const hostApi = typeof window !== "undefined" ? window.openidea : undefined;
    applyHostTheme(hostApi?.theme);
    hostApi?.onThemeChange?.((theme) => applyHostTheme(theme));

    const offPush = bridge.onPush((msg) => {
      if (msg.op === "snapshot" && msg.snapshot && typeof msg.snapshot === "object") {
        if (typeof msg.locale === "string") {
          setLocale(detectUiLocale(msg.locale));
        }
        const nextSnap = msg.snapshot as UiSnapshot;
        pluginSnapRef.current = nextSnap;
        setPluginSnap(nextSnap);
        setDraft((cur) => {
          const validServer = nextSnap.servers.some((s) => s.id === cur.serverId)
            ? cur.serverId
            : (nextSnap.servers.find((s) => s.isDefault)?.id ?? nextSnap.servers[0]?.id ?? "");
          return validServer === cur.serverId ? cur : { ...cur, serverId: validServer };
        });
      }
    });

    const offRunChange =
      hostApi?.runConfig?.onChange?.((nextRun) => {
        if (nextRun.id !== runSnapRef.current?.id) {
          if (patchTimerRef.current !== null) {
            clearTimeout(patchTimerRef.current);
            patchTimerRef.current = null;
          }
          pendingPatchRef.current = null;
        }
        runSnapRef.current = nextRun;
        setRunSnap(nextRun);
        const merged = deriveDraftFromSources(pluginSnapRef.current, nextRun);
        setDraft(merged);
        syncErrorsToHost(merged, pluginSnapRef.current.servers, nextRun.template);
      }) ?? (() => {});

    void Promise.all([
      bridge.requestInit(),
      hostApi?.runConfig ? hostApi.runConfig.get() : Promise.resolve(null),
    ])
      .then(([init, initialRun]) => {
        setLocale(detectUiLocale(init.locale));
        pluginSnapRef.current = init.snapshot;
        setPluginSnap(init.snapshot);
        if (initialRun) {
          runSnapRef.current = initialRun;
          setRunSnap(initialRun);
        }
        const merged = deriveDraftFromSources(init.snapshot, initialRun);
        setDraft(merged);
        syncErrorsToHost(merged, init.snapshot.servers, initialRun?.template ?? false);
      })
      .catch((err: unknown) => {
        setErrorBanner(err instanceof Error ? err.message : String(err));
      });

    const onVisibility = () => {
      if (document.hidden) {
        flushHostSync();
      }
    };
    const onBeforeUnload = () => {
      flushHostSync();
    };
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("beforeunload", onBeforeUnload);

    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("beforeunload", onBeforeUnload);
      flushHostSync();
      offPush();
      offRunChange();
    };
  }, [flushHostSync, syncErrorsToHost]);

  const commitDraft = (next: SmartTomcatConfig, immediate = false) => {
    setDraft(next);
    const err = validateConfigForm(next, pluginSnapRef.current.servers);
    setErrorBanner(err);
    if (immediate) {
      flushHostSync(next);
      return;
    }
    pendingPatchRef.current = next;
    if (patchTimerRef.current !== null) {
      clearTimeout(patchTimerRef.current);
    }
    patchTimerRef.current = setTimeout(() => {
      flushHostSync();
    }, 100);
  };

  const handleUpdate = (patch: Partial<SmartTomcatConfig>) => {
    commitDraft({ ...draft, ...patch }, shouldFlushPatchImmediately(patch));
  };

  const handleBrowseDir = async (
    title: string,
    initial: string,
    relative: boolean,
  ): Promise<string | null> => {
    setBusy(true);
    try {
      const res = await bridge.rpc<{ path: string | null }>("browseDirectory", {
        title,
        initial,
        relative,
      });
      return res?.path ?? null;
    } catch (err: unknown) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      return null;
    } finally {
      setBusy(false);
    }
  };

  const handleBrowseFile = async (
    title: string,
    extensions: string[],
    filterName: string,
    relative: boolean,
  ): Promise<string | null> => {
    setBusy(true);
    try {
      const res = await bridge.rpc<{ path: string | null }>("browseFile", {
        title,
        extensions,
        filterName,
        relative,
      });
      return res?.path ?? null;
    } catch (err: unknown) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      return null;
    } finally {
      setBusy(false);
    }
  };

  const handleRefreshJdks = async (modulePath?: string) => {
    setBusy(true);
    try {
      const res = await bridge.rpc<{ snapshot: UiSnapshot }>("detectJdks", {
        modulePath: modulePath ?? draft.modulePath,
      });
      if (res?.snapshot) {
        setPluginSnap(res.snapshot);
      }
    } catch (err: unknown) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleDetectServers = async () => {
    setBusy(true);
    try {
      const nextSnap = await bridge.rpc<UiSnapshot>("detectServers");
      if (nextSnap) {
        setPluginSnap(nextSnap);
        const preferred =
          nextSnap.servers.find((s) => s.id === draft.serverId)?.id ??
          nextSnap.servers.find((s) => s.isDefault)?.id ??
          nextSnap.servers[0]?.id ??
          "";
        if (preferred !== draft.serverId) {
          commitDraft({ ...draft, serverId: preferred }, true);
        }
      }
    } catch (err: unknown) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleAddServer = async () => {
    setBusy(true);
    try {
      const res = await bridge.rpc<{ server: { id: string }; snapshot: UiSnapshot }>("addServer", {});
      if (res?.snapshot) {
        setPluginSnap(res.snapshot);
        if (res.server?.id) {
          commitDraft({ ...draft, serverId: res.server.id }, true);
        }
      }
    } catch (err: unknown) {
      if (!(err instanceof Error && err.message === "Cancelled")) {
        setErrorBanner(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setBusy(false);
    }
  };

  const validationError = errorBanner ?? validateConfigForm(draft, pluginSnap.servers);

  return (
    <div className="run-config-form-shell" onBlurCapture={() => flushHostSync()}>
      {pluginSnap.servers.length === 0 ? (
        <div className="banner info">
          <span>{t.fields.runConfigNoServersHint}</span>
        </div>
      ) : null}

      {validationError ? (
        <div className="banner error">
          <span>{validationError}</span>
        </div>
      ) : null}

      <ConfigSections
        t={t}
        draft={draft}
        servers={pluginSnap.servers}
        detectedJdks={pluginSnap.detectedJdks ?? []}
        detectedWebapps={pluginSnap.detectedWebapps}
        modulePaths={pluginSnap.modulePaths}
        busy={busy}
        variant="native"
        hideNameField
        serverHeaderActions={
          <>
            <button
              type="button"
              className="btn sm"
              disabled={busy}
              onClick={() => void handleDetectServers()}
            >
              {t.fields.autoDetectShort}
            </button>
            <button
              type="button"
              className="btn sm"
              disabled={busy}
              onClick={() => void handleAddServer()}
            >
              {t.fields.addServerShort}
            </button>
          </>
        }
        onUpdate={handleUpdate}
        onBrowseDir={handleBrowseDir}
        onBrowseFile={handleBrowseFile}
        onRefreshJdks={handleRefreshJdks}
      />
    </div>
  );
}
