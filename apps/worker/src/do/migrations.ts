import {
  USER_VAULT_SCHEMA_STATEMENTS,
  USER_VAULT_SCHEMA_VERSION,
} from "./schema";

export async function runUserVaultMigrations(sql: SqlStorage): Promise<void> {
  sql.exec("PRAGMA foreign_keys = ON");

  const migrationTable = USER_VAULT_SCHEMA_STATEMENTS[0];
  if (migrationTable === undefined) {
    throw new Error("User vault schema migration table is missing");
  }
  sql.exec(migrationTable);

  const applied = sql
    .exec<{ version: number }>(
      "SELECT version FROM _vault_migrations WHERE version = ?",
      USER_VAULT_SCHEMA_VERSION,
    )
    .toArray();
  if (applied.length > 0) return;

  for (const statement of USER_VAULT_SCHEMA_STATEMENTS.slice(1)) {
    sql.exec(statement);
  }

  sql.exec(
    "INSERT OR IGNORE INTO _vault_migrations (version, applied_at) VALUES (?, ?)",
    USER_VAULT_SCHEMA_VERSION,
    new Date().toISOString(),
  );
}
