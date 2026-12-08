import {
  createBetterAuth,
  getBetterAuthSession,
  resolveAuthSecret,
  sha256Hex,
  randomToken,
} from "./better-auth";
import { verifyMutationCsrf } from "./csrf";
import { securityJson } from "./security";
import type { WorkerEnv } from "./types";

interface DeviceTokenRow {
  token_hash: string;
  label: string;
  scope: "bridge" | "importer" | "mcp";
  last_used_at: string | null;
  created_at: string;
}

async function requireSession(
  env: WorkerEnv,
  request: Request,
): Promise<{ userId: string; authUserId: string } | null> {
  if (!resolveAuthSecret(env)) return null;
  const auth = createBetterAuth(env, request);
  const session = await getBetterAuthSession(auth, env, request);
  if (!session) return null;
  return { userId: session.user.id, authUserId: session.user.id };
}

export async function listDeviceTokens(
  env: WorkerEnv,
  request: Request,
): Promise<Response> {
  if (!resolveAuthSecret(env)) {
    return securityJson(503, { error: "Authentication secret is not configured" });
  }
  const session = await requireSession(env, request);
  if (!session) return securityJson(401, { error: "Unauthorized" });

  const result = await env.DIRECTORY_DB.prepare(
    "SELECT token_hash, label, scope, last_used_at, created_at " +
      "FROM user_device_tokens WHERE user_id = ? ORDER BY created_at DESC",
  )
    .bind(session.userId)
    .all<DeviceTokenRow>();
  return securityJson(200, { tokens: result.results ?? [] });
}

export async function createDeviceToken(
  env: WorkerEnv,
  request: Request,
): Promise<Response> {
  if (!resolveAuthSecret(env)) {
    return securityJson(503, { error: "Authentication secret is not configured" });
  }
  const csrf = verifyMutationCsrf(env, request);
  if (csrf) return csrf;
  const session = await requireSession(env, request);
  if (!session) return securityJson(401, { error: "Unauthorized" });

  let body: unknown;
  try {
    body = await request.json();
  } catch {
    return securityJson(400, { error: "Invalid JSON body" });
  }
  if (!body || typeof body !== "object") {
    return securityJson(400, { error: "Invalid JSON body" });
  }
  const payload = body as Record<string, unknown>;
  const label = typeof payload.label === "string" ? payload.label.trim() : "";
  const scope = typeof payload.scope === "string" ? payload.scope : "";
  if (!label || label.length > 120) {
    return securityJson(400, { error: "Token label is required" });
  }
  if (scope !== "bridge" && scope !== "importer" && scope !== "mcp") {
    return securityJson(400, { error: "Invalid token scope" });
  }

  const token = await randomToken(32);
  const tokenHash = await sha256Hex(token);
  await env.DIRECTORY_DB.prepare(
    "INSERT INTO user_device_tokens " +
      "(token_hash, user_id, label, scope, last_used_at, created_at) " +
      "VALUES (?, ?, ?, ?, NULL, ?)",
  )
    .bind(tokenHash, session.userId, label, scope, new Date().toISOString())
    .run();

  return securityJson(200, {
    token,
    token_hash: tokenHash,
    label,
    scope,
  });
}

export async function deleteDeviceToken(
  env: WorkerEnv,
  request: Request,
  tokenHash: string,
): Promise<Response> {
  if (!resolveAuthSecret(env)) {
    return securityJson(503, { error: "Authentication secret is not configured" });
  }
  const csrf = verifyMutationCsrf(env, request);
  if (csrf) return csrf;
  const session = await requireSession(env, request);
  if (!session) return securityJson(401, { error: "Unauthorized" });

  await env.DIRECTORY_DB.prepare(
    "DELETE FROM user_device_tokens WHERE token_hash = ? AND user_id = ?",
  )
    .bind(tokenHash, session.userId)
    .run();
  return securityJson(200, { ok: true });
}
