import { notFound, redirect } from "next/navigation";
import { LearnedList, PlanForm, UserList } from "@/features/admin/admin-panel";
import { TopBar } from "@/features/conversations/sidebar-state";
import { getAdminUsers, getLearned, getMe, getOverview, getPlan } from "@/lib/api";

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="flex flex-col gap-4 border-t border-border py-6">
      <h2 className="text-xl font-semibold">{title}</h2>
      {children}
    </section>
  );
}

function Tile({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex flex-col gap-1 rounded-control border border-border p-3">
      <span className="text-sm text-muted">{label}</span>
      <span className="text-2xl font-semibold tabular-nums">{value}</span>
    </div>
  );
}

// The API checks the role on every request; this only hides the page.
export default async function AdminPage() {
  const me = await getMe();
  if (!me) redirect("/login");
  if (!me.is_admin) notFound();
  const [overview, users, plan, learned] = await Promise.all([
    getOverview(),
    getAdminUsers(),
    getPlan(),
    getLearned(),
  ]);
  if (!overview || !plan) notFound();
  const seconds = overview.average_answer_seconds;

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <TopBar>
        <h1 className="px-3 text-lg font-medium">Admin</h1>
      </TopBar>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[880px] px-4 pb-8">
          <Section title="Today">
            <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
              <Tile label="People" value={overview.users.toLocaleString()} />
              <Tile label="Active today" value={overview.active_today.toLocaleString()} />
              <Tile label="Questions today" value={overview.requests_today.toLocaleString()} />
              <Tile label="Tokens today" value={overview.tokens_today.toLocaleString()} />
              <Tile label="Failed today" value={overview.failed_today.toLocaleString()} />
              <Tile label="Average answer" value={seconds == null ? "–" : `${Math.round(seconds)} s`} />
              <Tile label="Learned answers" value={overview.learned_answers.toLocaleString()} />
              <Tile label="API keys" value={overview.api_keys.toLocaleString()} />
            </div>
          </Section>
          <Section title="Default limits">
            <PlanForm plan={plan} />
          </Section>
          <Section title="People">
            <UserList users={users} myId={me.id} />
          </Section>
          <Section title="What the assistant learned">
            <LearnedList items={learned} />
          </Section>
        </div>
      </div>
    </div>
  );
}
