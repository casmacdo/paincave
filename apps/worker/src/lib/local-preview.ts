import { makeSignature } from "better-auth/crypto";

import { parseAllowedEmails, resolvePublicOrigin, resolveAuthSecret } from "./better-auth";
import { securityJson, withSecurityHeaders } from "./security";
import type { WorkerEnv } from "./types";

interface LocalPreviewUserRow {
  id: string;
  name: string;
  email: string;
  image: string | null;
}

export async function handleLocalPreview(
  env: WorkerEnv,
  request: Request,
): Promise<Response> {
  const secret = resolveAuthSecret(env);
  if (!secret) {
    return securityJson(503, { error: "Authentication secret is not configured" });
  }

  const url = new URL(request.url);
  const localHost =
    url.hostname === "localhost" ||
    url.hostname === "127.0.0.1" ||
    url.hostname === "::1";
  if (env.APP_ENV?.toLowerCase() !== "development" || !localHost) {
    return securityJson(403, {
      error: "Local preview sign-in is only available from a local development server",
    });
  }

  const allowed = parseAllowedEmails(env);
  let user = await env.DIRECTORY_DB.prepare(
    "SELECT id, name, email, image FROM user ORDER BY createdAt ASC, id ASC LIMIT 1",
  ).first<LocalPreviewUserRow>();

  if (!user) {
    if (
      allowed.length > 0 &&
      !allowed.includes("local-preview@localhost")
    ) {
      return securityJson(403, { error: "Local preview is not allowlisted" });
    }
    user = {
      id: "local_preview",
      name: "Local Preview",
      email: "local-preview@localhost",
      image: null,
    };
    await env.DIRECTORY_DB.prepare(
      "INSERT OR IGNORE INTO user (id, name, email, emailVerified, image, createdAt, updatedAt) " +
        "VALUES (?, ?, ?, 1, NULL, ?, ?)",
    )
      .bind(
        user.id,
        user.name,
        user.email,
        new Date().toISOString(),
        new Date().toISOString(),
      )
      .run();
    const existing = await env.DIRECTORY_DB.prepare(
      "SELECT id, name, email, image FROM user ORDER BY createdAt ASC, id ASC LIMIT 1",
    ).first<LocalPreviewUserRow>();
    if (existing) {
      user = existing;
    }
  } else if (
    allowed.length > 0 &&
    !allowed.includes(user.email.trim().toLowerCase())
  ) {
    return securityJson(403, { error: "The existing owner is not allowlisted" });
  }

  const now = new Date();
  const expiresAt = new Date(now.getTime() + 7 * 24 * 60 * 60 * 1000);
  const sessionToken = crypto.randomUUID();
  const sessionId = crypto.randomUUID();
  await env.DIRECTORY_DB.prepare(
    "INSERT INTO session " +
      "(id, expiresAt, token, createdAt, updatedAt, ipAddress, userAgent, userId) " +
      "VALUES (?, ?, ?, ?, ?, NULL, NULL, ?)",
  )
    .bind(
      sessionId,
      expiresAt.toISOString(),
      sessionToken,
      now.toISOString(),
      now.toISOString(),
      user.id,
    )
    .run();

  const signed = `${sessionToken}.${await makeSignature(sessionToken, secret)}`;
  const secure = resolvePublicOrigin(env, request).startsWith("https://");
  const cookieName = secure
    ? "__Secure-better-auth.session_token"
    : "better-auth.session_token";
  const secureAttr = secure ? "; Secure" : "";
  const headers = new Headers({
    "Content-Type": "application/json; charset=utf-8",
    "Set-Cookie":
      `${cookieName}=${encodeURIComponent(signed)}; Path=/; HttpOnly; SameSite=Lax` +
      `; Max-Age=${7 * 24 * 60 * 60}${secureAttr}`,
  });
  const response = new Response(
    JSON.stringify({
      ok: true,
      authenticated: true,
      user,
    }),
    { status: 200, headers },
  );
  return withSecurityHeaders(response);
}
