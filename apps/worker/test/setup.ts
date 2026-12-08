import { env } from "cloudflare:workers";
import migration from "../migrations/0001_better_auth.sql";
import mcpMigration from "../migrations/0002_mcp_oauth.sql";
import { beforeAll } from "vitest";

beforeAll(async () => {
  for (const sql of [migration, mcpMigration]) {
    const statements = sql
      .split(";")
      .map((statement) => statement.trim())
      .filter((statement) => statement.length > 0);
    await env.DIRECTORY_DB.batch(
      statements.map((statement) => env.DIRECTORY_DB.prepare(statement)),
    );
  }
});
