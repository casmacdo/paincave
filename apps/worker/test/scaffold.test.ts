import { env, exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

import { resolveAuthSecret } from "../src/lib/better-auth";
import type { WorkerEnv } from "../src/lib/types";

interface CreatedTokenResponse {
  token: string;
  token_hash: string;
  label: string;
  scope: "bridge" | "importer" | "mcp";
}

interface DeviceTokenListResponse {
  tokens: Array<{
    token_hash: string;
    label: string;
    scope: "bridge" | "importer" | "mcp";
  }>;
}

describe("Worker scaffold in workerd", () => {
  it("serves static assets with security headers", async () => {
    const response = await exports.default.fetch("https://paincave.test/");
    expect(response.status).toBe(200);
    expect(response.headers.get("content-security-policy")).not.toBeNull();
    expect(response.headers.get("strict-transport-security")).toBe(
      "max-age=31536000; includeSubDomains",
    );
    expect(response.headers.get("referrer-policy")).toBe(
      "strict-origin-when-cross-origin",
    );
    expect(response.headers.get("x-content-type-options")).toBe("nosniff");
    expect(response.headers.get("x-frame-options")).toBe("DENY");
  });

  it("returns 204 for body-less POST and DELETE mutations", async () => {
    const post = await exports.default.fetch(
      new Request("https://paincave.test/__bodyless", { method: "POST" }),
    );
    const del = await exports.default.fetch(
      new Request("https://paincave.test/__bodyless", { method: "DELETE" }),
    );
    expect(post.status).toBe(204);
    expect(del.status).toBe(204);
  });

  it("fails closed when auth secrets are unavailable", () => {
    const noSecret = {
      BETTER_AUTH_SECRET: undefined,
      SESSION_SIGNING_SECRET: undefined,
    };
    expect(resolveAuthSecret(noSecret as WorkerEnv)).toBeNull();
  });

  it("starts Google social sign-in in workerd", async () => {
    const response = await exports.default.fetch(
      new Request("https://paincave.test/api/auth/sign-in/social", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Origin: "https://paincave.test",
        },
        body: JSON.stringify({
          provider: "google",
          callbackURL: "/",
          errorCallbackURL: "/",
        }),
      }),
    );
    expect(response.status).toBe(200);
    const body = await response.json();
    expect(typeof body).toBe("object");
  });

  it("blocks cross-origin mutations", async () => {
    const response = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/auth/local-preview", {
        method: "POST",
        headers: { Origin: "https://evil.example" },
      }),
    );
    expect(response.status).toBe(403);
  });

  it("supports local preview and device token lifecycle", async () => {
    const login = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/auth/local-preview", {
        method: "POST",
      }),
    );
    expect(login.status).toBe(200);
    const cookie = login.headers
      .get("set-cookie")
      ?.split(";")[0];
    expect(cookie).toMatch(/^better-auth\.session_token=/);

    const created = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/auth/tokens", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Cookie: cookie ?? "",
        },
        body: JSON.stringify({ label: "Basement bridge", scope: "bridge" }),
      }),
    );
    expect(created.status).toBe(200);
    const createdBody = await created.json<CreatedTokenResponse>();
    expect(createdBody).toMatchObject({
      label: "Basement bridge",
      scope: "bridge",
    });
    expect(typeof createdBody.token).toBe("string");

    const list = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/auth/tokens", {
        headers: { Cookie: cookie ?? "" },
      }),
    );
    expect(list.status).toBe(200);
    const listBody = await list.json<DeviceTokenListResponse>();
    expect(listBody.tokens).toHaveLength(1);

    const deleted = await exports.default.fetch(
      new Request(
        `http://127.0.0.1:8787/api/auth/tokens/${encodeURIComponent(createdBody.token_hash)}`,
        {
          method: "DELETE",
          headers: { Cookie: cookie ?? "" },
        },
      ),
    );
    expect(deleted.status).toBe(200);
  });

  it("serves health and version endpoints with security headers", async () => {
    const health = await exports.default.fetch("https://paincave.test/api/health");
    expect(health.status).toBe(200);
    expect(await health.json()).toMatchObject({ ok: true, status: "ok" });
    expect(health.headers.get("referrer-policy")).toBe("strict-origin-when-cross-origin");

    const version = await exports.default.fetch("https://paincave.test/api/version");
    expect(version.status).toBe(200);
    expect(await version.json()).toMatchObject({ app_env: "development", build_sha: "test" });
  });

  it("reports an isolated DO namespace", async () => {
    const stubA = env.USER_VAULT.get(env.USER_VAULT.idFromName("user-a"));
    const stubB = env.USER_VAULT.get(env.USER_VAULT.idFromName("user-b"));
    const [healthA, healthB] = await Promise.all([
      stubA.fetch("https://vault.local/health"),
      stubB.fetch("https://vault.local/health"),
    ]);
    expect(healthA.status).toBe(200);
    expect(healthB.status).toBe(200);
  });
});
