import {
  lookupDeviceTokenUser,
  sha256Hex,
  verifyStaticMcpToken,
  parseAllowedEmails,
} from "../lib/better-auth";
import type { WorkerEnv } from "../lib/types";

export type McpAuthResult =
  | { ok: true; userId: string }
  | { ok: false; response: Response };

interface McpOAuthTokenRow {
  user_id: string;
  scope: string;
  expires_at: number;
  revoked: number;
  email: string | null;
}

export async function ensureMcpOAuthSchema(env: WorkerEnv): Promise<void> {
  await env.DIRECTORY_DB.batch([
    env.DIRECTORY_DB.prepare(`
      CREATE TABLE IF NOT EXISTS mcp_oauth_clients (
        client_id TEXT PRIMARY KEY,
        client_name TEXT NOT NULL DEFAULT 'MCP Client',
        redirect_uris_json TEXT NOT NULL,
        token_endpoint_auth_method TEXT NOT NULL DEFAULT 'none'
          CHECK (token_endpoint_auth_method = 'none'),
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
      )
    `),
    env.DIRECTORY_DB.prepare(`
      CREATE TABLE IF NOT EXISTS mcp_oauth_codes (
        code_hash TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        client_id TEXT NOT NULL REFERENCES mcp_oauth_clients(client_id) ON DELETE CASCADE,
        redirect_uri TEXT NOT NULL,
        code_challenge TEXT NOT NULL,
        code_challenge_method TEXT NOT NULL DEFAULT 'S256'
          CHECK (code_challenge_method = 'S256'),
        scope TEXT NOT NULL DEFAULT 'mcp:tools',
        expires_at INTEGER NOT NULL,
        used INTEGER NOT NULL DEFAULT 0 CHECK (used IN (0, 1)),
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
      )
    `),
    env.DIRECTORY_DB.prepare(`
      CREATE TABLE IF NOT EXISTS mcp_oauth_tokens (
        token_hash TEXT PRIMARY KEY,
        refresh_token_hash TEXT UNIQUE,
        user_id TEXT NOT NULL,
        client_id TEXT NOT NULL REFERENCES mcp_oauth_clients(client_id) ON DELETE CASCADE,
        scope TEXT NOT NULL DEFAULT 'mcp:tools',
        expires_at INTEGER NOT NULL,
        refresh_expires_at INTEGER,
        revoked INTEGER NOT NULL DEFAULT 0 CHECK (revoked IN (0, 1)),
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
      )
    `),
  ]);
}

function bearerToken(request: Request): string | null {
  const authorization = request.headers.get("Authorization");
  if (!authorization) return null;
  const match = /^Bearer ([^\s]+)$/i.exec(authorization.trim());
  return match?.[1] ?? null;
}

function unauthorized(request: Request): Response {
  const origin = new URL(request.url).origin;
  return new Response(JSON.stringify({
    jsonrpc: "2.0",
    error: { code: -32001, message: "Unauthorized" },
  }), {
    status: 401,
    headers: {
      "Content-Type": "application/json",
      "Cache-Control": "no-store",
      "WWW-Authenticate": `Bearer resource_metadata="${origin}/.well-known/oauth-protected-resource"`,
    },
  });
}

export async function authenticateMcpRequest(
  env: WorkerEnv,
  request: Request,
): Promise<McpAuthResult> {
  const rawToken = bearerToken(request);
  if (!rawToken) return { ok: false, response: unauthorized(request) };

  if (await verifyStaticMcpToken(env, rawToken)) {
    const owner = await env.DIRECTORY_DB.prepare(
      "SELECT id FROM user ORDER BY createdAt ASC LIMIT 1",
    ).first<{ id: string }>();
    return { ok: true, userId: owner?.id ?? "default-owner" };
  }

  await ensureMcpOAuthSchema(env);
  const tokenHash = await sha256Hex(rawToken);
  const oauthToken = await env.DIRECTORY_DB.prepare(`
    SELECT t.user_id, t.scope, t.expires_at, t.revoked,
           u.email AS email
    FROM mcp_oauth_tokens t
    LEFT JOIN user u ON u.id = t.user_id
    WHERE t.token_hash = ?
  `).bind(tokenHash).first<McpOAuthTokenRow>();
  if (oauthToken
    && oauthToken.scope === "mcp:tools"
    && oauthToken.revoked === 0
    && oauthToken.expires_at > Math.floor(Date.now() / 1000)) {
    const allowed = parseAllowedEmails(env);
    if (allowed.length === 0
      || (oauthToken.email
        && allowed.includes(oAuthEmail(oauthToken.email)))) {
      return { ok: true, userId: oauthToken.user_id };
    }
  }

  const deviceUserId = await lookupDeviceTokenUser(env, rawToken, ["mcp"]);
  if (deviceUserId) return { ok: true, userId: deviceUserId };

  return { ok: false, response: unauthorized(request) };
}

function oAuthEmail(value: string): string {
  return value.trim().toLowerCase();
}
