import type { Hono } from "hono";

import {
  createBetterAuth,
  getBetterAuthSession,
  resolveAuthSecret,
  resolvePublicOrigin,
  randomToken,
  sha256Hex,
} from "../lib/better-auth";
import type { WorkerEnv } from "../lib/types";
import { ensureMcpOAuthSchema } from "./auth";
import {
  buildConsentCsp,
  escapeHtml,
  hmacSha256Base64Url,
  isAllowedRedirectUri,
  isValidCodeChallenge,
  isValidCodeVerifier,
  jsonResponse,
  oauthError,
  parseJsonBody,
  parseParams,
  rejectCrossOrigin,
  sha256Base64Url,
  timingSafeEqualText,
  validateAuthorizeParams,
} from "./oauth";

const AUTH_CODE_TTL_SECONDS = 300;
const ACCESS_TOKEN_TTL_SECONDS = 3600;
const REFRESH_TOKEN_TTL_SECONDS = 30 * 24 * 3600;
const MAX_REGISTERED_CLIENTS = 50;

interface OAuthCodeRow {
  user_id: string;
  client_id: string;
  redirect_uri: string;
  code_challenge: string;
  scope: string;
  expires_at: number;
  used: number;
}

interface OAuthTokenRow {
  token_hash: string;
  user_id: string;
  client_id: string;
  scope: string;
  refresh_expires_at: number | null;
  revoked: number;
}

async function issueTokenPair(
  env: WorkerEnv,
  userId: string,
  clientId: string,
  scope: string,
): Promise<Response> {
  const now = Math.floor(Date.now() / 1000);
  const accessToken = `pcmcp_${await randomToken(24)}`;
  const refreshToken = `pcref_${await randomToken(24)}`;
  const accessHash = await sha256Hex(accessToken);
  const refreshHash = await sha256Hex(refreshToken);
  const accessExpires = now + ACCESS_TOKEN_TTL_SECONDS;
  const refreshExpires = now + REFRESH_TOKEN_TTL_SECONDS;

  await env.DIRECTORY_DB.prepare(`
    INSERT INTO mcp_oauth_tokens (
      token_hash, refresh_token_hash, user_id, client_id, scope,
      expires_at, refresh_expires_at, revoked, created_at
    ) VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?)
  `).bind(
    accessHash,
    refreshHash,
    userId,
    clientId,
    scope,
    accessExpires,
    refreshExpires,
    new Date().toISOString(),
  ).run();

  return jsonResponse(200, {
    access_token: accessToken,
    token_type: "Bearer",
    expires_in: ACCESS_TOKEN_TTL_SECONDS,
    refresh_token: refreshToken,
    scope,
  });
}

export function registerMcpOAuthRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/.well-known/oauth-protected-resource", (context) => {
    const origin = resolvePublicOrigin(env, context.req.raw);
    return jsonResponse(200, {
      resource: `${origin}/mcp`,
      authorization_servers: [origin],
      bearer_methods_supported: ["header"],
      scopes_supported: ["mcp:tools"],
    });
  });

  app.get("/.well-known/oauth-protected-resource/mcp", (context) => {
    const origin = resolvePublicOrigin(env, context.req.raw);
    return jsonResponse(200, {
      resource: `${origin}/mcp`,
      authorization_servers: [origin],
      bearer_methods_supported: ["header"],
      scopes_supported: ["mcp:tools"],
    });
  });

  app.get("/.well-known/oauth-authorization-server", (context) => {
    const origin = resolvePublicOrigin(env, context.req.raw);
    return jsonResponse(200, {
      issuer: origin,
      authorization_endpoint: `${origin}/oauth/authorize`,
      token_endpoint: `${origin}/oauth/token`,
      registration_endpoint: `${origin}/oauth/register`,
      response_types_supported: ["code"],
      grant_types_supported: ["authorization_code", "refresh_token"],
      code_challenge_methods_supported: ["S256"],
      token_endpoint_auth_methods_supported: ["none"],
      scopes_supported: ["mcp:tools"],
    });
  });

  app.post("/oauth/register", async (context) => {
    if (!resolveAuthSecret(env)) {
      return jsonResponse(503, {
        error: "server_error",
        error_description: "Authentication secret is not configured",
      });
    }
    await ensureMcpOAuthSchema(env);
    const body = await parseJsonBody(context.req.raw);
    const clientName = typeof body.client_name === "string"
      ? body.client_name.trim().slice(0, 120)
      : "MCP Client";
    const redirectUris = Array.isArray(body.redirect_uris)
      ? body.redirect_uris.filter((value): value is string => typeof value === "string")
      : [];
    if (redirectUris.length < 1 || redirectUris.length > 10) {
      return oauthError(400, "invalid_client_metadata", "redirect_uris must contain 1..=10 entries");
    }
    for (const uri of redirectUris) {
      const invalid = isAllowedRedirectUri(uri);
      if (invalid) return oauthError(400, "invalid_redirect_uri", invalid);
    }
    if (body.token_endpoint_auth_method !== undefined
      && body.token_endpoint_auth_method !== "none") {
      return oauthError(
        400,
        "invalid_client_metadata",
        "Only public clients (token_endpoint_auth_method=none) are supported",
      );
    }

    const count = await env.DIRECTORY_DB.prepare(
      "SELECT COUNT(*) AS count FROM mcp_oauth_clients",
    ).first<{ count: number }>();
    if ((count?.count ?? 0) >= MAX_REGISTERED_CLIENTS) {
      await env.DIRECTORY_DB.prepare(`
        DELETE FROM mcp_oauth_clients
        WHERE client_id IN (
          SELECT c.client_id
          FROM mcp_oauth_clients c
          WHERE NOT EXISTS (
            SELECT 1 FROM mcp_oauth_tokens t
            WHERE t.client_id = c.client_id
              AND t.revoked = 0
              AND t.refresh_expires_at >= ?
          )
          AND NOT EXISTS (
            SELECT 1 FROM mcp_oauth_codes code
            WHERE code.client_id = c.client_id
              AND code.used = 0
              AND code.expires_at >= ?
          )
          ORDER BY c.created_at ASC
          LIMIT 10
        )
      `).bind(
        Math.floor(Date.now() / 1000),
        Math.floor(Date.now() / 1000),
      ).run();
    }
    const remaining = await env.DIRECTORY_DB.prepare(
      "SELECT COUNT(*) AS count FROM mcp_oauth_clients",
    ).first<{ count: number }>();
    if ((remaining?.count ?? 0) >= MAX_REGISTERED_CLIENTS) {
      return oauthError(429, "invalid_request", "Maximum registered MCP OAuth clients reached");
    }

    const clientId = `mcp_${crypto.randomUUID().replaceAll("-", "")}`;
    await env.DIRECTORY_DB.prepare(`
      INSERT INTO mcp_oauth_clients (
        client_id, client_name, redirect_uris_json,
        token_endpoint_auth_method, created_at
      ) VALUES (?, ?, ?, 'none', ?)
    `).bind(
      clientId,
      clientName || "MCP Client",
      JSON.stringify(redirectUris),
      new Date().toISOString(),
    ).run();
    return jsonResponse(201, {
      client_id: clientId,
      client_name: clientName || "MCP Client",
      redirect_uris: redirectUris,
      token_endpoint_auth_method: "none",
      grant_types: ["authorization_code", "refresh_token"],
      response_types: ["code"],
    });
  });

  app.get("/oauth/authorize", async (context) => {
    await ensureMcpOAuthSchema(env);
    const url = new URL(context.req.url);
    const params = url.searchParams;
    const clientId = params.get("client_id") ?? "";
    const redirectUri = params.get("redirect_uri") ?? "";
    const responseType = params.get("response_type") ?? "";
    const codeChallenge = params.get("code_challenge") ?? "";
    const codeChallengeMethod = params.get("code_challenge_method") ?? "";
    const state = params.get("state") ?? "";
    const scope = params.get("scope")?.trim() || "mcp:tools";
    const validation = await validateAuthorizeParams(
      env,
      clientId,
      redirectUri,
      codeChallenge,
      codeChallengeMethod,
      responseType,
      scope,
    );
    if ("error" in validation) return validation.error;

    const auth = createBetterAuth(env, context.req.raw);
    const session = await getBetterAuthSession(auth, env, context.req.raw);
    const publicOrigin = resolvePublicOrigin(env, context.req.raw);
    if (!session) {
      const fullReturn = `/oauth/authorize?${params.toString()}`;
      const signInHref = `/?returnTo=${encodeURIComponent(fullReturn)}`;
      const html = `<!doctype html>
<html lang="fr-ca"><head><meta charset="utf-8"><title>Autoriser PainCave MCP</title></head>
<body><main style="max-width:460px;margin:48px auto;font-family:system-ui,sans-serif">
<h1>Autoriser ${escapeHtml(validation.clientName)}</h1>
<p>Connectez-vous avant d'autoriser l'accès MCP.</p>
<a href="${escapeHtml(signInHref)}">Se connecter avec Google</a>
</main></body></html>`;
      return new Response(html, {
        status: 200,
        headers: {
          "Content-Type": "text/html; charset=utf-8",
          "Content-Security-Policy": buildConsentCsp(redirectUri),
          "Cache-Control": "no-store",
          "X-Frame-Options": "DENY",
        },
      });
    }
    const secret = resolveAuthSecret(env);
    if (!secret) return oauthError(503, "server_error", "Authentication secret is not configured");
    const csrfToken = await hmacSha256Base64Url(
      secret,
      `oauth-csrf\0${session.token}\0${clientId}\0${codeChallenge}\0${redirectUri}\0${scope}\0${state}`,
    );
    const html = `<!doctype html>
<html lang="fr-ca"><head><meta charset="utf-8"><title>Autoriser PainCave MCP</title></head>
<body><main style="max-width:460px;margin:48px auto;font-family:system-ui,sans-serif">
<h1>Autoriser ${escapeHtml(validation.clientName)}</h1>
<p>Connecté en tant que <strong>${escapeHtml(session.user.email)}</strong>.</p>
<p>Portée demandée : <code>${escapeHtml(scope)}</code></p>
<form method="POST" action="/oauth/authorize">
<input type="hidden" name="client_id" value="${escapeHtml(clientId)}">
<input type="hidden" name="redirect_uri" value="${escapeHtml(redirectUri)}">
<input type="hidden" name="state" value="${escapeHtml(state)}">
<input type="hidden" name="code_challenge" value="${escapeHtml(codeChallenge)}">
<input type="hidden" name="code_challenge_method" value="${escapeHtml(codeChallengeMethod)}">
<input type="hidden" name="scope" value="${escapeHtml(scope)}">
<input type="hidden" name="csrf_token" value="${escapeHtml(csrfToken)}">
<button type="submit">Autoriser l'accès</button>
</form></main></body></html>`;
    return new Response(html, {
      status: 200,
      headers: {
        "Content-Type": "text/html; charset=utf-8",
        "Content-Security-Policy": buildConsentCsp(redirectUri),
        "Cache-Control": "no-store",
        "X-Frame-Options": "DENY",
      },
    });
  });

  app.post("/oauth/authorize", async (context) => {
    await ensureMcpOAuthSchema(env);
    const publicOrigin = resolvePublicOrigin(env, context.req.raw);
    const crossOrigin = rejectCrossOrigin(context.req.raw, publicOrigin);
    if (crossOrigin) return crossOrigin;
    const params = await parseParams(context.req.raw);
    const clientId = params.get("client_id") ?? "";
    const redirectUri = params.get("redirect_uri") ?? "";
    const state = params.get("state") ?? "";
    const codeChallenge = params.get("code_challenge") ?? "";
    const codeChallengeMethod = params.get("code_challenge_method") ?? "";
    const scope = params.get("scope")?.trim() || "mcp:tools";
    const validation = await validateAuthorizeParams(
      env,
      clientId,
      redirectUri,
      codeChallenge,
      codeChallengeMethod,
      "code",
      scope,
    );
    if ("error" in validation) return validation.error;

    const auth = createBetterAuth(env, context.req.raw);
    const session = await getBetterAuthSession(auth, env, context.req.raw);
    if (!session) {
      return oauthError(401, "invalid_request", "Active PainCave session required");
    }
    const secret = resolveAuthSecret(env);
    if (!secret) return oauthError(503, "server_error", "Authentication secret is not configured");
    const expectedCsrf = await hmacSha256Base64Url(
      secret,
      `oauth-csrf\0${session.token}\0${clientId}\0${codeChallenge}\0${redirectUri}\0${scope}\0${state}`,
    );
    const providedCsrf = params.get("csrf_token") ?? "";
    if (!timingSafeEqualText(providedCsrf, expectedCsrf)) {
      return oauthError(403, "invalid_request", "Invalid or missing CSRF token");
    }

    const rawCode = `pccode_${await randomToken(24)}`;
    const codeHash = await sha256Hex(rawCode);
    await env.DIRECTORY_DB.prepare(`
      INSERT INTO mcp_oauth_codes (
        code_hash, user_id, client_id, redirect_uri, code_challenge,
        code_challenge_method, scope, expires_at, used
      ) VALUES (?, ?, ?, ?, ?, 'S256', ?, ?, 0)
    `).bind(
      codeHash,
      session.user.id,
      clientId,
      redirectUri,
      codeChallenge,
      scope,
      Math.floor(Date.now() / 1000) + AUTH_CODE_TTL_SECONDS,
    ).run();

    const target = new URL(redirectUri);
    target.searchParams.set("code", rawCode);
    if (state) target.searchParams.set("state", state);
    return context.redirect(target.toString(), 302);
  });

  app.post("/oauth/token", async (context) => {
    await ensureMcpOAuthSchema(env);
    if (!resolveAuthSecret(env)) {
      return oauthError(503, "server_error", "Authentication secret is not configured");
    }
    const params = await parseParams(context.req.raw);
    const grantType = params.get("grant_type") ?? "";
    const now = Math.floor(Date.now() / 1000);

    if (grantType === "authorization_code") {
      const code = params.get("code") ?? "";
      const redirectUri = params.get("redirect_uri") ?? "";
      const clientId = params.get("client_id") ?? "";
      const verifier = params.get("code_verifier") ?? "";
      if (!code || !redirectUri || !clientId || !verifier) {
        return oauthError(400, "invalid_request", "Missing required authorization_code parameters");
      }
      if (!isValidCodeVerifier(verifier)) {
        return oauthError(400, "invalid_request", "code_verifier must be 43..128 unreserved characters");
      }
      const codeHash = await sha256Hex(code);
      const row = await env.DIRECTORY_DB.prepare(`
        SELECT user_id, client_id, redirect_uri, code_challenge,
               scope, expires_at, used
        FROM mcp_oauth_codes
        WHERE code_hash = ?
      `).bind(codeHash).first<OAuthCodeRow>();
      if (!row
        || row.used !== 0
        || row.expires_at < now) {
        return oauthError(400, "invalid_grant", "Authorization code expired or already used");
      }
      if (row.client_id !== clientId || row.redirect_uri !== redirectUri) {
        return oauthError(400, "invalid_grant", "Mismatched client_id or redirect_uri");
      }
      if (row.scope !== "mcp:tools"
        || !isValidCodeChallenge(row.code_challenge)
        || (await sha256Base64Url(verifier)) !== row.code_challenge) {
        return oauthError(400, "invalid_grant", "PKCE code_verifier mismatch");
      }
      const consumed = await env.DIRECTORY_DB.prepare(`
        UPDATE mcp_oauth_codes
        SET used = 1
        WHERE code_hash = ? AND used = 0
      `).bind(codeHash).run();
      if (consumed.meta.changes !== 1) {
        return oauthError(400, "invalid_grant", "Authorization code already used");
      }
      return issueTokenPair(env, row.user_id, clientId, row.scope);
    }

    if (grantType === "refresh_token") {
      const refreshToken = params.get("refresh_token") ?? "";
      const clientId = params.get("client_id") ?? "";
      if (!refreshToken || !clientId) {
        return oauthError(400, "invalid_request", "Missing refresh_token or client_id");
      }
      const refreshHash = await sha256Hex(refreshToken);
      const row = await env.DIRECTORY_DB.prepare(`
        SELECT token_hash, user_id, client_id, scope,
               refresh_expires_at, revoked
        FROM mcp_oauth_tokens
        WHERE refresh_token_hash = ?
      `).bind(refreshHash).first<OAuthTokenRow>();
      if (!row) return oauthError(400, "invalid_grant", "Invalid refresh token");
      if (row.revoked !== 0) {
        await env.DIRECTORY_DB.prepare(`
          UPDATE mcp_oauth_tokens
          SET revoked = 1
          WHERE user_id = ? AND client_id = ? AND revoked = 0
        `).bind(row.user_id, row.client_id).run();
        return oauthError(400, "invalid_grant", "Refresh token replay detected");
      }
      if ((row.refresh_expires_at ?? 0) < now
        || row.client_id !== clientId
        || row.scope !== "mcp:tools") {
        return oauthError(400, "invalid_grant", "Refresh token expired, revoked, or mismatched");
      }
      const revoked = await env.DIRECTORY_DB.prepare(`
        UPDATE mcp_oauth_tokens
        SET revoked = 1
        WHERE token_hash = ? AND revoked = 0
      `).bind(row.token_hash).run();
      if (revoked.meta.changes !== 1) {
        await env.DIRECTORY_DB.prepare(`
          UPDATE mcp_oauth_tokens
          SET revoked = 1
          WHERE user_id = ? AND client_id = ? AND revoked = 0
        `).bind(row.user_id, row.client_id).run();
        return oauthError(400, "invalid_grant", "Refresh token replay detected");
      }
      return issueTokenPair(env, row.user_id, clientId, row.scope);
    }

    return oauthError(
      400,
      "unsupported_grant_type",
      "The requested grant_type is not supported",
    );
  });
}
