import {
  type BeforeLaunchBuild,
  type DetectedJdk,
  type InitPayload,
  type SmartTomcatConfig,
  type TomcatServer,
} from "./types";

export interface OpenIdeaTheme {
  dark: boolean;
  vars: Record<string, string>;
}

export interface RunConfigFormSnapshot {
  id: string;
  name: string;
  kind: string;
  typeId: string;
  command: string;
  args: string[];
  cwd: string | null;
  env: Record<string, string>;
  params: Record<string, string>;
  debugAdapter: string | null;
  isTest: boolean;
  allowParallel: boolean;
  emulateTerminal: boolean;
  stopCommand: string | null;
  detected: boolean;
  template: boolean;
  projectRoot: string | null;
}

export interface RunConfigBridgeApi {
  get: () => Promise<RunConfigFormSnapshot>;
  patch: (patch: Record<string, unknown>) => Promise<RunConfigFormSnapshot>;
  setErrors: (errors: Record<string, string> | null) => Promise<void>;
  setHeight: (height: number) => Promise<void>;
  onChange: (fn: (snap: RunConfigFormSnapshot) => void) => () => void;
}

export interface OpenIdeaApi {
  postMessage: (text: string) => void;
  onMessage: (fn: (text: string) => void) => void;
  theme?: OpenIdeaTheme | null;
  onThemeChange?: (fn: (theme: OpenIdeaTheme) => void) => void;
  runConfig?: RunConfigBridgeApi;
}

declare global {
  interface Window {
    openidea?: OpenIdeaApi;
  }
}

export type PushListener = (msg: Record<string, unknown>) => void;

export class BridgeClient {
  private nextId = 1;
  private pending = new Map<
    number,
    { resolve: (v: unknown) => void; reject: (e: Error) => void; timer: ReturnType<typeof setTimeout> }
  >();
  private pushListeners = new Set<PushListener>();
  private postFn: (text: string) => void;
  private hasHost: boolean;

  constructor(host?: Pick<OpenIdeaApi, "postMessage" | "onMessage"> | null) {
    if (host) {
      this.hasHost = true;
      this.postFn = (text) => host.postMessage(text);
      host.onMessage((raw) => this.handleIncoming(raw));
    } else {
      this.hasHost = false;
      this.postFn = () => {};
    }
  }

  get isHosted(): boolean {
    return this.hasHost;
  }

  handleIncoming(raw: string): void {
    let msg: Record<string, unknown>;
    try {
      msg = JSON.parse(raw) as Record<string, unknown>;
    } catch {
      return;
    }
    if (!msg || typeof msg !== "object") return;
    if (msg.op === "rpc-result" && typeof msg.id === "number") {
      const entry = this.pending.get(msg.id);
      if (!entry) return;
      this.pending.delete(msg.id);
      clearTimeout(entry.timer);
      if (msg.ok) {
        entry.resolve(msg.data);
      } else {
        entry.reject(new Error(typeof msg.error === "string" ? msg.error : "RPC failed"));
      }
      return;
    }
    for (const fn of this.pushListeners) {
      fn(msg);
    }
  }

  onPush(fn: PushListener): () => void {
    this.pushListeners.add(fn);
    return () => {
      this.pushListeners.delete(fn);
    };
  }

  rpc<T = unknown>(method: string, params: Record<string, unknown> = {}, timeoutMs = 15000): Promise<T> {
    if (!this.hasHost) {
      return Promise.reject(new Error(`Host unavailable in standalone preview (${method})`));
    }
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        if (this.pending.delete(id)) {
          reject(new Error(`RPC timeout: ${method}`));
        }
      }, timeoutMs);
      this.pending.set(id, {
        resolve: resolve as (v: unknown) => void,
        reject,
        timer,
      });
      try {
        this.postFn(JSON.stringify({ op: "rpc", id, method, params }));
      } catch (err) {
        const entry = this.pending.get(id);
        if (entry) {
          this.pending.delete(id);
          clearTimeout(entry.timer);
          reject(err instanceof Error ? err : new Error(String(err)));
        }
      }
    });
  }

  requestInit(timeoutMs = 5000): Promise<InitPayload> {
    if (!this.hasHost) {
      return import("./demoSnapshot").then(({ DEMO_SNAPSHOT }) => ({
        op: "init",
        locale: "en",
        pending: null,
        snapshot: DEMO_SNAPSHOT,
      }));
    }
    return new Promise<InitPayload>((resolve, reject) => {
      let settled = false;
      const off = this.onPush((msg) => {
        if (msg.op === "init" && !settled) {
          settled = true;
          clearTimeout(timer);
          off();
          resolve(msg as unknown as InitPayload);
        }
      });
      const timer = setTimeout(() => {
        if (!settled) {
          settled = true;
          off();
          reject(new Error("Init timeout"));
        }
      }, timeoutMs);
      try {
        this.postFn(JSON.stringify({ op: "ready" }));
      } catch (err) {
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          off();
          reject(err instanceof Error ? err : new Error(String(err)));
        }
      }
    });
  }
}

const hostApi = typeof window !== "undefined" ? window.openidea : undefined;
export const bridge = new BridgeClient(hostApi);

export function applyHostTheme(theme?: OpenIdeaTheme | null): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  if (!theme) return;
  root.dataset.theme = theme.dark ? "dark" : "light";
  if (theme.vars) {
    for (const [key, value] of Object.entries(theme.vars)) {
      if (key.startsWith("--") && typeof value === "string") {
        root.style.setProperty(key, value);
      }
    }
  }
}

export function normalizeContextPath(raw: string): string {
  let trimmed = raw.trim();
  if (!trimmed || trimmed === "/") return "/";
  while (trimmed.endsWith("/") && trimmed.length > 1) {
    trimmed = trimmed.slice(0, -1);
  }
  if (!trimmed.startsWith("/")) {
    trimmed = "/" + trimmed;
  }
  return trimmed;
}

function normalizeLexicalPath(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";
  const isWin = /^[a-zA-Z]:/.test(trimmed) || trimmed.includes("\\");
  const unified = trimmed.replace(/\\/g, "/");
  let prefix = "";
  let rest = unified;
  if (isWin && /^[a-zA-Z]:/.test(unified)) {
    prefix = unified.slice(0, 2).toLowerCase();
    rest = unified.slice(2);
  } else if (unified.startsWith("/")) {
    prefix = "/";
    rest = unified.slice(1);
  }
  const parts: string[] = [];
  for (const seg of rest.split("/")) {
    if (!seg || seg === ".") continue;
    if (seg === "..") {
      if (parts.length > 0 && parts[parts.length - 1] !== "..") {
        parts.pop();
      } else if (!prefix) {
        parts.push("..");
      }
    } else {
      parts.push(seg);
    }
  }
  const body = isWin ? parts.join("/").toLowerCase() : parts.join("/");
  if (prefix === "/") return `/${body}`;
  if (prefix) return rest.startsWith("/") || body ? `${prefix}/${body}` : prefix;
  return body;
}

export function isSameOrNestedPath(aRaw: string, bRaw: string): boolean {
  const a = normalizeLexicalPath(aRaw);
  const b = normalizeLexicalPath(bRaw);
  if (!a || !b) return false;
  if (a === b) return true;
  if (a === "/") return b.startsWith("/");
  if (b === "/") return a.startsWith("/");
  return a.startsWith(`${b}/`) || b.startsWith(`${a}/`);
}

export function validateConfigForm(
  cfg: SmartTomcatConfig,
  servers: TomcatServer[] = [],
): string | null {
  if (!cfg.name.trim()) return "Configuration name is required";
  if (!cfg.deploymentDir.trim()) return "Deployment directory is required";
  if (cfg.catalinaBase.trim()) {
    const customBase = /^[a-zA-Z]:/.test(cfg.catalinaBase.trim()) ||
      cfg.catalinaBase.trim().startsWith("/") ||
      cfg.catalinaBase.trim().startsWith("\\") ||
      !cfg.projectRoot.trim()
      ? cfg.catalinaBase.trim()
      : `${cfg.projectRoot.replace(/[\\/]+$/, "")}/${cfg.catalinaBase.trim()}`;
    for (const srv of servers) {
      if (isSameOrNestedPath(customBase, srv.tomcatHome)) {
        return "CATALINA_BASE cannot match or overlap with a Tomcat installation directory";
      }
    }
  }
  if (!Number.isInteger(cfg.httpPort) || cfg.httpPort < 1 || cfg.httpPort > 65535) {
    return "HTTP port must be between 1 and 65535";
  }
  if (!Number.isInteger(cfg.adminPort) || cfg.adminPort < 1 || cfg.adminPort > 65535) {
    return "Admin shutdown port must be between 1 and 65535";
  }
  if (cfg.ajpEnabled && (!Number.isInteger(cfg.ajpPort) || cfg.ajpPort < 1 || cfg.ajpPort > 65535)) {
    return "AJP port must be between 1 and 65535";
  }
  if (cfg.sslEnabled && (!Number.isInteger(cfg.sslPort) || cfg.sslPort < 1 || cfg.sslPort > 65535)) {
    return "SSL port must be between 1 and 65535";
  }
  if (!Number.isInteger(cfg.cacheMaxSize) || cfg.cacheMaxSize < 1024) {
    return "Cache max size must be at least 1024 KB";
  }
  return null;
}

export function formatAppUrl(cfg: SmartTomcatConfig): string {
  const ctx = normalizeContextPath(cfg.contextPath);
  const suffix = ctx === "/" ? "/" : `${ctx}/`;
  return cfg.sslEnabled
    ? `https://localhost:${cfg.sslPort}${suffix}`
    : `http://localhost:${cfg.httpPort}${suffix}`;
}

export function isRunConfigMode(): boolean {
  if (typeof window === "undefined") return false;
  if (window.openidea?.runConfig) return true;
  try {
    return new URLSearchParams(window.location.search).get("openidea") === "run-config";
  } catch {
    return false;
  }
}

export function formatJdkOptionTag(
  jdk: DetectedJdk,
  labels: { project: string; module: string; auto: string; openIdea: string },
): string {
  if (jdk.source === "project-module") {
    return jdk.isProjectDefault ? ` [${labels.module}]` : ` [${labels.module}]`;
  }
  if (jdk.source === "project-auto") {
    return ` [${labels.auto}]`;
  }
  if (jdk.isProjectDefault) {
    return ` [${labels.project}]`;
  }
  if (jdk.source.startsWith("openidea")) {
    return ` [${labels.openIdea}]`;
  }
  return "";
}

function parseParamBool(raw: string | undefined, fallback: boolean): boolean {
  if (raw == null || raw.trim() === "") return fallback;
  const v = raw.trim().toLowerCase();
  if (v === "true" || v === "1" || v === "yes") return true;
  if (v === "false" || v === "0" || v === "no") return false;
  return fallback;
}

function parseParamNum(raw: string | undefined, fallback: number): number {
  if (raw == null || raw.trim() === "") return fallback;
  const n = Number(raw);
  return Number.isFinite(n) ? n : fallback;
}

export function configFromRunConfigSnapshot(
  snap: RunConfigFormSnapshot,
  existingConfigs: SmartTomcatConfig[],
  servers: TomcatServer[],
  defaults: {
    httpPort: number;
    adminPort: number;
    vmOptions: string;
    openBrowser: boolean;
    beforeLaunchBuild: BeforeLaunchBuild;
    allowLinking?: boolean;
    cacheMaxSize?: number;
  },
  detectedWebapps: Array<{
    deploymentDir: string;
    modulePath: string;
    suggestedContextPath: string;
  }> = [],
): SmartTomcatConfig {
  const rawId = snap.id || "";
  const stripped = rawId.startsWith("plugin:")
    ? rawId.split(":").slice(2).join(":")
    : rawId;
  const matched = existingConfigs.find(
    (c) => c.id === rawId || c.id === stripped || `cfg-${c.id}` === stripped,
  );
  const p = snap.params ?? {};
  const defaultServerId = servers.find((s) => s.isDefault)?.id ?? servers[0]?.id ?? "";
  const firstWebapp = detectedWebapps[0];

  let extraClasspath: string[] = matched?.extraClasspath ?? [];
  if (typeof p.extraClasspath === "string") {
    const trimmed = p.extraClasspath.trim();
    if (!trimmed) {
      extraClasspath = [];
    } else {
      try {
        const parsed = JSON.parse(trimmed);
        if (Array.isArray(parsed)) {
          extraClasspath = parsed.map((x) => String(x).trim()).filter(Boolean);
        }
      } catch {
        extraClasspath = trimmed
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter(Boolean);
      }
    }
  }

  let envVars: Record<string, string> = matched?.envVars ? { ...matched.envVars } : {};
  if (typeof p.envVars === "string") {
    const trimmed = p.envVars.trim();
    if (!trimmed) {
      envVars = {};
    } else {
      try {
        const parsed = JSON.parse(trimmed) as Record<string, unknown>;
        if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
          envVars = Object.fromEntries(
            Object.entries(parsed).map(([k, v]) => [k, String(v ?? "")]),
          );
        }
      } catch {
        // Keep fallback envVars if invalid JSON
      }
    }
  }
  if (snap.env && Object.keys(snap.env).length > 0 && !p.envVars) {
    envVars = { ...envVars, ...snap.env };
  }

  const rawBefore = p.beforeLaunchBuild ?? matched?.beforeLaunchBuild ?? defaults.beforeLaunchBuild;
  const beforeLaunchBuild: BeforeLaunchBuild =
    rawBefore === "none" ||
    rawBefore === "maven-compile" ||
    rawBefore === "gradle-classes" ||
    rawBefore === "auto"
      ? rawBefore
      : "auto";

  const pickedServerId = p.serverId ?? matched?.serverId ?? defaultServerId;
  const validServerId = servers.some((s) => s.id === pickedServerId)
    ? pickedServerId
    : defaultServerId;

  return {
    id: matched?.id ?? (stripped || "tomcat-run"),
    name: snap.name || matched?.name || "SmartTomcat",
    projectRoot: snap.projectRoot ?? p.projectRoot ?? matched?.projectRoot ?? "",
    serverId: validServerId,
    catalinaBase: p.catalinaBase ?? matched?.catalinaBase ?? "",
    deploymentDir:
      p.deploymentDir ??
      matched?.deploymentDir ??
      firstWebapp?.deploymentDir ??
      "src/main/webapp",
    modulePath: p.modulePath ?? matched?.modulePath ?? firstWebapp?.modulePath ?? ".",
    contextPath: normalizeContextPath(
      p.contextPath ?? matched?.contextPath ?? firstWebapp?.suggestedContextPath ?? "/",
    ),
    httpPort: parseParamNum(p.httpPort, matched?.httpPort ?? defaults.httpPort),
    adminPort: parseParamNum(p.adminPort, matched?.adminPort ?? defaults.adminPort),
    ajpEnabled: parseParamBool(p.ajpEnabled, matched?.ajpEnabled ?? false),
    ajpPort: parseParamNum(p.ajpPort, matched?.ajpPort ?? 8009),
    sslEnabled: parseParamBool(p.sslEnabled, matched?.sslEnabled ?? false),
    sslPort: parseParamNum(p.sslPort, matched?.sslPort ?? 8443),
    sslKeystorePath: p.sslKeystorePath ?? matched?.sslKeystorePath ?? "",
    sslKeystorePass: p.sslKeystorePass ?? matched?.sslKeystorePass ?? "",
    uriEncoding: p.uriEncoding ?? matched?.uriEncoding ?? "UTF-8",
    vmOptions: p.vmOptions ?? matched?.vmOptions ?? defaults.vmOptions,
    envVars,
    passParentEnvs: parseParamBool(p.passParentEnvs, matched?.passParentEnvs ?? true),
    extraClasspath,
    contextXmlPath: p.contextXmlPath ?? matched?.contextXmlPath ?? "",
    reloadable: parseParamBool(p.reloadable, matched?.reloadable ?? true),
    allowLinking: parseParamBool(
      p.allowLinking,
      matched?.allowLinking ?? defaults.allowLinking ?? false,
    ),
    cachingAllowed: parseParamBool(p.cachingAllowed, matched?.cachingAllowed ?? true),
    cacheMaxSize: parseParamNum(
      p.cacheMaxSize,
      matched?.cacheMaxSize ?? defaults.cacheMaxSize ?? 102400,
    ),
    openBrowser: parseParamBool(p.openBrowser, matched?.openBrowser ?? defaults.openBrowser),
    deployTomcatApps: parseParamBool(p.deployTomcatApps, matched?.deployTomcatApps ?? false),
    cleanWorkDir: parseParamBool(p.cleanWorkDir, matched?.cleanWorkDir ?? false),
    includeProvided: parseParamBool(p.includeProvided, matched?.includeProvided ?? false),
    preserveCustomConf: parseParamBool(p.preserveCustomConf, matched?.preserveCustomConf ?? false),
    jreHome: p.jreHome ?? matched?.jreHome ?? "",
    beforeLaunchBuild,
  };
}

export function serializeConfigToParams(cfg: SmartTomcatConfig): Record<string, string> {
  return {
    projectRoot: cfg.projectRoot,
    serverId: cfg.serverId,
    catalinaBase: cfg.catalinaBase,
    deploymentDir: cfg.deploymentDir,
    modulePath: cfg.modulePath,
    contextPath: normalizeContextPath(cfg.contextPath),
    httpPort: String(cfg.httpPort),
    adminPort: String(cfg.adminPort),
    ajpEnabled: String(cfg.ajpEnabled),
    ajpPort: String(cfg.ajpPort),
    sslEnabled: String(cfg.sslEnabled),
    sslPort: String(cfg.sslPort),
    sslKeystorePath: cfg.sslKeystorePath,
    sslKeystorePass: cfg.sslKeystorePass,
    uriEncoding: cfg.uriEncoding,
    vmOptions: cfg.vmOptions,
    jreHome: cfg.jreHome,
    beforeLaunchBuild: cfg.beforeLaunchBuild,
    contextXmlPath: cfg.contextXmlPath,
    reloadable: String(cfg.reloadable),
    allowLinking: String(cfg.allowLinking),
    cachingAllowed: String(cfg.cachingAllowed),
    cacheMaxSize: String(cfg.cacheMaxSize),
    openBrowser: String(cfg.openBrowser),
    deployTomcatApps: String(cfg.deployTomcatApps),
    cleanWorkDir: String(cfg.cleanWorkDir),
    includeProvided: String(cfg.includeProvided),
    preserveCustomConf: String(cfg.preserveCustomConf),
    passParentEnvs: String(cfg.passParentEnvs),
    extraClasspath: JSON.stringify(cfg.extraClasspath),
    envVars: JSON.stringify(cfg.envVars),
  };
}

export const TOMCAT_DEBUG_ADAPTER_ID = "java-debug";

export interface RunConfigFormPatch extends Record<string, unknown> {
  command: string;
  debugAdapter: string;
  params: Record<string, string>;
}

export function buildRunConfigPatch(config: SmartTomcatConfig): RunConfigFormPatch {
  return {
    command: "java",
    debugAdapter: TOMCAT_DEBUG_ADAPTER_ID,
    params: serializeConfigToParams(config),
  };
}

function normalizeRelPosix(raw: string): string {
  const unified = raw.trim().replace(/\\/g, "/").replace(/\/+$/, "");
  return unified.startsWith("./") ? unified.slice(2) : unified;
}

export function inferModulePathForDeploymentDir(
  deploymentDir: string,
  detectedWebapps: Array<{ deploymentDir: string; modulePath: string }>,
  modulePaths: string[],
): string | null {
  const target = normalizeRelPosix(deploymentDir);
  if (!target) return null;

  const exactWebapp = detectedWebapps.find((w) => normalizeRelPosix(w.deploymentDir) === target);
  if (exactWebapp) {
    return exactWebapp.modulePath;
  }

  let bestMod: string | null = null;
  let bestLen = -1;
  for (const mod of modulePaths) {
    const cleanMod = normalizeRelPosix(mod);
    if (!cleanMod || cleanMod === ".") {
      if (bestLen < 0) {
        bestMod = ".";
        bestLen = 0;
      }
      continue;
    }
    if (target === cleanMod || target.startsWith(`${cleanMod}/`)) {
      if (cleanMod.length > bestLen) {
        bestMod = mod;
        bestLen = cleanMod.length;
      }
    }
  }
  return bestMod;
}

export function parseExtraClasspathText(raw: string): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const line of raw.split(/\r?\n/)) {
    for (const semiPart of line.split(";")) {
      const part = semiPart.trim();
      if (!part) continue;
      // Split on ':' except Windows drive-letter prefixes like C:\ or D:/
      let cur = "";
      for (let i = 0; i < part.length; i++) {
        const ch = part[i];
        if (ch === ":") {
          const isDrive =
            cur.length === 1 &&
            /[a-zA-Z]/.test(cur) &&
            (part[i + 1] === "\\" || part[i + 1] === "/");
          if (isDrive) {
            cur += ch;
          } else {
            const candidate = cur.trim();
            if (candidate && !seen.has(candidate)) {
              seen.add(candidate);
              out.push(candidate);
            }
            cur = "";
          }
        } else {
          cur += ch;
        }
      }
      const tail = cur.trim();
      if (tail && !seen.has(tail)) {
        seen.add(tail);
        out.push(tail);
      }
    }
  }
  return out;
}

export function formatExtraClasspathText(entries: string[]): string {
  const clean = entries.map((e) => e.trim()).filter(Boolean);
  if (clean.length === 0) return "";
  const sep = clean.some((e) => e.includes("\\") || /^[a-zA-Z]:/.test(e)) ? ";" : ":";
  return clean.join(sep);
}
