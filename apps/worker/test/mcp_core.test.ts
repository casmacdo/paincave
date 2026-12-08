import { env, exports } from "cloudflare:workers";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { describe, expect, it } from "vitest";

const MCP_TOKEN = "workerd-test-mcp-bearer-token-0123456789";

function mcpHeaders(): HeadersInit {
  return {
    Accept: "application/json, text/event-stream",
    "Content-Type": "application/json",
    Authorization: `Bearer ${MCP_TOKEN}`,
  };
}

async function callTool(name: string, argumentsValue: Record<string, unknown>) {
  const response = await exports.default.fetch(
    new Request("http://127.0.0.1:8787/mcp", {
      method: "POST",
      headers: mcpHeaders(),
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: crypto.randomUUID(),
        method: "tools/call",
        params: { name, arguments: argumentsValue },
      }),
    }),
  );
  expect(response.status).toBe(200);
  const body = await response.json<{
    result: {
      isError: boolean;
      structuredContent: Record<string, unknown>;
    };
  }>();
  return body.result;
}

describe("Remote MCP server", () => {
  it("uses the official SDK client and lists contract-backed tools", async () => {
    const transport = new StreamableHTTPClientTransport(
      new URL("http://127.0.0.1:8787/mcp"),
      {
        requestInit: {
          headers: { Authorization: `Bearer ${MCP_TOKEN}` },
        },
        fetch: async (input, init) => {
          const request = input instanceof Request
            ? input
            : new Request(input, init);
          return exports.default.fetch(request);
        },
      },
    );
    const client = new Client({
      name: "paincave-workerd-test",
      version: "1.0.0",
    });
    await client.connect(transport);
    const listed = await client.listTools();
    const names = listed.tools.map((tool) => tool.name);
    expect(names).toContain("get_athlete_context");
    expect(names).toContain("schedule_batch");
    expect(names).toContain("save_memory_note");
    await client.close();
  }, 15_000);

  it("dry-runs duplicate batch dates and rolls back invalid batches", async () => {
    const created = await callTool("create_workout", {
      spec: {
        schema_version: 1,
        sport: "cycling",
        name: "MCP Batch",
        category: "endurance",
        steps: [
          { type: "steady", duration_s: 600, target_watts: 200 },
        ],
      },
    });
    expect(created.isError).toBe(false);
    const workoutId = created.structuredContent.workout_id;
    expect(typeof workoutId).toBe("string");

    const dryRun = await callTool("schedule_batch", {
      dry_run: true,
      sessions: [
        {
          scheduled_date: "2026-12-10",
          workout_id: workoutId,
        },
        {
          scheduled_date: "2026-12-10",
          workout_id: workoutId,
        },
      ],
    });
    expect(dryRun.isError).toBe(false);
    expect(dryRun.structuredContent.scheduled).toBe(false);
    expect(dryRun.structuredContent.errors).toHaveLength(1);

    const rollback = await callTool("schedule_batch", {
      dry_run: false,
      sessions: [
        {
          scheduled_date: "2026-12-11",
          workout_id: workoutId,
        },
        {
          scheduled_date: "2026-12-12",
          workout_id: "missing-workout",
        },
      ],
    });
    expect(rollback.isError).toBe(false);
    expect(rollback.structuredContent.scheduled).toBe(false);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName("default-owner"));
    const planned = await stub.listPlannedSessions(
      "2026-12-11",
      "2026-12-12",
    );
    expect(planned).toEqual([]);
  });

  it("returns structured content for athlete context", async () => {
    const result = await callTool("get_athlete_context", {});
    expect(result.isError).toBe(false);
    expect(result.structuredContent.profile).toBeDefined();
  });
});
