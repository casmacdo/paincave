import type { Hono } from "hono";

import {
  createBetterAuth,
  getBetterAuthSession,
  resolveAuthSecret,
  resolvePublicOrigin,
  sha256Hex,
  randomToken,
} from "../lib/better-auth";
import type { WorkerEnv } from "../lib/types";
import { ensureMcpOAuthSchema } from "./auth";

const MAX_REGISTERED_CLIENTS = 50;
const AUTH_CODE_TTL_SECONDS = 300;
const ACCESS_TOKEN_TTL_SECONDS = 3600;
const REFRESH_TOKEN_TTL_SECONDS = 30 * 24 * 3600;
const CONSENT_CSP = "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

interface DcrBody {
  clientName: string;
  redirectUris: string[];
  tokenEndpointAuthMethod: "none";
}

interface OAuthClientRow {
  client_name: string;
  redirect_uris_json: string;
}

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

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function readString(
  record: Record<string, unknown>,
  key: string,
  fallback = "",
): string {
  const value = record[key];
  return typeof value === "string" ? value : fallback;
}

export function escapeHtml(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

export function jsonResponse(
  status: number,
  body: object,
  extraHeaders: Record<string, string> = {},
): Response {
  const headers = new Headers({
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
    "Pragma": "no-cache",
    ...extraHeaders,
  });
  return new Response(JSON.stringify(body), { status, headers });
}

export function oauthError(status: number, error: string, description: string): Response {
  return jsonResponse(status, {
    error,
    error_description: description,
  });
}

function bytesToBase64Url(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary)
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/u, "");
}

export async function sha256Base64Url(value: string): Promise<string> {
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(value),
  );
  return bytesToBase64Url(new Uint8Array(digest));
}

export async function hmacSha256Base64Url(secret: string, value: string): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const signature = await crypto.subtle.sign(
    "HMAC",
    key,
    new TextEncoder().encode(value),
  );
  return bytesToBase64Url(new Uint8Array(signature));
}

export function timingSafeEqualText(provided: string, expected: string): boolean {
  if (provided.length !== expected.length) return false;
  let mismatch = 0;
  for (let index = 0; index < provided.length; index += 1) {
    mismatch |= provided.charCodeAt(index) ^ expected.charCodeAt(index);
  }
  return mismatch === 0;
}

export function isValidCodeChallenge(value: string): boolean {
  return value.length === 43
    && /^[A-Za-z0-9_-]+$/u.test(value);
}

export function isValidCodeVerifier(value: string): boolean {
  return value.length >= 43
    && value.length <= 128
    && /^[A-Za-z0-9._~-]+$/u.test(value);
}

export function isAllowedRedirectUri(raw: string): string | null {
  if (raw.length > 1024) return "redirect_uri exceeds 1024 characters";
  if (raw !== raw.trim()
    || Array.from(raw).some((character) => {
      const code = character.charCodeAt(0);
      return code < 0x20 || code === 0x7f;
    })) {
    return "redirect_uri must not contain control characters";
  }
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    return "Invalid redirect_uri";
  }
  if (parsed.hash) return "redirect_uri must not contain a fragment";
  if (parsed.username || parsed.password) {
    return "redirect_uri must not embed credentials";
  }
  const scheme = parsed.protocol.replace(/:$/u, "").toLowerCase();
  if (scheme === "https") {
    if (!parsed.hostname) return "https redirect_uri must include a host";
    return null;
  }
  if (scheme === "http") {
    const host = parsed.hostname.toLowerCase();
    if (host === "localhost" || host === "127.0.0.1" || host === "::1") {
      return null;
    }
    return "Non-HTTPS redirect_uri is restricted to loopback hosts";
  }
  if (["javascript", "data", "vbscript", "file", "blob", "ftp"].includes(scheme)) {
    return "Unsafe redirect_uri scheme";
  }
  if (scheme.includes(".") && !scheme.startsWith(".") && !scheme.endsWith(".")) {
    return null;
  }
  return "Unsupported redirect_uri scheme";
}

function redirectFormAction(raw: string): string | null {
  try {
    const parsed = new URL(raw);
    const scheme = parsed.protocol.replace(/:$/u, "").toLowerCase();
    if (scheme === "http" || scheme === "https") {
      return parsed.origin;
    }
    if (scheme && !/[\u0000-\u0020\u007f;,]/u.test(scheme)) {
      return `${scheme}:`;
    }
  } catch {
    return null;
  }
  return null;
}

export function buildConsentCsp(raw: string): string {
  const target = redirectFormAction(raw);
  return target
    ? `default-src 'none'; style-src 'unsafe-inline'; form-action 'self' ${target}; frame-ancestors 'none'; base-uri 'none'`
    : CONSENT_CSP;
}

export async function parseJsonBody(request: Request): Promise<Record<string, unknown>> {
  try {
    const body: unknown = await request.json();
    return isRecord(body) ? body : {};
  } catch {
    return {};
  }
}

export async function parseParams(request: Request): Promise<URLSearchParams> {
  const contentType = request.headers.get("Content-Type")?.toLowerCase() ?? "";
  if (contentType.includes("application/json")) {
    const body = await parseJsonBody(request);
    const params = new URLSearchParams();
    for (const [key, value] of Object.entries(body)) {
      if (typeof value === "string") params.set(key, value);
      if (typeof value === "number") params.set(key, String(value));
    }
    return params;
  }
  const text = await request.text();
  if (text.length > 16384) return new URLSearchParams();
  return new URLSearchParams(text);
}

function normalizedHttpOrigin(raw: string): string | null {
  try {
    const parsed = new URL(raw.trim());
    if (parsed.protocol !== "http:" && parsed.protocol !== "https:") return null;
    if (!parsed.hostname || parsed.username || parsed.password) return null;
    if (parsed.pathname !== "/" || parsed.search || parsed.hash) return null;
    return parsed.origin;
  } catch {
    return null;
  }
}

export function rejectCrossOrigin(request: Request, publicOrigin: string): Response | null {
  if (request.headers.get("Sec-Fetch-Site")?.trim().toLowerCase() === "cross-site") {
    return oauthError(403, "invalid_request", "Cross-origin OAuth approval rejected");
  }
  const originHeader = request.headers.get("Origin");
  if (!originHeader) return null;
  const origin = normalizedHttpOrigin(originHeader);
  const publicOriginNormalized = normalizedHttpOrigin(publicOrigin);
  const requestOrigin = normalizedHttpOrigin(new URL(request.url).origin);
  if (origin
    && ((publicOriginNormalized && origin === publicOriginNormalized)
      || (requestOrigin && origin === requestOrigin))) {
    return null;
  }
  return oauthError(403, "invalid_request", "Cross-origin OAuth approval rejected");
}

export async function validateAuthorizeParams(
  env: WorkerEnv,
  clientId: string,
  redirectUri: string,
  codeChallenge: string,
  codeChallengeMethod: string,
  responseType: string,
  scope: string,
): Promise<{ clientName: string } | { error: Response }> {
  if (!resolveAuthSecret(env)) {
    return {
      error: jsonResponse(503, {
        error: "server_error",
        error_description: "Authentication secret is not configured",
      }),
    };
  }
  if (responseType && responseType !== "code") {
    return { error: oauthError(400, "invalid_request", "Unsupported response_type") };
  }
  if (codeChallengeMethod !== "S256" || !isValidCodeChallenge(codeChallenge)) {
    return {
      error: oauthError(
        400,
        "invalid_request",
        "PKCE S256 code_challenge must be 43 base64url characters",
      ),
    };
  }
  if (scope !== "mcp:tools") {
    return { error: oauthError(400, "invalid_request", "Unsupported OAuth scope") };
  }
  const client = await env.DIRECTORY_DB.prepare(`
    SELECT client_name, redirect_uris_json
    FROM mcp_oauth_clients
    WHERE client_id = ?
  `).bind(clientId).first<OAuthClientRow>();
  if (!client) {
    return { error: oauthError(400, "invalid_request", "Unknown OAuth client_id") };
  }
  let allowed: string[] = [];
  try {
    const parsed: unknown = JSON.parse(client.redirect_uris_json);
    if (Array.isArray(parsed)) {
      allowed = parsed.filter((value): value is string => typeof value === "string");
    }
  } catch {
    allowed = [];
  }
  if (!allowed.includes(redirectUri)) {
    return { error: oauthError(400, "invalid_request", "Unregistered redirect_uri") };
  }
  return { clientName: client.client_name };
}
