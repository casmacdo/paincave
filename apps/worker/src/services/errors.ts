import type { Hono } from "hono";

import {
  createBetterAuth,
  getBetterAuthSession,
  lookupDeviceTokenUser,
  resolveAuthSecret,
  verifyStaticBridgeToken,
} from "../lib/better-auth";
import { withSecurityHeaders } from "../lib/security";
import type { WorkerEnv } from "../lib/types";

export class AppError extends Error {
  readonly status: number;
  readonly publicMessage: string;
  readonly headers: Headers;

  constructor(
    status: number,
    publicMessage: string,
    headers: Headers = new Headers(),
  ) {
    super(publicMessage);
    this.name = "AppError";
    this.status = status;
    this.publicMessage = publicMessage;
    this.headers = headers;
  }
}

export type JsonRecord = Record<string, unknown>;

export function isRecord(value: unknown): value is JsonRecord {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function readString(
  input: unknown,
  keys: readonly string[],
  fallback = "",
): string {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    const value = input[key];
    if (typeof value === "string") return value;
  }
  return fallback;
}

export function readNullableString(
  input: unknown,
  keys: readonly string[],
): string | null {
  if (!isRecord(input)) return null;
  for (const key of keys) {
    const value = input[key];
    if (value === null) return null;
    if (typeof value === "string") return value;
  }
  return null;
}

export function readNumber(
  input: unknown,
  keys: readonly string[],
  fallback = 0,
): number {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    const value = input[key];
    if (typeof value === "number" && Number.isFinite(value)) return value;
  }
  return fallback;
}

export function readNullableNumber(
  input: unknown,
  keys: readonly string[],
): number | null {
  if (!isRecord(input)) return null;
  for (const key of keys) {
    const value = input[key];
    if (value === null) return null;
    if (typeof value === "number" && Number.isFinite(value)) return value;
  }
  return null;
}

export function readBoolean(
  input: unknown,
  keys: readonly string[],
  fallback = false,
): boolean {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    const value = input[key];
    if (typeof value === "boolean") return value;
  }
  return fallback;
}

export function isValidDay(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const date = new Date(`${value}T00:00:00Z`);
  return !Number.isNaN(date.valueOf())
    && date.toISOString().slice(0, 10) === value;
}

export function todayIsoUtc(): string {
  return new Date().toISOString().slice(0, 10);
}

export function shiftIsoDay(day: string, delta: number): string | null {
  const date = new Date(`${day}T00:00:00Z`);
  if (Number.isNaN(date.valueOf())) return null;
  date.setUTCDate(date.getUTCDate() + delta);
  return date.toISOString().slice(0, 10);
}

export function fixed(value: number, digits: number): number {
  const factor = 10 ** digits;
  return Math.round((value + Number.EPSILON) * factor) / factor;
}

export function jsonResponse(
  status: number,
  body: unknown,
  headers: Headers = new Headers(),
): Response {
  const responseHeaders = new Headers(headers);
  responseHeaders.set("Content-Type", "application/json; charset=utf-8");
  return withSecurityHeaders(
    new Response(JSON.stringify(body), {
      status,
      headers: responseHeaders,
    }),
  );
}

function bearerToken(request: Request): string | null {
  const header = request.headers.get("Authorization")?.trim() ?? "";
  if (!header.toLowerCase().startsWith("bearer ")) return null;
  const token = header.slice(7).trim();
  return token.length > 0 ? token : null;
}

async function firstOwnerId(env: WorkerEnv): Promise<string | null> {
  const row = await env.DIRECTORY_DB.prepare(
    "SELECT id FROM user ORDER BY createdAt ASC, id ASC LIMIT 1",
  ).first<{ id: string }>();
  return row?.id ?? null;
}

export async function requireUiUserId(
  env: WorkerEnv,
  request: Request,
): Promise<string> {
  if (!resolveAuthSecret(env)) {
    throw new AppError(503, "Authentication secret is not configured");
  }
  const auth = createBetterAuth(env, request);
  const session = await getBetterAuthSession(auth, env, request);
  if (!session) throw new AppError(401, "Unauthorized");
  return session.user.id;
}

export async function requireBridgeOrUiUserId(
  env: WorkerEnv,
  request: Request,
): Promise<string> {
  const token = bearerToken(request);
  if (token) {
    const deviceUser = await lookupDeviceTokenUser(
      env,
      token,
      ["bridge", "importer"],
    );
    if (deviceUser) return deviceUser;
    if (await verifyStaticBridgeToken(env, token)) {
      const ownerId = await firstOwnerId(env);
      if (ownerId) return ownerId;
    }
  }
  return requireUiUserId(env, request);
}

export async function requireImporterOrUiUserId(
  env: WorkerEnv,
  request: Request,
): Promise<string> {
  const token = bearerToken(request);
  if (token) {
    const deviceUser = await lookupDeviceTokenUser(env, token, ["importer"]);
    if (deviceUser) return deviceUser;
  }
  return requireUiUserId(env, request);
}

export function installAppErrorHandler(
  app: Hono<{ Bindings: WorkerEnv }>,
): void {
  app.onError((error, context) => {
    const suppliedRequestId =
      context.req.header("x-request-id")?.trim() ?? "";
    const requestId = suppliedRequestId || crypto.randomUUID();
    let status = 500;
    let message = "Internal server error";
    const headers = new Headers();

    if (error instanceof AppError) {
      status = error.status;
      if (status >= 500) {
        message = "Internal server error";
        console.error(JSON.stringify({
          level: "error",
          event: "worker_error",
          request_id: requestId,
          error_name: error.name,
          status,
        }));
      } else {
        message = error.publicMessage;
      }
      error.headers.forEach((value, name) => {
        headers.append(name, value);
      });
    } else if (status >= 500) {
      console.error(JSON.stringify({
        level: "error",
        event: "worker_error",
        request_id: requestId,
        error_name: error instanceof Error ? error.name : "UnknownError",
      }));
    }

    const body = status >= 500
      ? { error: message, request_id: requestId }
      : { error: message, request_id: requestId };
    headers.set("X-Request-ID", requestId);
    return jsonResponse(status, body, headers);
  });
}
