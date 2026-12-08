import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import { withSecurityHeaders } from "../lib/security";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  jsonResponse,
  requireBridgeOrUiUserId,
  requireUiUserId,
  readString,
} from "../services/errors";
import {
  buildStravaAuthorizeUrl,
  exchangeStravaCode,
  isStravaConfigured,
  uploadFitToStrava,
  type StravaEnv,
} from "../services/stravaClient";

const STATE_TTL_SECONDS = 600;
const SECURE_STATE_COOKIE = "__Secure-paincave_strava_state";
const STATE_COOKIE = "paincave_strava_state";

async function sha256Hex(value: string): Promise<string> {
  const digest = await crypto.subtle.digest(
    "SHA-256",
    new TextEncoder().encode(value),
  );
  return Array.from(new Uint8Array(digest))
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
}

function cookieValue(request: Request, name: string): string | null {
  const header = request.headers.get("Cookie") ?? "";
  for (const part of header.split(";")) {
    const [key, ...rest] = part.trim().split("=");
    if (key === name) return rest.join("=");
  }
  return null;
}

function secureCookie(request: Request, env: StravaEnv): boolean {
  if (env.PUBLIC_APP_URL?.trim()) {
    try {
      return new URL(env.PUBLIC_APP_URL).protocol === "https:";
    } catch {
      return false;
    }
  }
  return new URL(request.url).protocol === "https:";
}

function clearCookie(name: string, secure: boolean): string {
  return `${name}=; Path=/api/strava/callback; HttpOnly; SameSite=Lax; Max-Age=0${secure ? "; Secure" : ""}`;
}

function randomState(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(24));
  return Array.from(bytes)
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
}

function withClearedState(
  response: Response,
  request: Request,
  env: StravaEnv,
): Response {
  const secure = secureCookie(request, env);
  const headers = new Headers(response.headers);
  headers.append("Set-Cookie", clearCookie(SECURE_STATE_COOKIE, true));
  headers.append("Set-Cookie", clearCookie(STATE_COOKIE, secure));
  return withSecurityHeaders(
    new Response(response.body, {
      status: response.status,
      statusText: response.statusText,
      headers,
    }),
  );
}

export function registerStravaRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  const stravaEnv = env as StravaEnv;

  app.get("/api/strava/status", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const connection = await stub.getProviderCredentials("strava");
    return jsonResponse(200, {
      configured: isStravaConfigured(stravaEnv),
      connected: connection !== null,
      athlete_external_id: connection
        ? readString(connection, ["external_athlete_id", "externalAthleteId"]) || null
        : null,
      scope: connection
        ? readString(connection, ["scope"]) || null
        : null,
      expires_at: connection && typeof connection.expires_at === "number"
        ? connection.expires_at
        : null,
    });
  });

  app.get("/api/strava/connect", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    if (!isStravaConfigured(stravaEnv)) {
      throw new AppError(503, "Strava OAuth is not configured");
    }
    const rawState = randomState();
    const stateHash = await sha256Hex(rawState);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    if (stub.registerStravaOAuthState) {
      await stub.registerStravaOAuthState(
        stateHash,
        Math.floor(Date.now() / 1000) + STATE_TTL_SECONDS,
      );
    }
    const authorizeUrl = buildStravaAuthorizeUrl(
      stravaEnv,
      context.req.raw,
      rawState,
    );
    const secure = secureCookie(context.req.raw, stravaEnv);
    const stateCookie =
      `${secure ? SECURE_STATE_COOKIE : STATE_COOKIE}=${stateHash}; ` +
      `Path=/api/strava/callback; HttpOnly; SameSite=Lax; ` +
      `Max-Age=${STATE_TTL_SECONDS}${secure ? "; Secure" : ""}`;
    if (new URL(context.req.url).searchParams.get("mode") === "json") {
      return jsonResponse(
        200,
        { authorize_url: authorizeUrl },
        new Headers({ "Set-Cookie": stateCookie }),
      );
    }
    return withSecurityHeaders(
      new Response(null, {
        status: 302,
        headers: new Headers({
          Location: authorizeUrl,
          "Set-Cookie": stateCookie,
        }),
      }),
    );
  });

  app.get("/api/strava/callback", async (context) => {
    const request = context.req.raw;
    const url = new URL(request.url);
    const denied = url.searchParams.get("error");
    if (denied) {
      return withClearedState(
        jsonResponse(400, { error: `Strava authorization denied: ${denied}` }),
        request,
        stravaEnv,
      );
    }
    const state = url.searchParams.get("state")?.trim() ?? "";
    const code = url.searchParams.get("code")?.trim() ?? "";
    if (!state || !code) {
      return withClearedState(
        jsonResponse(400, { error: "Missing state or code" }),
        request,
        stravaEnv,
      );
    }
    const scope = url.searchParams.get("scope");
    if (scope
      && !scope
        .split(/[,\s]+/)
        .some((item) => item.trim().toLowerCase() === "activity:write")) {
      return withClearedState(
        jsonResponse(
          400,
          { error: "Strava authorization requires activity:write scope" },
        ),
        request,
        stravaEnv,
      );
    }

    let userId: string;
    try {
      userId = await requireUiUserId(env, request);
    } catch (error) {
      if (error instanceof AppError) {
        return withClearedState(
          jsonResponse(error.status, { error: error.publicMessage }),
          request,
          stravaEnv,
        );
      }
      throw error;
    }

    const cookieHash =
      cookieValue(request, secureCookie(request, stravaEnv)
        ? SECURE_STATE_COOKIE
        : STATE_COOKIE)
      ?? cookieValue(request, SECURE_STATE_COOKIE)
      ?? cookieValue(request, STATE_COOKIE);
    const stateHash = await sha256Hex(state);
    if (!cookieHash
      || cookieHash.length !== stateHash.length) {
      return withClearedState(
        jsonResponse(400, { error: "Missing or mismatched OAuth state cookie" }),
        request,
        stravaEnv,
      );
    }
    let mismatch = 0;
    for (let index = 0; index < stateHash.length; index += 1) {
      mismatch |= cookieHash.charCodeAt(index) ^ stateHash.charCodeAt(index);
    }
    if (mismatch !== 0) {
      return withClearedState(
        jsonResponse(400, { error: "Missing or mismatched OAuth state cookie" }),
        request,
        stravaEnv,
      );
    }

    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    if (stub.consumeStravaOAuthState) {
      const consumed = await stub.consumeStravaOAuthState(stateHash);
      if (!consumed.consumed) {
        return withClearedState(
          jsonResponse(400, { error: "Invalid or already consumed OAuth state" }),
          request,
          stravaEnv,
        );
      }
    }
    try {
      await exchangeStravaCode(stravaEnv, stub, code);
    } catch (error) {
      const message = error instanceof Error
        ? error.message
        : "Strava OAuth token exchange failed";
      return withClearedState(
        jsonResponse(
          message.toLowerCase().includes("scope")
            ? 400
            : 502,
          { error: message },
        ),
        request,
        stravaEnv,
      );
    }
    return withClearedState(
      withSecurityHeaders(
        new Response(null, {
          status: 302,
          headers: new Headers({ Location: "/#settings" }),
        }),
      ),
      request,
      stravaEnv,
    );
  });

  app.delete("/api/strava/disconnect", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    await stub.deleteProviderCredentials("strava");
    return jsonResponse(200, { ok: true, connected: false });
  });

  app.post("/api/strava/retry/:rideUuid", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireBridgeOrUiUserId(
      env,
      context.req.raw,
    );
    const rideUuid = decodeURIComponent(context.req.param("rideUuid"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const outcome = await uploadFitToStrava(stravaEnv, stub, rideUuid);
    if (!outcome) throw new AppError(404, "Ride not found");
    return jsonResponse(200, outcome);
  });
}
