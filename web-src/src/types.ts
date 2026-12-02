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
  };
}

export interface InitPayload {
  op: "init";
  locale: string;
  pending: { tab?: string; extra?: Record<string, unknown> } | null;
  snapshot: UiSnapshot;
}

export type TabKey = "config" | "servers" | "preview" | "logs";

export const DEMO_SNAPSHOT: UiSnapshot = {
  projectRoot: "/workspace/shop-web",
  projectName: "shop-web",
  buildTool: "maven",
  servers: [
    {
      id: "srv-demo-10",
      name: "Tomcat 10.1.28",
      tomcatHome: "/opt/homebrew/opt/tomcat/libexec",
      version: "10.1.28.0",
      majorVersion: 10,
      isTomee: false,
      defaultHttpPort: 8080,
      defaultAdminPort: 8005,
      isDefault: true,
    },
  ],
  configs: [
    {
      id: "cfg-1",
      name: "SmartTomcat: shop-web",
      projectRoot: "/workspace/shop-web",
      serverId: "srv-demo-10",
      catalinaBase: "",
      deploymentDir: "src/main/webapp",
      modulePath: ".",
      contextPath: "/shop",
      httpPort: 8080,
      adminPort: 8005,
      ajpEnabled: false,
      ajpPort: 8009,
      sslPort: 8443,
      sslEnabled: false,
      sslKeystorePath: "",
      sslKeystorePass: "",
      uriEncoding: "UTF-8",
      vmOptions: "-Dfile.encoding=UTF-8 -Xmx512m",
      envVars: { SPRING_PROFILES_ACTIVE: "dev" },
      passParentEnvs: true,
      extraClasspath: [],
      contextXmlPath: "",
      reloadable: true,
      allowLinking: false,
      cachingAllowed: true,
      cacheMaxSize: 102400,
      openBrowser: true,
      deployTomcatApps: false,
      cleanWorkDir: false,
      includeProvided: false,
      preserveCustomConf: false,
      jreHome: "",
      beforeLaunchBuild: "auto",
    },
    {
      id: "cfg-2",
      name: "SmartTomcat: order-service-api",
      projectRoot: "/workspace/shop-web",
      serverId: "srv-demo-10",
      catalinaBase: "",
      deploymentDir: "services/order-service-api/src/main/webapp",
      modulePath: "services/order-service-api",
      contextPath: "/order-api",
      httpPort: 8081,
      adminPort: 8006,
      ajpEnabled: false,
      ajpPort: 8010,
      sslPort: 8444,
      sslEnabled: false,
      sslKeystorePath: "",
      sslKeystorePass: "",
      uriEncoding: "UTF-8",
      vmOptions: "-Dfile.encoding=UTF-8 -Xmx512m",
      envVars: { SERVER_ROLE: "orders" },
      passParentEnvs: true,
      extraClasspath: [],
      contextXmlPath: "",
      reloadable: true,
      allowLinking: false,
      cachingAllowed: true,
      cacheMaxSize: 102400,
      openBrowser: true,
      deployTomcatApps: false,
      cleanWorkDir: false,
      includeProvided: false,
      preserveCustomConf: false,
      jreHome: "",
      beforeLaunchBuild: "auto",
    },
    {
      id: "cfg-3",
      name: "SmartTomcat: enterprise-admin-portal-console",
      projectRoot: "/workspace/shop-web",
      serverId: "srv-demo-10",
      catalinaBase: "",
      deploymentDir: "apps/enterprise-admin-portal-console/src/main/webapp",
      modulePath: "apps/enterprise-admin-portal-console",
      contextPath: "/admin-portal",
      httpPort: 8082,
      adminPort: 8007,
      ajpEnabled: true,
      ajpPort: 8011,
      sslPort: 8445,
      sslEnabled: true,
      sslKeystorePath: "",
      sslKeystorePass: "",
      uriEncoding: "UTF-8",
      vmOptions: "-Dfile.encoding=UTF-8 -Xmx1024m",
      envVars: { ADMIN_MODE: "strict", LOG_LEVEL: "DEBUG" },
      passParentEnvs: true,
      extraClasspath: ["/workspace/shared/legacy-connector.jar"],
      contextXmlPath: "",
      reloadable: true,
      allowLinking: false,
      cachingAllowed: true,
      cacheMaxSize: 102400,
      openBrowser: true,
      deployTomcatApps: false,
      cleanWorkDir: false,
      includeProvided: false,
      preserveCustomConf: false,
      jreHome: "",
      beforeLaunchBuild: "auto",
    },
  ],
  sessions: [],
  detectedJdks: [
    {
      name: "Temurin 21.0.5",
      home: "/Library/Java/JavaVirtualMachines/temurin-21.jdk/Contents/Home",
      version: "21.0.5",
      majorVersion: 21,
      vendor: "Temurin",
      source: "project",
      isProjectDefault: true,
    },
    {
      name: "Corretto 1.8.0_402",
      home: "/Library/Java/JavaVirtualMachines/amazon-corretto-8.jdk/Contents/Home",
      version: "1.8.0_402",
      majorVersion: 8,
      vendor: "Corretto",
      source: "openidea-added",
      isProjectDefault: false,
    },
  ],
  detectedWebapps: [
    {
      modulePath: ".",
      moduleName: "shop-web",
      moduleKey: "com.example:shop-web",
      deploymentDir: "src/main/webapp",
      suggestedContextPath: "/shop-web",
      buildTool: "maven",
      hasWebXml: true,
      packaging: "war",
    },
    {
      modulePath: "services/order-service-api",
      moduleName: "order-service-api",
      moduleKey: "com.example:order-service-api",
      deploymentDir: "services/order-service-api/src/main/webapp",
      suggestedContextPath: "/order-api",
      buildTool: "maven",
      hasWebXml: true,
      packaging: "war",
    },
    {
      modulePath: "apps/enterprise-admin-portal-console",
      moduleName: "enterprise-admin-portal-console",
      moduleKey: "com.example:enterprise-admin-portal-console",
      deploymentDir: "apps/enterprise-admin-portal-console/src/main/webapp",
      suggestedContextPath: "/admin-portal",
      buildTool: "maven",
      hasWebXml: true,
      packaging: "war",
    },
  ],
  modulePaths: [".", "services/order-service-api", "apps/enterprise-admin-portal-console"],
  previews: {
    "cfg-1": {
      serverXml: "",
      contextXml:
        '<Context docBase="/workspace/shop-web/src/main/webapp" reloadable="true" path="/shop">\n  <Resources className="org.apache.catalina.webresources.StandardRoot" cachingAllowed="true" cacheMaxSize="102400">\n    <PreResources className="org.apache.catalina.webresources.DirResourceSet" base="/workspace/shop-web/target/classes" webAppMount="/WEB-INF/classes" />\n  </Resources>\n</Context>',
      contextFileName: "shop.xml",
      catalinaBase: "/Users/demo/.openidea/plugins/ruyimg.smart-tomcat/catalina-base/shop",
      classesDirs: ["/workspace/shop-web/target/classes"],
      jarFiles: [],
      missingArtifacts: [],
      portsSummary: 'Admin Shutdown Port: 8005 (command="SHUTDOWN")\nHTTP Connector Port: 8080 (URIEncoding="UTF-8")',
    },
  },
  pluginDir: "/Users/demo/.openidea/plugins/ruyimg.smart-tomcat",
  defaults: {
    httpPort: 8080,
    adminPort: 8005,
    vmOptions: "-Dfile.encoding=UTF-8",
    openBrowser: false,
    beforeLaunchBuild: "auto",
  },
};
