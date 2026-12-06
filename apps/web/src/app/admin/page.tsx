import { notFound } from "next/navigation";
import { AdminPage } from "@/features/admin/admin-page";
import { getOverview } from "@/lib/api";

function Tile({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-1 rounded-control border border-border p-3">
      <span className="text-sm text-muted">{label}</span>
      <span className="text-xl font-semibold tabular-nums sm:text-2xl">{value}</span>
    </div>
  );
}

export default async function OverviewPage() {
  const overview = await getOverview();
  if (!overview) notFound();
  const seconds = overview.average_answer_seconds;
  return (
    <AdminPage title="Today">
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Tile label="People" value={overview.users.toLocaleString()} />
        <Tile label="Active today" value={overview.active_today.toLocaleString()} />
        <Tile label="Questions today" value={overview.requests_today.toLocaleString()} />
        <Tile label="Tokens today" value={overview.tokens_today.toLocaleString()} />
        <Tile label="Failed today" value={overview.failed_today.toLocaleString()} />
        <Tile label="Average answer" value={seconds == null ? "–" : `${Math.round(seconds)} s`} />
        <Tile label="Learned answers" value={overview.learned_answers.toLocaleString()} />
        <Tile label="API keys" value={overview.api_keys.toLocaleString()} />
      </div>
    </AdminPage>
  );
}
