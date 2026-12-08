import { betterAuth } from "better-auth";
import type { ValidateUserInfoSource } from "better-auth";
import { withCloudflare } from "better-auth-cloudflare";

import type { WorkerEnv } from "./types";

export interface AuthUserSummary {
  id: string;
  name: string;
  email: string;
  image?: string | null;
}

export function resolveAuthSecret(env: WorkerEnv): string | null {
  const candidates = [env.BETTER_AUTH_SECRET, env.SESSION_SIGNING_SECRET];
  for (const candidate of candidates) {
    if (candidate && candidate.trim().length >= 16) {
      return candidate.trim();
    }
  }
  return null;
}

export function parseAllowedEmails(env: WorkerEnv): string[] {
  const allowed: string[] = [];
  const seen = new Set<string>();
  for (const source of [env.ALLOWED_USER_EMAILS, env.ALLOWED_OWNER_EMAIL]) {
    if (!source) continue;
    for (const part of source.split(",")) {
      const email = part.trim().toLowerCase();
      if (email.includes("@") && !seen.has(email)) {
        seen.add(email);
        allowed.push(email);
      }
    }
  }
  return allowed;
}

export function isGoogleConfigured(env: WorkerEnv): boolean {
  return Boolean(
    resolveAuthSecret(env) &&
      env.GOOGLE_CLIENT_ID?.trim() &&
      env.GOOGLE_CLIENT_SECRET?.trim(),
  );
}

export function resolvePublicOrigin(env: WorkerEnv, request: Request): string {
  const configured = env.PUBLIC_APP_URL?.trim() || env.BETTER_AUTH_URL?.trim();
  if (configured) {
    try {
      return new URL(configured).origin;
    } catch {
      // Fall through to the request origin.
    }
  }
  return new URL(request.url).origin;
}

export function isLocalPreviewRequest(env: WorkerEnv, request: Request): boolean {
  if (env.APP_ENV?.toLowerCase() !== "development") return false;
  const url = new URL(request.url);
  return url.hostname === "localhost" || url.hostname === "127.0.0.1" || url.hostname === "::1";
}

export async function sha256Hex(value: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export async function randomToken(bytes = 32): Promise<string> {
  const buffer = new Uint8Array(bytes);
  crypto.getRandomValues(buffer);
  return Array.from(buffer, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export async function timingSafeEqualText(provided: string, expected: string): Promise<boolean> {
  const [providedHash, expectedHash] = await Promise.all([
    sha256Hex(provided),
    sha256Hex(expected),
  ]);
  const providedBytes = new TextEncoder().encode(providedHash);
  const expectedBytes = new TextEncoder().encode(expectedHash);
  const subtle = crypto.subtle as SubtleCrypto & {
    timingSafeEqual(a: ArrayBuffer | ArrayBufferView, b: ArrayBuffer | ArrayBufferView): boolean;
  };
  return subtle.timingSafeEqual(providedBytes, expectedBytes);
}

interface DeviceTokenRow {
  token_hash: string;
  user_id: string;
  scope: string;
  email: string | null;
}

export async function lookupDeviceTokenUser(
  env: WorkerEnv,
  rawToken: string,
  allowedScopes: readonly string[],
): Promise<string | null> {
  if (rawToken.length < 16) return null;
  const tokenHash = await sha256Hex(rawToken);
  const row = await env.DIRECTORY_DB.prepare(
    "SELECT t.token_hash, t.user_id, t.scope, u.email " +
      "FROM user_device_tokens t LEFT JOIN user u ON u.id = t.user_id " +
      "WHERE t.token_hash = ?",
  )
    .bind(tokenHash)
    .first<DeviceTokenRow>();
  if (!row) return null;
  if (!allowedScopes.includes(row.scope)) return null;
  const allowed = parseAllowedEmails(env);
  if (
    allowed.length > 0 &&
    (!row.email || !allowed.includes(row.email.trim().toLowerCase()))
  ) {
    return null;
  }
  await env.DIRECTORY_DB.prepare(
    "UPDATE user_device_tokens SET last_used_at = ? WHERE token_hash = ?",
  )
    .bind(new Date().toISOString(), tokenHash)
    .run();
  return row.user_id;
}

export async function verifyStaticBridgeToken(
  env: WorkerEnv,
  rawToken: string,
): Promise<boolean> {
  const expected = env.BRIDGE_DEVICE_TOKEN?.trim();
  if (!expected || expected.length < 16) return false;
  return timingSafeEqualText(rawToken, expected);
}

export async function verifyStaticMcpToken(
  env: WorkerEnv,
  rawToken: string,
): Promise<boolean> {
  const expected = env.MCP_BEARER_TOKEN?.trim();
  if (!expected || expected.length < 16) return false;
  return timingSafeEqualText(rawToken, expected);
}

export function createBetterAuth(
  env: WorkerEnv,
  request: Request,
) {
  const secret = resolveAuthSecret(env);
  if (!secret) {
    throw new Error("Authentication secret is not configured");
  }

  const baseURL = resolvePublicOrigin(env, request);
  const allowed = parseAllowedEmails(env);
  const googleConfigured = isGoogleConfigured(env);
  const authOptions = {
    appName: "PainCave",
    baseURL,
    basePath: "/api/auth",
    secret,
    trustedOrigins: [baseURL],
    emailAndPassword: { enabled: false },
    session: {
      expiresIn: 60 * 60 * 24 * 7,
      updateAge: 60 * 60 * 24,
      cookieCache: { enabled: false },
      storeSessionInDatabase: true,
    },
    advanced: {
      useSecureCookies: baseURL.startsWith("https://"),
    },
    rateLimit: {
      enabled: true,
      storage: "memory" as const,
    },
    socialProviders: googleConfigured
      ? {
          google: {
            clientId: env.GOOGLE_CLIENT_ID?.trim() ?? "",
            clientSecret: env.GOOGLE_CLIENT_SECRET?.trim() ?? "",
            redirectURI: `${baseURL}/api/auth/callback/google`,
          },
        }
      : {},
    validateUserInfo: async (data: {
      user: Partial<{ email: string }> & Record<string, unknown>;
      source: ValidateUserInfoSource;
    }) => {
      const email =
        typeof data.user.email === "string"
          ? data.user.email.trim().toLowerCase()
          : "";
      if (allowed.length > 0) {
        if (!email || !allowed.includes(email)) {
          return { error: "Email is not in the allowed user list" };
        }
      }
      if (data.source.action === "create-user" && allowed.length === 0) {
        const count = await env.DIRECTORY_DB.prepare(
          "SELECT COUNT(*) AS count FROM user",
        ).first<number>("count");
        if ((count ?? 0) > 0) {
          return { error: "A single-owner account already exists" };
        }
        const userId =
          typeof data.user.id === "string" ? data.user.id : crypto.randomUUID();
        const claimed = await env.DIRECTORY_DB.prepare(
          "INSERT OR IGNORE INTO owner_lock " +
            "(id, user_id, email, created_at) VALUES (1, ?, ?, ?)",
        )
          .bind(
            userId,
            typeof data.user.email === "string"
              ? data.user.email.trim().toLowerCase()
              : "",
            new Date().toISOString(),
          )
          .run();
        if ((claimed.meta.changes ?? 0) === 0) {
          return { error: "A single-owner account already exists" };
        }
      }
      return;
    },
  };

  return betterAuth(
    withCloudflare(
      {
        d1Native: env.DIRECTORY_DB,
        cf: null,
        autoDetectIpAddress: false,
        geolocationTracking: false,
      },
      authOptions,
    ),
  );
}

export async function getBetterAuthSession(
  auth: ReturnType<typeof createBetterAuth>,
  env: WorkerEnv,
  request: Request,
): Promise<{ user: AuthUserSummary; token: string } | null> {
  try {
    const result = await auth.api.getSession({ headers: request.headers });
    if (!result) return null;
    const email = result.user.email.trim().toLowerCase();
    const allowed = parseAllowedEmails(env);
    if (allowed.length > 0 && !allowed.includes(email)) {
      await env.DIRECTORY_DB.prepare("DELETE FROM session WHERE token = ?")
        .bind(result.session.token)
        .run();
      return null;
    }
    return {
      user: {
        id: result.user.id,
        name: result.user.name,
        email: result.user.email,
        image: result.user.image,
      },
      token: result.session.token,
    };
  } catch {
    return null;
  }
}
