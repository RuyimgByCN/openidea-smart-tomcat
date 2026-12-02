import { DEMO_SNAPSHOT, type InitPayload, type SmartTomcatConfig } from "./types";

export interface OpenIdeaTheme {
  dark: boolean;
  vars: Record<string, string>;
}

export interface OpenIdeaApi {
  postMessage: (text: string) => void;
  onMessage: (fn: (text: string) => void) => void;
  theme?: OpenIdeaTheme | null;
  onThemeChange?: (fn: (theme: OpenIdeaTheme) => void) => void;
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
      return Promise.resolve({
        op: "init",
        locale: "en",
        pending: null,
        snapshot: DEMO_SNAPSHOT,
      });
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

export function validateConfigForm(cfg: SmartTomcatConfig): string | null {
  if (!cfg.name.trim()) return "Configuration name is required";
  if (!cfg.deploymentDir.trim()) return "Deployment directory is required";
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
