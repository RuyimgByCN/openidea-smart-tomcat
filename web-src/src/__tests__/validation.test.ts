import { describe, expect, it } from "vitest";
import { formatAppUrl, normalizeContextPath, validateConfigForm } from "../bridge";
import { DEMO_SNAPSHOT } from "../demoSnapshot";

describe("SmartTomcat UI validation and URL helpers", () => {
  it("normalizes context paths consistently", () => {
    expect(normalizeContextPath("")).toBe("/");
    expect(normalizeContextPath("/")).toBe("/");
    expect(normalizeContextPath("demo/")).toBe("/demo");
    expect(normalizeContextPath("/api/v1/")).toBe("/api/v1");
  });

  it("validates required fields, ports, and cache size bounds", () => {
    const valid = DEMO_SNAPSHOT.configs[0]!;
    const servers = DEMO_SNAPSHOT.servers;
    expect(validateConfigForm(valid, servers)).toBeNull();
    expect(validateConfigForm({ ...valid, httpPort: 0 }, servers)).not.toBeNull();
    expect(validateConfigForm({ ...valid, adminPort: 70000 }, servers)).not.toBeNull();
    expect(validateConfigForm({ ...valid, ajpEnabled: true, ajpPort: 0 }, servers)).not.toBeNull();
    expect(validateConfigForm({ ...valid, cacheMaxSize: 512 }, servers)).not.toBeNull();
    expect(validateConfigForm({ ...valid, name: "  " }, servers)).not.toBeNull();
    expect(
      validateConfigForm({ ...valid, catalinaBase: servers[0]!.tomcatHome }, servers),
    ).not.toBeNull();
    expect(
      validateConfigForm({ ...valid, catalinaBase: `${servers[0]!.tomcatHome}/sub` }, servers),
    ).not.toBeNull();
  });

  it("formats HTTP and HTTPS application URLs", () => {
    const cfg = DEMO_SNAPSHOT.configs[0]!;
    expect(formatAppUrl(cfg)).toBe("http://localhost:8080/shop/");
    expect(formatAppUrl({ ...cfg, contextPath: "/" })).toBe("http://localhost:8080/");
    expect(formatAppUrl({ ...cfg, sslEnabled: true, sslPort: 8443 })).toBe(
      "https://localhost:8443/shop/",
    );
  });
});
