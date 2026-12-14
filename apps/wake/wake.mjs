/**
 * The public demo's three services sleep on free instances after an hour without visitors. The
 * wake page asks each one's health route until all three answer. The calls are made from the
 * page's own function, so the services need no cross-origin rule and the page sees real
 * statuses. Each address comes from the Vercel project's settings; none is secret.
 */

/** The services in the order a visitor meets them, with their health routes. */
export const SERVICES = [
  { key: "studio", setting: "WAKE_STUDIO_URL", health: "/api/v1/health" },
  { key: "runtime", setting: "WAKE_RUNTIME_URL", health: "/api/health" },
  { key: "fieldkit", setting: "WAKE_FIELDKIT_URL", health: "/api/health" },
];

/** Each service's address, from the settings; a missing or malformed one is named. */
export function addresses(env) {
  return SERVICES.map((service) => {
    const raw = (env[service.setting] ?? "").trim().replace(/\/+$/, "");
    if (!/^https:\/\/[^/\s]+$/.test(raw)) {
      throw new Error(
        `${service.setting}: the service's https:// address, without a path`,
      );
    }
    return { ...service, url: raw };
  });
}

/**
 * Asks each health route once, at the same time. A service is `up` when it answers 2xx, and
 * `waking` otherwise: Koyeb holds the first request while the instance starts, so a timeout or
 * a 5xx is the normal sign of a service still waking, not of a fault.
 */
export async function check(services, fetcher = fetch, timeoutMs = 8000) {
  const results = await Promise.all(
    services.map(async (service) => {
      try {
        const response = await fetcher(service.url + service.health, {
          signal: AbortSignal.timeout(timeoutMs),
          headers: { accept: "application/json" },
          cache: "no-store",
        });
        return [service.key, response.ok ? "up" : "waking"];
      } catch {
        return [service.key, "waking"];
      }
    }),
  );
  return {
    services: Object.fromEntries(results),
    ready: results.every(([, state]) => state === "up"),
    links: Object.fromEntries(
      services.map((service) => [service.key, service.url]),
    ),
  };
}
