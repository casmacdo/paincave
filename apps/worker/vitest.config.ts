import { cloudflareTest } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [
    cloudflareTest({
      wrangler: {
        configPath: "./wrangler.jsonc",
      },
      miniflare: {
        bindings: {
          APP_ENV: "development",
          BUILD_SHA: "test",
          BETTER_AUTH_SECRET: "workerd-test-better-auth-secret-0123456789",
          SESSION_SIGNING_SECRET: "workerd-test-session-secret-0123456789",
          GOOGLE_CLIENT_ID: "test-google-client-id",
          GOOGLE_CLIENT_SECRET: "test-google-client-secret",
        },
      },
    }),
  ],
  test: {
    isolate: true,
    fileParallelism: false,
    maxWorkers: 1,
    minWorkers: 1,
    setupFiles: ["./test/setup.ts"],
  },
});
