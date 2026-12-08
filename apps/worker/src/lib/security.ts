export const SECURITY_CSP =
  "default-src 'self'; base-uri 'self'; object-src 'none'; frame-ancestors 'none'; " +
  "script-src 'self'; style-src 'self' 'unsafe-inline'; " +
  "img-src 'self' data: blob: https://*.mapillary.com https://*.fbcdn.net https://*.panoramax.xyz https://*.panoramax.fr " +
  "https://panoramax.ign.fr https://panoramax.openstreetmap.fr https://*.openfreemap.org https://s3.amazonaws.com " +
  "https://*.tile.openstreetmap.org https://demotiles.maplibre.org; " +
  "connect-src 'self' ws: wss: https://*.mapillary.com https://*.fbcdn.net https://*.panoramax.xyz https://*.panoramax.fr " +
  "https://panoramax.ign.fr https://panoramax.openstreetmap.fr https://*.openfreemap.org https://s3.amazonaws.com " +
  "https://*.tile.openstreetmap.org https://demotiles.maplibre.org; " +
  "font-src 'self' data:; worker-src 'self' blob:";

export function withSecurityHeaders(response: Response): Response {
  const headers = new Headers(response.headers);
  headers.set("Content-Security-Policy", SECURITY_CSP);
  headers.set("Strict-Transport-Security", "max-age=31536000; includeSubDomains");
  headers.set("X-Content-Type-Options", "nosniff");
  headers.set("X-Frame-Options", "DENY");
  headers.set("Referrer-Policy", "strict-origin-when-cross-origin");
  return new Response(response.body, {
    status: response.status,
    statusText: response.statusText,
    headers,
  });
}

export function securityJson(status: number, body: object | null): Response {
  return withSecurityHeaders(
    new Response(JSON.stringify(body), {
      status,
      headers: { "Content-Type": "application/json; charset=utf-8" },
    }),
  );
}
