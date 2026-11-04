import { afterEach, describe, it, expect, vi } from "vitest";
import { api, mutate, setCsrf, ApiError } from "./api";
afterEach(() => vi.unstubAllGlobals());
describe("API security contract", () => {
  it("uses same-origin cookies and sends CSRF on mutation", async () => {
    const fetcher = vi
      .fn()
      .mockResolvedValue(new Response('{"ok":true}', { status: 200 }));
    vi.stubGlobal("fetch", fetcher);
    setCsrf("token-value");
    await mutate("/settings", { sample_seconds: 3 });
    const [url, options] = fetcher.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/v1/settings");
    expect(options.credentials).toBe("same-origin");
    expect(new Headers(options.headers).get("X-CSRF-Token")).toBe(
      "token-value",
    );
  });
  it("preserves machine-readable backend errors", async () => {
    vi.stubGlobal(
      "fetch",
      vi
        .fn()
        .mockResolvedValue(
          new Response(
            '{"error":{"code":"helper_denied","message":"OS grant required"}}',
            { status: 403 },
          ),
        ),
    );
    await expect(api("/operations")).rejects.toMatchObject({
      status: 403,
      code: "helper_denied",
      message: "OS grant required",
    } satisfies Partial<ApiError>);
  });
});
