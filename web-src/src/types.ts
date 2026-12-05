export type BeforeLaunchBuild = "auto" | "none" | "maven-compile" | "gradle-classes";

export interface TomcatServer {
  id: string;
  name: string;
  tomcatHome: string;
  version: string;
  majorVersion: number;
  isTomee: boolean;
  defaultHttpPort: number;
  defaultAdminPort: number;
  isDefault: boolean;
}

export interface SmartTomcatConfig {
  id: string;
  name: string;
  projectRoot: string;
  serverId: string;
  catalinaBase: string;
  deploymentDir: string;
  modulePath: string;
  contextPath: string;
  httpPort: number;
  adminPort: number;
  ajpEnabled: boolean;
  ajpPort: number;
  sslPort: number;
  sslEnabled: boolean;
  sslKeystorePath: string;
  sslKeystorePass: string;
  uriEncoding: string;
  vmOptions: string;
  envVars: Record<string, string>;
  passParentEnvs: boolean;
  extraClasspath: string[];
  contextXmlPath: string;
  reloadable: boolean;
  allowLinking: boolean;
  cachingAllowed: boolean;
  cacheMaxSize: number;
  openBrowser: boolean;
  deployTomcatApps: boolean;
  cleanWorkDir: boolean;
  includeProvided: boolean;
  preserveCustomConf: boolean;
  jreHome: string;
  beforeLaunchBuild: BeforeLaunchBuild;
}

export interface DetectedWebapp {
  modulePath: string;
  moduleName: string;
  moduleKey: string;
  deploymentDir: string;
  suggestedContextPath: string;
  buildTool: string;
  hasWebXml: boolean;
  packaging: string;
}

export interface DetectedJdk {
  name: string;
  home: string;
  version: string;
  majorVersion: number;
  vendor: string;
  source: string;
  isProjectDefault: boolean;
}

export interface RunningSession {
  operationId: string;
  configId: string;
  configName: string;
  projectRoot: string;
  httpPort: number;
  adminPort: number;
  sslEnabled: boolean;
  sslPort: number;
  contextPath: string;
  debug: boolean;
  url: string;
}

export interface ConfigPreview {
  serverXml: string;
  contextXml: string;
  contextFileName: string;
  catalinaBase: string;
  classesDirs: string[];
  jarFiles: string[];
  missingArtifacts: string[];
  portsSummary: string;
}

export interface LogsResult {
  files: string[];
  selectedFile: string;
  content: string;
}

export interface UiSnapshot {
  projectRoot: string;
  projectName: string;
  buildTool: string;
  servers: TomcatServer[];
  configs: SmartTomcatConfig[];
  sessions: RunningSession[];
  detectedJdks: DetectedJdk[];
  detectedWebapps: DetectedWebapp[];
  modulePaths: string[];
  previews: Record<string, ConfigPreview>;
  pluginDir: string;
  defaults: {
    httpPort: number;
    adminPort: number;
    vmOptions: string;
    openBrowser: boolean;
    beforeLaunchBuild: BeforeLaunchBuild;
    allowLinking?: boolean;
    cacheMaxSize?: number;
  };
}

export interface InitPayload {
  op: "init";
  locale: string;
  pending: { tab?: string; extra?: Record<string, unknown> } | null;
  snapshot: UiSnapshot;
}

export type TabKey = "config" | "servers" | "preview" | "logs";

export const EMPTY_SNAPSHOT: UiSnapshot = {
  projectRoot: "",
  projectName: "",
  buildTool: "",
  servers: [],
  configs: [],
  sessions: [],
  detectedJdks: [],
  detectedWebapps: [],
  modulePaths: ["."],
  previews: {},
  pluginDir: "",
  defaults: {
    httpPort: 8080,
    adminPort: 8005,
    vmOptions: "-Dfile.encoding=UTF-8",
    openBrowser: false,
    beforeLaunchBuild: "auto",
    allowLinking: false,
    cacheMaxSize: 102400,
  },
};
