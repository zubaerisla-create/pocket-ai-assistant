import type { MyUsage } from "@assistant/api-client";

/** How much of a limit is used, as a bar. */
export function Meter({ label, used, limit }: { label: string; used: number; limit: number }) {
  const percent = limit > 0 ? Math.min(100, Math.round((used * 100) / limit)) : 100;
  const tone = percent >= 90 ? "bg-danger" : "bg-text";
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-baseline justify-between gap-3 text-sm">
        <span>{label}</span>
        <span className="text-muted tabular-nums">
          {used.toLocaleString()} / {limit.toLocaleString()}
        </span>
      </div>
      <div
        role="meter"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={limit}
        aria-valuenow={Math.min(used, limit)}
        className="h-2 overflow-hidden rounded-full bg-hover"
      >
        <div className={`h-full rounded-full ${tone}`} style={{ width: `${percent}%` }} />
      </div>
    </div>
  );
}

export function UsageSection({ usage }: { usage: MyUsage | null }) {
  if (!usage) return <p className="text-sm text-muted">Usage could not be loaded.</p>;
  const resets = new Date(usage.resets_at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  return (
    <div className="flex flex-col gap-4">
      <Meter label="Questions today" used={usage.requests_today} limit={usage.requests_per_day} />
      <Meter label="Tokens today" used={usage.tokens_today} limit={usage.tokens_per_day} />
      <p className="text-sm text-muted">
        {usage.tokens_this_month.toLocaleString()} tokens this month. Daily limits start again at {resets} your time.
        Answers that fail do not count. A token is about one short word; each answer uses the question, the
        evidence it found and its own words.
      </p>
    </div>
  );
}
