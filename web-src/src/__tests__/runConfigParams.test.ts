import { describe, expect, it } from "vitest";
import {
  TOMCAT_DEBUG_ADAPTER_ID,
  buildRunConfigPatch,
  configFromRunConfigSnapshot,
  formatExtraClasspathText,
  inferModulePathForDeploymentDir,
  parseExtraClasspathText,
  serializeConfigToParams,
  type RunConfigFormSnapshot,
} from "../bridge";
import { DEMO_SNAPSHOT } from "../demoSnapshot";

describe("runConfig snapshot param conversion", () => {
  it("round-trips SmartTomcatConfig through RunConfigFormSnapshot.params", () => {
    const sample = {
      ...DEMO_SNAPSHOT.configs[0],
      httpPort: 9080,
      adminPort: 9005,
      ajpEnabled: true,
      ajpPort: 9009,
      sslEnabled: true,
      sslPort: 9443,
      jreHome: "/Library/Java/JavaVirtualMachines/liberica-jdk-21.jdk/Contents/Home",
      extraClasspath: ["/libs/a.jar", "/libs/b.jar"],
      envVars: { SPRING_PROFILES_ACTIVE: "prod", TZ: "UTC" },
    };

    const params = serializeConfigToParams(sample);
    const snap: RunConfigFormSnapshot = {
      id: "plugin:ruyimg.smart-tomcat:tomcat-run:custom",
      name: "Prod Shop",
      kind: "plugin:ruyimg.smart-tomcat:tomcat-run",
      typeId: "tomcat-run",
      command: "java",
      args: [],
      cwd: null,
      env: {},
      params,
      debugAdapter: "java-debug",
      isTest: false,
      allowParallel: false,
      emulateTerminal: false,
      stopCommand: null,
      detected: false,
      template: false,
      projectRoot: "/workspace/shop-web",
    };

    const parsed = configFromRunConfigSnapshot(
      snap,
      [],
      DEMO_SNAPSHOT.servers,
      DEMO_SNAPSHOT.defaults,
      DEMO_SNAPSHOT.detectedWebapps,
    );

    expect(parsed.name).toBe("Prod Shop");
    expect(parsed.httpPort).toBe(9080);
    expect(parsed.adminPort).toBe(9005);
    expect(parsed.ajpEnabled).toBe(true);
    expect(parsed.sslEnabled).toBe(true);
    expect(parsed.jreHome).toBe(sample.jreHome);
    expect(parsed.extraClasspath).toEqual(["/libs/a.jar", "/libs/b.jar"]);
    expect(parsed.envVars).toEqual({ SPRING_PROFILES_ACTIVE: "prod", TZ: "UTC" });
  });

  it("builds RunConfig patch with OpenIDEA java-debug adapter ID", () => {
    const sample = DEMO_SNAPSHOT.configs[0];
    const patch = buildRunConfigPatch(sample);

    expect(patch.command).toBe("java");
    expect(patch.debugAdapter).toBe(TOMCAT_DEBUG_ADAPTER_ID);
    expect(["java-debug", "kotlin-debug-adapter"]).toContain(patch.debugAdapter);
    expect(patch.params).toEqual(serializeConfigToParams(sample));
  });

  it("infers module path from deploymentDir and round-trips extraClasspath text", () => {
    expect(
      inferModulePathForDeploymentDir(
        "apps/enterprise-admin-portal-console/src/main/webapp",
        DEMO_SNAPSHOT.detectedWebapps,
        DEMO_SNAPSHOT.modulePaths,
      ),
    ).toBe("apps/enterprise-admin-portal-console");

    expect(
      inferModulePathForDeploymentDir(
        "./services/order-service-api/web",
        [],
        DEMO_SNAPSHOT.modulePaths,
      ),
    ).toBe("services/order-service-api");

    expect(parseExtraClasspathText("/opt/a.jar:libs/classes:/opt/a.jar")).toEqual([
      "/opt/a.jar",
      "libs/classes",
    ]);
    expect(parseExtraClasspathText("C:\\libs\\a.jar;D:\\extra\\classes")).toEqual([
      "C:\\libs\\a.jar",
      "D:\\extra\\classes",
    ]);
    expect(formatExtraClasspathText(["/opt/a.jar", "libs/classes"])).toBe(
      "/opt/a.jar:libs/classes",
    );
    expect(formatExtraClasspathText(["C:\\libs\\a.jar", "D:\\extra\\classes"])).toBe(
      "C:\\libs\\a.jar;D:\\extra\\classes",
    );
  });

  it("flushes discrete selection toggles immediately and debounces continuous typing", async () => {
    const { shouldFlushPatchImmediately } = await import("../components/RunConfigFormApp");
    expect(shouldFlushPatchImmediately({ serverId: "srv-2" })).toBe(true);
    expect(shouldFlushPatchImmediately({ beforeLaunchBuild: "maven-compile" })).toBe(true);
    expect(shouldFlushPatchImmediately({ reloadable: false })).toBe(true);
    expect(shouldFlushPatchImmediately({ sslEnabled: true })).toBe(true);
    expect(shouldFlushPatchImmediately({ contextPath: "/shop" })).toBe(false);
    expect(shouldFlushPatchImmediately({ vmOptions: "-Xmx1024m" })).toBe(false);
    expect(shouldFlushPatchImmediately({ httpPort: 8081 })).toBe(false);
    expect(shouldFlushPatchImmediately({ extraClasspath: ["a.jar"] })).toBe(false);
  });
});
