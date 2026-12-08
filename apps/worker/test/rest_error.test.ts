import { env } from "cloudflare:workers";
import { Hono } from "hono";
import { describe, expect, it } from "vitest";

import type { WorkerEnv } from "../src/lib/types";
import {
  AppError,
  installAppErrorHandler,
} from "../src/services/errors";

describe("REST error handling", () => {
  it("sanitizes 500 responses and preserves Set-Cookie", async () => {
    const app = new Hono<{ Bindings: WorkerEnv }>();
    installAppErrorHandler(app);
    app.get("/__rest_error", () => {
      const headers = new Headers();
      headers.set("Set-Cookie", "session=preserved; Path=/; HttpOnly");
      throw new AppError(
        500,
        "Sensitive database password and internal SQL",
        headers,
      );
    });

    const response = await app.fetch(
      new Request("http://127.0.0.1:8787/__rest_error", {
        headers: { "X-Request-ID": "rest-test-request" },
      }),
      env,
    );
    expect(response.status).toBe(500);
    expect(response.headers.get("set-cookie")).toContain("session=preserved");
    expect(response.headers.get("x-request-id")).toBe("rest-test-request");
    const body = await response.text();
    expect(body).not.toContain("Sensitive");
    expect(body).not.toContain("SQL");
    expect(body).toContain("Internal server error");
  });
});
