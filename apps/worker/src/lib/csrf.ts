import { resolvePublicOrigin } from "./better-auth";
import { securityJson } from "./security";
import type { WorkerEnv } from "./types";

function normalizedOrigin(value: string): string | null {
  try {
    const url = new URL(value);
    if (url.protocol !== "http:" && url.protocol !== "https:") return null;
    if (url.username || url.password || url.pathname !== "/" || url.search || url.hash) {
      return null;
    }
    return url.origin;
  } catch {
    return null;
  }
}

export function verifyMutationCsrf(
  env: WorkerEnv,
  request: Request,
): Response | null {
  if (!["POST", "PUT", "PATCH", "DELETE"].includes(request.method)) {
    return null;
  }

  const fetchSite = request.headers.get("Sec-Fetch-Site")?.trim().toLowerCase();
  if (fetchSite === "cross-site" || fetchSite === "same-site") {
    return securityJson(403, { error: "Cross-site request rejected" });
  }

  const originHeader = request.headers.get("Origin");
  if (!originHeader) return null;
  const origin = normalizedOrigin(originHeader);
  if (!origin) {
    return securityJson(403, { error: "Cross-origin request rejected" });
  }

  const requestOrigin = new URL(request.url).origin;
  const publicOrigin = resolvePublicOrigin(env, request);
  if (
    origin.toLowerCase() !== requestOrigin.toLowerCase() &&
    origin.toLowerCase() !== publicOrigin.toLowerCase()
  ) {
    return securityJson(403, { error: "Cross-origin request rejected" });
  }
  return null;
}

export const verifyCookieCsrf = verifyMutationCsrf;
