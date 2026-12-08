import { DurableObject } from "cloudflare:workers";

export class UserVaultDO extends DurableObject<Env> {
  override async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    if (url.pathname === "/health") {
      return new Response(
        JSON.stringify({ ok: true, class: "UserVaultDO" }),
        {
          status: 200,
          headers: { "Content-Type": "application/json; charset=utf-8" },
        },
      );
    }
    return new Response("Not implemented", { status: 501 });
  }
}
