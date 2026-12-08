export type WorkerEnv = Env & {
  BETTER_AUTH_SECRET?: string;
  SESSION_SIGNING_SECRET?: string;
  GOOGLE_CLIENT_ID?: string;
  GOOGLE_CLIENT_SECRET?: string;
  ALLOWED_USER_EMAILS?: string;
  ALLOWED_OWNER_EMAIL?: string;
  PUBLIC_APP_URL?: string;
  BETTER_AUTH_URL?: string;
  BRIDGE_DEVICE_TOKEN?: string;
  MCP_BEARER_TOKEN?: string;
  PAINCAVE_MIGRATION_SECRET?: string;
};
