import { describe, expect, it } from "vitest";
import {
  configFromRunConfigSnapshot,
  serializeConfigToParams,
  type RunConfigFormSnapshot,
} from "../bridge";
import { DEMO_SNAPSHOT } from "../types";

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
      debugAdapter: "java",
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
});
