import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const securityHeaders = {
  "Content-Security-Policy":
    "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https://*.mapillary.com https://*.fbcdn.net https://*.panoramax.xyz https://*.panoramax.fr https://panoramax.ign.fr https://panoramax.openstreetmap.fr https://*.openfreemap.org https://s3.amazonaws.com https://*.tile.openstreetmap.org https://demotiles.maplibre.org; connect-src 'self' ws://127.0.0.1:8765 wss://127.0.0.1:8765 https://*.mapillary.com https://*.fbcdn.net https://*.panoramax.xyz https://*.panoramax.fr https://panoramax.ign.fr https://panoramax.openstreetmap.fr https://*.openfreemap.org https://s3.amazonaws.com https://*.tile.openstreetmap.org https://demotiles.maplibre.org; worker-src 'self' blob:; font-src 'self' data:",
  "Referrer-Policy": "strict-origin-when-cross-origin",
  "X-Content-Type-Options": "nosniff",
};

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    port: 5173,
    headers: securityHeaders,
  },
  preview: {
    port: 4173,
    headers: securityHeaders,
  },
});
