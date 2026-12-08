import { Hono } from "hono";

import {
  createBetterAuth,
  getBetterAuthSession,
  isGoogleConfigured,
  resolveAuthSecret,
  isLocalPreviewRequest,
  parseAllowedEmails,
} from "./lib/better-auth";
import { verifyMutationCsrf } from "./lib/csrf";
import {
  createDeviceToken,
  deleteDeviceToken,
  listDeviceTokens,
} from "./lib/device-tokens";
import { handleLocalPreview } from "./lib/local-preview";
import { securityJson, withSecurityHeaders } from "./lib/security";
import type { WorkerEnv } from "./lib/types";
import { registerAthleteRoutes } from "./routes/athlete";
import { registerCalendarRoutes } from "./routes/calendar";
import { registerFitnessRoutes } from "./routes/fitness";
import { registerGarminRoutes } from "./routes/garmin";
import { registerImportRoutes } from "./routes/import";
import { registerMigrationRoutes } from "./routes/migration";
import { registerRideRoutes } from "./routes/rides";
import { registerRouteRoutes } from "./routes/routes";
import { registerStravaRoutes } from "./routes/strava";
import { registerWorkoutRoutes } from "./routes/workouts";
import { installAppErrorHandler } from "./services/errors";
import { authenticateMcpRequest } from "./mcp/auth";
import { registerMcpOAuthRoutes } from "./mcp/oauthRoutes";
import { handleMcpRequest } from "./mcp/server";

export { UserVaultDO } from "./do/userVault";

function clearCookieHeader(name: string, secure: boolean): string {
  return `${name}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0${secure ? "; Secure" : ""}`;
}

export function createApp(env: WorkerEnv) {
  const app = new Hono<{ Bindings: WorkerEnv }>();
  installAppErrorHandler(app);

  app.get("/api/health", () =>
    securityJson(200, {
      ok: true,
      status: "ok",
      app_env: env.APP_ENV ?? "development",
    }),
  );

  app.get("/api/version", () =>
    securityJson(200, {
      app_env: env.APP_ENV ?? "development",
      build_sha: env.BUILD_SHA ?? "dev",
    }),
  );

  app.get("/api/auth/me", async (context) => {
    if (!resolveAuthSecret(env)) {
      return securityJson(503, { error: "Authentication secret is not configured" });
    }
    try {
      const auth = createBetterAuth(env, context.req.raw);
      const session = await getBetterAuthSession(auth, env, context.req.raw);
      const ownerCount = await env.DIRECTORY_DB.prepare(
        "SELECT COUNT(*) AS count FROM user",
      ).first<number>("count");
      const hasOwner = (ownerCount ?? 0) > 0;
      const allowed = parseAllowedEmails(env);
      return securityJson(200, {
        authenticated: session !== null,
        configured: true,
        auth_mode: session ? "better_auth" : null,
        user: session?.user ?? null,
        has_owner: hasOwner,
        owner_email_restricted: allowed.length > 0,
        allow_registration: allowed.length > 0 || !hasOwner,
        local_preview: isLocalPreviewRequest(env, context.req.raw),
        providers: {
          google: isGoogleConfigured(env),
        },
      });
    } catch {
      return securityJson(500, { error: "Failed to verify authentication" });
    }
  });

  app.get("/api/auth/status", async (context) => {
    if (!resolveAuthSecret(env)) {
      return securityJson(503, { error: "Authentication secret is not configured" });
    }
    const auth = createBetterAuth(env, context.req.raw);
    const session = await getBetterAuthSession(auth, env, context.req.raw);
    const ownerCount = await env.DIRECTORY_DB.prepare(
      "SELECT COUNT(*) AS count FROM user",
    ).first<number>("count");
    const allowed = parseAllowedEmails(env);
    return securityJson(200, {
      authenticated: session !== null,
      configured: true,
      auth_mode: session ? "better_auth" : null,
      user: session?.user ?? null,
      has_owner: (ownerCount ?? 0) > 0,
      owner_email_restricted: allowed.length > 0,
      allow_registration: allowed.length > 0 || (ownerCount ?? 0) === 0,
      local_preview: isLocalPreviewRequest(env, context.req.raw),
      providers: { google: isGoogleConfigured(env) },
    });
  });

  app.get("/api/auth/get-session", async (context) => {
    if (!resolveAuthSecret(env)) {
      return securityJson(503, { error: "Authentication secret is not configured" });
    }
    const auth = createBetterAuth(env, context.req.raw);
    const session = await getBetterAuthSession(auth, env, context.req.raw);
    if (!session) return securityJson(200, null);
    return securityJson(200, {
      session: { token: session.token },
      user: session.user,
    });
  });

  app.post("/api/auth/local-preview", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    return handleLocalPreview(env, context.req.raw);
  });

  app.post("/api/auth/logout", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    if (!resolveAuthSecret(env)) {
      return securityJson(503, { error: "Authentication secret is not configured" });
    }
    const auth = createBetterAuth(env, context.req.raw);
    const session = await getBetterAuthSession(auth, env, context.req.raw);
    if (session) {
      await env.DIRECTORY_DB.prepare("DELETE FROM session WHERE token = ?")
        .bind(session.token)
        .run();
    }
    const secure = new URL(context.req.url).protocol === "https:";
    const headers = new Headers({
      "Content-Type": "application/json; charset=utf-8",
      "Set-Cookie": clearCookieHeader(
        "__Secure-better-auth.session_token",
        true,
      ),
    });
    headers.append(
      "Set-Cookie",
      clearCookieHeader("better-auth.session_token", secure),
    );
    const response = new Response(JSON.stringify({ ok: true, success: true }), {
      status: 200,
      headers,
    });
    return withSecurityHeaders(response);
  });

  app.post("/api/auth/sign-out", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    if (!resolveAuthSecret(env)) {
      return securityJson(503, { error: "Authentication secret is not configured" });
    }
    const auth = createBetterAuth(env, context.req.raw);
    const session = await getBetterAuthSession(auth, env, context.req.raw);
    if (session) {
      await env.DIRECTORY_DB.prepare("DELETE FROM session WHERE token = ?")
        .bind(session.token)
        .run();
    }
    return securityJson(200, { ok: true });
  });

  app.post("/api/auth/login", (context) =>
    securityJson(404, { error: "Not found" }),
  );
  app.post("/api/auth/sign-in/email", (context) =>
    securityJson(400, { error: "Email and password authentication is disabled" }),
  );

  app.get("/api/auth/tokens", (context) =>
    listDeviceTokens(env, context.req.raw),
  );
  app.get("/api/auth/device-tokens", (context) =>
    listDeviceTokens(env, context.req.raw),
  );
  app.post("/api/auth/tokens", (context) =>
    createDeviceToken(env, context.req.raw),
  );
  app.post("/api/auth/device-tokens", (context) =>
    createDeviceToken(env, context.req.raw),
  );
  app.delete("/api/auth/tokens/:tokenHash", (context) =>
    deleteDeviceToken(env, context.req.raw, context.req.param("tokenHash")),
  );
  app.delete("/api/auth/device-tokens/:tokenHash", (context) =>
    deleteDeviceToken(env, context.req.raw, context.req.param("tokenHash")),
  );

  registerAthleteRoutes(app, env);
  registerWorkoutRoutes(app, env);
  registerCalendarRoutes(app, env);
  registerRideRoutes(app, env);
  registerFitnessRoutes(app, env);
  registerRouteRoutes(app, env);
  registerImportRoutes(app, env);
  registerMigrationRoutes(app, env);
  registerGarminRoutes(app, env);
  registerStravaRoutes(app, env);
  registerMcpOAuthRoutes(app, env);

  app.all("/mcp", async (context) => {
    const origin = context.req.header("Origin");
    if (origin) {
      let allowed: string[] = [];
      try {
        allowed.push(new URL(context.req.url).origin);
        const publicUrl = env.PUBLIC_APP_URL?.trim() || env.BETTER_AUTH_URL?.trim();
        if (publicUrl) allowed.push(new URL(publicUrl).origin);
      } catch {
        allowed = [];
      }
      if (!allowed.includes(origin)) {
        return securityJson(403, { error: "Cross-origin MCP request rejected" });
      }
    }
    const auth = await authenticateMcpRequest(env, context.req.raw);
    if (!auth.ok) return auth.response;
    const response = await handleMcpRequest(env, context.req.raw, auth.userId);
    return withSecurityHeaders(response);
  });

  app.all("/api/auth/*", async (context) => {
    if (!resolveAuthSecret(env)) {
      return securityJson(503, { error: "Authentication secret is not configured" });
    }
    try {
      const auth = createBetterAuth(env, context.req.raw);
      return await auth.handler(context.req.raw);
    } catch {
      return securityJson(500, { error: "Authentication request failed" });
    }
  });

  app.get("*", async (context) => {
    if (context.req.path.startsWith("/api/")) {
      return securityJson(404, { error: "Not found" });
    }
    try {
      const asset = await env.ASSETS.fetch(context.req.raw);
      return withSecurityHeaders(asset);
    } catch {
      return securityJson(404, { error: "Not found" });
    }
  });

  app.post("*", (context) => {
    if (context.req.path.startsWith("/api/")) {
      return securityJson(404, { error: "Not found" });
    }
    return withSecurityHeaders(new Response(null, { status: 204 }));
  });

  app.delete("*", (context) => {
    if (context.req.path.startsWith("/api/")) {
      return securityJson(404, { error: "Not found" });
    }
    return withSecurityHeaders(new Response(null, { status: 204 }));
  });

  app.notFound((context) =>
    securityJson(404, { error: "Not found" }),
  );

  return app;
}

export default {
  async fetch(request, env, ctx): Promise<Response> {
    const app = createApp(env);
    return app.fetch(request, env, ctx);
  },
} satisfies ExportedHandler<Env>;
