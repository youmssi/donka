import { addresses, check } from "../wake.mjs";

/** `GET /api/status`: each service's state, and whether the demo is ready. Never cached. */
export async function GET() {
  const headers = { "cache-control": "no-store" };
  let services;
  try {
    services = addresses(process.env);
  } catch (error) {
    return Response.json({ error: error.message }, { status: 500, headers });
  }
  return Response.json(await check(services), { headers });
}
