// Display only. Never feed this unsigned metadata into installation or review decisions.
globalThis.McpOrigin = (() => {
  const feed = "https://serialnumber9.github.io/Lyrito-Registry/mcp-origin.json";
  const hour = 3600000;
  function recent(value, hours, now) {
    const age = now - Date.parse(value);
    return typeof value === "string" && age >= -300000 && age <= hours * hour;
  }
  function resolve(report, digest, service, now = Date.now()) {
    const unknown = {status:"unavailable"};
    if (!service?.url || !service.service || !/^[a-f0-9]{64}$/.test(digest) ||
        report?.schemaVersion !== 1 || report.source !== "https://mcporigin.dev/" ||
        !Array.isArray(report.entries)) return unknown;
    if (!recent(report.builtAt, 72, now)) return {status:"stale"};
    const rows = report.entries.filter(r => r?.sha256 === digest &&
      r.server === service.service && r.url === service.url);
    if (rows.length !== 1) return unknown;
    const e = rows[0].evidence;
    if (e?.status !== "matched") {
      return ["not_found","ambiguous","stale","no_exact_match"].includes(e?.status)
        ? {status:e.status} : unknown;
    }
    if (!["first-party","third-party","warning","unconfirmed"].includes(e.tier)) return unknown;
    const attributed = ["first-party","third-party"].includes(e.tier);
    if (!recent(e.generatedAt, 72, now) || (attributed && !recent(e.readAt, 168, now)))
      return {status:"stale"};
    const name = attributed && typeof e.relativeTo === "string" &&
      /^[\p{L}\p{N} .&'_-]{1,64}$/u.test(e.relativeTo) ? e.relativeTo.trim() : "";
    return {status:e.tier, name, time:attributed ? e.readAt : e.generatedAt};
  }
  async function load() {
    try {
      const response = await fetch(feed, {credentials:"omit", redirect:"error",
        referrerPolicy:"no-referrer", signal:AbortSignal.timeout(6000)});
      if (!response.ok || !response.body) return null;
      const reader = response.body.getReader(), decoder = new TextDecoder();
      let size = 0, text = "";
      while (true) {
        const {done, value} = await reader.read();
        if (done) break;
        if ((size += value.length) > 1048576) { await reader.cancel(); return null; }
        text += decoder.decode(value, {stream:true});
      }
      return JSON.parse(text + decoder.decode());
    } catch { return null; }
  }
  return {resolve, load};
})();
