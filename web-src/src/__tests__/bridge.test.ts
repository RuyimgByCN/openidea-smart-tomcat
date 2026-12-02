import { describe, expect, it } from "vitest";
import { BridgeClient } from "../bridge";

describe("BridgeClient", () => {
  it("resolves standalone init fallback when host is unavailable", async () => {
    const client = new BridgeClient(null);
    expect(client.isHosted).toBe(false);
    const init = await client.requestInit();
    expect(init.op).toBe("init");
    expect(init.snapshot.configs.length).toBeGreaterThan(0);
  });

  it("handles RPC request/response roundtrip against mock host", async () => {
    let incoming: ((raw: string) => void) | null = null;
    const posted: string[] = [];
    const client = new BridgeClient({
      postMessage: (text) => {
        posted.push(text);
        const req = JSON.parse(text) as { op: string; id?: number; method?: string };
        if (req.op === "rpc" && req.id !== undefined) {
          incoming?.(JSON.stringify({ op: "rpc-result", id: req.id, ok: true, data: { ok: 42 } }));
        }
      },
      onMessage: (fn) => {
        incoming = fn;
      },
    });

    const data = await client.rpc<{ ok: number }>("getSnapshot");
    expect(data.ok).toBe(42);
    expect(posted.length).toBe(1);
  });
});
