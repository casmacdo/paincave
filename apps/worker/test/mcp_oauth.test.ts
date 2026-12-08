import { exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

async function login(): Promise<string> {
  const response = await exports.default.fetch(
    new Request("http://127.0.0.1:8787/api/auth/local-preview", {
      method: "POST",
    }),
  );
  expect(response.status).toBe(200);
  const cookie = response.headers.get("set-cookie")?.split(";")[0];
  expect(cookie).toMatch(/^better-auth\.session_token=/);
  return cookie ?? "";
}

async function sha256Base64Url(value: string): Promise<string> {
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(value),
  );
  let binary = "";
  for (const byte of new Uint8Array(digest)) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary)
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/u, "");
}

describe("MCP OAuth 2.1", () => {
  it("serves discovery and enforces DCR CR/LF and consent CSRF", async () => {
    const protectedResource = await exports.default.fetch(
      new Request("https://paincave.test/.well-known/oauth-protected-resource"),
    );
    expect(protectedResource.status).toBe(200);
    const protectedBody = await protectedResource.json<{
      resource: string;
      authorization_servers: string[];
    }>();
    expect(protectedBody.resource).toBe("https://paincave.test/mcp");
    expect(protectedBody.authorization_servers).toEqual([
      "https://paincave.test",
    ]);

    const registration = await exports.default.fetch(
      new Request("https://paincave.test/oauth/register", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          client_name: "Workerd MCP Client",
          redirect_uris: ["https://client.example/cb"],
        }),
      }),
    );
    expect(registration.status).toBe(201);
    const registered = await registration.json<{
      client_id: string;
      redirect_uris: string[];
    }>();

    const badRegistration = await exports.default.fetch(
      new Request("https://paincave.test/oauth/register", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          client_name: "Injected",
          redirect_uris: ["https://client.example/cb\r\nX-Test: bad"],
        }),
      }),
    );
    expect(badRegistration.status).toBe(400);

    const cookie = await login();
    const verifier = "mobile-pkce-verifier-0123456789abcdefghijklmnopqrstuvwxyz";
    const challenge = await sha256Base64Url(verifier);
    const redirectUri = encodeURIComponent("https://client.example/cb");
    const authorizeUrl =
      `http://127.0.0.1:8787/oauth/authorize?response_type=code` +
      `&client_id=${registered.client_id}` +
      `&redirect_uri=${redirectUri}` +
      `&code_challenge=${challenge}` +
      `&code_challenge_method=S256` +
      `&scope=mcp%3Atools&state=workerd-state`;
    const authorize = await exports.default.fetch(
      new Request(authorizeUrl, {
        headers: { Cookie: cookie },
      }),
    );
    expect(authorize.status).toBe(200);
    const csp = authorize.headers.get("content-security-policy") ?? "";
    expect(csp).toContain("form-action 'self'");
    expect(csp).toContain("https://client.example");
    const html = await authorize.text();
    const csrfToken = html
      .split('name="csrf_token" value="')
      .at(1)
      ?.split('"')
      .at(0);
    expect(csrfToken).toBeTruthy();

    const form = new URLSearchParams({
      client_id: registered.client_id,
      redirect_uri: "https://client.example/cb",
      state: "workerd-state",
      code_challenge: challenge,
      code_challenge_method: "S256",
      scope: "mcp:tools",
      csrf_token: csrfToken ?? "",
    });
    const approved = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/oauth/authorize", {
        method: "POST",
        redirect: "manual",
        headers: {
          "Content-Type": "application/x-www-form-urlencoded",
          Cookie: cookie,
          Origin: "http://127.0.0.1:8787",
        },
        body: form.toString(),
      }),
    );
    const approvedBody = await approved.clone().text();
    expect(approved.status, approvedBody).toBe(302);
    const location = approved.headers.get("location");
    expect(location).toBeDefined();
    const code = new URL(location ?? "").searchParams.get("code");
    expect(code).toBeTruthy();

    const tokenResponse = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/oauth/token", {
        method: "POST",
        headers: { "Content-Type": "application/x-www-form-urlencoded" },
        body: new URLSearchParams({
          grant_type: "authorization_code",
          code: code ?? "",
          redirect_uri: "https://client.example/cb",
          client_id: registered.client_id,
          code_verifier: verifier,
        }).toString(),
      }),
    );
    expect(tokenResponse.status).toBe(200);
    const tokenBody = await tokenResponse.json<{
      access_token: string;
      refresh_token: string;
      token_type: string;
    }>();
    expect(tokenBody.token_type).toBe("Bearer");
    expect(tokenBody.access_token).toMatch(/^pcmcp_/);

    const mcp = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/mcp", {
        method: "POST",
        headers: {
          Accept: "application/json, text/event-stream",
          "Content-Type": "application/json",
          Authorization: `Bearer ${tokenBody.access_token}`,
        },
        body: JSON.stringify({
          jsonrpc: "2.0",
          id: 1,
          method: "tools/call",
          params: {
            name: "get_athlete_context",
            arguments: {},
          },
        }),
      }),
    );
    expect(mcp.status).toBe(200);
  }, 20_000);
});
