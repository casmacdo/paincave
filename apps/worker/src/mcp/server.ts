import { Server } from "@modelcontextprotocol/sdk/server/index.js";
import { WebStandardStreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/webStandardStreamableHttp.js";
import {
  CallToolRequestSchema,
  ListToolsRequestSchema,
} from "@modelcontextprotocol/sdk/types.js";

import type { WorkerEnv } from "../lib/types";
import { dispatchReadTool } from "./readTools";
import { dispatchWriteTool } from "./writeTools";
import {
  readToolJsonSchemas,
  writeToolJsonSchemas,
} from "./jsonSchemas";

const READ_DESCRIPTIONS: Record<string, string> = {
  get_health_and_training_brief: "Single-call holistic training readiness snapshot.",
  get_biometrics_history: "Fetch readiness biometrics and baseline comparisons.",
  get_athlete_context: "Return athlete thresholds, blocks, and memory notes.",
  get_fitness_overview: "Return PMC, training load, and power trends.",
  list_recent_rides: "Deprecated ride alias; prefer list_activities.",
  list_activities: "List multi-sport activities with optional date and sport filters.",
  get_ride_detail: "Deprecated ride alias; prefer get_activity_detail.",
  get_activity_detail: "Fetch full activity metrics, intervals, peaks, and laps.",
  get_ride_timeseries: "Decode and downsample stored ride telemetry.",
  get_calendar: "Fetch planned sessions and completed activities.",
  list_workouts: "List non-archived workouts.",
  get_workout: "Fetch a complete workout specification.",
  export_workout: "Export a workout as ZWO, ERG, MRC, or FIT.",
  compare_activities: "Compare physiological metrics across activities.",
  get_aerobic_trends: "Return aerobic efficiency and decoupling trends.",
  get_training_history_summary: "Return compact multi-year training rollups.",
};

const WRITE_DESCRIPTIONS: Record<string, string> = {
  create_workout: "Validate and optionally save a workout.",
  update_workout: "Update an existing workout.",
  schedule_workout: "Schedule or dry-run a workout.",
  schedule_batch: "Atomically schedule or dry-run multiple workouts.",
  move_or_cancel_session: "Move, skip, or delete a planned session.",
  upsert_training_block: "Create or update a training block.",
  save_memory_note: "Save durable coaching or health memory.",
  update_memory_note: "Update a coaching memory note.",
  archive_memory_note: "Archive an obsolete memory note.",
  update_activity_metadata: "Update activity metadata or debrief fields.",
  archive_workout: "Archive a workout.",
  save_coaching_note: "Deprecated alias; prefer save_memory_note.",
  archive_coaching_note: "Deprecated alias; prefer archive_memory_note.",
  log_threshold_update: "Append a dated athlete threshold snapshot.",
};

function toolText(structured: Record<string, unknown>): string {
  try {
    return JSON.stringify(structured, null, 2);
  } catch {
    return "{}";
  }
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : "MCP tool execution failed";
}

export async function handleMcpRequest(
  env: WorkerEnv,
  request: Request,
  userId: string,
): Promise<Response> {
  const transport = new WebStandardStreamableHTTPServerTransport({
    sessionIdGenerator: undefined,
    enableJsonResponse: true,
  });
  const server = new Server({
    name: "paincave-mcp",
    version: "0.1.0",
  }, {
    capabilities: { tools: { listChanged: false } },
  });

  const tools = [
    ...Object.entries(readToolJsonSchemas).map(([name, inputSchema]) => ({
      name,
      description: READ_DESCRIPTIONS[name] ?? name,
      inputSchema,
    })),
    ...Object.entries(writeToolJsonSchemas).map(([name, inputSchema]) => ({
      name,
      description: WRITE_DESCRIPTIONS[name] ?? name,
      inputSchema,
    })),
  ];

  server.setRequestHandler(ListToolsRequestSchema, async () => ({ tools }));
  server.setRequestHandler(CallToolRequestSchema, async (call) => {
    const name = call.params.name;
    const argumentValue: unknown = call.params.arguments ?? {};
    if (typeof argumentValue !== "object"
      || argumentValue === null
      || Array.isArray(argumentValue)) {
      return {
        isError: true,
        content: [{ type: "text", text: "Tool arguments must be an object" }],
      };
    }
    const args = argumentValue as Record<string, unknown>;
    try {
      const structured = Object.prototype.hasOwnProperty.call(
        readToolJsonSchemas,
        name,
      )
        ? await dispatchReadTool(env, userId, name, args)
        : await dispatchWriteTool(env, userId, name, args);
      if (!structured) {
        return {
          isError: true,
          content: [{ type: "text", text: `Unknown MCP tool: ${name}` }],
        };
      }
      const text = toolText(structured);
      let plainStructured: Record<string, unknown>;
      try {
        const parsed: unknown = JSON.parse(text);
        plainStructured =
          typeof parsed === "object" && parsed !== null && !Array.isArray(parsed)
            ? (parsed as Record<string, unknown>)
            : {};
      } catch {
        plainStructured = {};
      }
      return {
        isError: false,
        content: [{ type: "text", text }],
        structuredContent: plainStructured,
      };
    } catch (error) {
      return {
        isError: true,
        content: [{ type: "text", text: errorText(error) }],
      };
    }
  });

  await server.connect(transport);
  return transport.handleRequest(request);
}
