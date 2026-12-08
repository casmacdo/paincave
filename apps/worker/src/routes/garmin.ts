import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  jsonResponse,
  readNumber,
  readString,
  requireUiUserId,
} from "../services/errors";
import {
  connectGarminPersonalKey,
  GarminClientError,
} from "../services/garminClient";
import {
  syncGarminUser,
  type GarminSyncOptions,
  type GarminSyncResult,
} from "../services/garminSync";

async function readJsonBody(
  request: Request,
): Promise<Record<string, unknown> | null> {
  if (!request.headers.get("Content-Type")?.includes("application/json")) {
    return null;
  }
  try {
    const value: unknown = await request.json();
    return isRecord(value) ? value : null;
  } catch {
    throw new AppError(400, "Invalid JSON body");
  }
}

async function garminStatus(
  env: WorkerEnv,
  userId: string,
): Promise<Response> {
  const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
  const connection = await stub.getProviderCredentials("garmin_personal");
  if (!connection) {
    return jsonResponse(200, {
      connected: false,
      last_sync_at: null,
      last_error: null,
      token_expires_at: null,
    });
  }
  return jsonResponse(200, {
    connected: true,
    last_sync_at: readString(connection, ["last_sync_at", "lastSyncAt"]) || null,
    last_error: readString(connection, ["last_error", "lastError"]) || null,
    token_expires_at:
      typeof connection.expires_at === "number"
        ? connection.expires_at
        : null,
  });
}

export function registerGarminRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/api/garmin/status", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    return garminStatus(env, userId);
  });

  app.post("/api/garmin/connect", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    const apiKey = readString(body, ["api_key", "apiKey"]).trim();
    if (!apiKey) throw new AppError(400, "api_key is required");
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    try {
      await connectGarminPersonalKey(stub, apiKey);
    } catch (error) {
      if (error instanceof GarminClientError) {
        const status = error.isRateLimited()
          ? 429
          : error.isAuthFailed()
            ? 400
            : 502;
        throw new AppError(status, error.message);
      }
      throw error;
    }
    return garminStatus(env, userId).then(async (response) => {
      const status = await response.clone().json<Record<string, unknown>>();
      return jsonResponse(200, { ok: true, status });
    });
  });

  app.post("/api/garmin/sync", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    const options: GarminSyncOptions = {
      days: body && typeof body.days === "number"
        ? Math.max(1, Math.min(31, Math.floor(body.days)))
        : undefined,
      start_date: readString(body ?? {}, ["start_date", "startDate"]) || undefined,
      end_date: readString(body ?? {}, ["end_date", "endDate"]) || undefined,
      skip_pmc_recompute: body?.skip_pmc_recompute === true,
      max_activities: body && typeof body.max_activities === "number"
        ? readNumber(body, ["max_activities", "maxActivities"], 1)
        : 1,
      include_biometrics: body?.include_biometrics !== false,
    };
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    let result: GarminSyncResult;
    try {
      result = await syncGarminUser(
        { env, vault: stub, userId },
        options,
      );
    } catch (error) {
      if (error instanceof GarminClientError) {
        if (error.isAuthFailed()) {
          throw new AppError(400, error.message);
        }
        if (error.isRateLimited()) {
          throw new AppError(429, error.message);
        }
      }
      throw error;
    }
    if (result.has_more && stub.scheduleGarminAlarm) {
      await stub.scheduleGarminAlarm(100);
    }
    return jsonResponse(
      result.rate_limited ? 429 : result.ok ? 200 : 400,
      result,
    );
  });

  app.delete("/api/garmin/disconnect", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    await stub.deleteProviderCredentials("garmin_personal");
    if (stub.setGarminSyncCursor) await stub.setGarminSyncCursor(null);
    return jsonResponse(200, { ok: true });
  });
}
