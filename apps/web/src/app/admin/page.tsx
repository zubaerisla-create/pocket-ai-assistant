import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { BackIcon } from "@/components/ui/icons";
import { brandName } from "@/config/brand";
import { LearnedList, PlanForm, SiteForm, UserList } from "@/features/admin/admin-panel";
import { LoginForm } from "@/features/auth/login-form";
import { ActionButton } from "@/features/settings/account-actions";
import { getAdminUsers, getLearned, getMe, getOverview, getPlan, getSite } from "@/lib/api";

export const metadata: Metadata = { robots: { index: false, follow: false } };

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
    <div className="flex min-w-0 flex-col gap-1 rounded-control border border-border p-3">
      <span className="text-sm text-muted">{label}</span>
      <span className="text-xl font-semibold tabular-nums sm:text-2xl">{value}</span>
    </div>
  );
}

/** Only for people who know the address. Logged-in people who are not the admin get "not found". */
function AdminLogin() {
  return (
    <main className="mx-auto flex min-h-dvh max-w-sm flex-col justify-center gap-6 px-6 py-12">
      <p className="font-semibold">{brandName()}</p>
      <h1 className="text-[28px] leading-9 font-semibold">Admin log in</h1>
      <LoginForm next="/admin" links={false} />
    </main>
  );
}

// The API checks who is the admin on every request; this only hides the page.
export default async function AdminPage() {
  const me = await getMe();
  if (!me) return <AdminLogin />;
  if (!me.is_admin) notFound();
  const [overview, users, plan, site, learned] = await Promise.all([
    getOverview(),
    getAdminUsers(),
    getPlan(),
    getSite(),
    getLearned(),
  ]);
  if (!overview || !plan || !site) notFound();
  const seconds = overview.average_answer_seconds;

  return (
    <div className="min-h-dvh">
      <header className="sticky top-0 z-10 flex items-center justify-between gap-2 border-b border-border bg-bg px-2 py-2 sm:px-4">
        <Link
          href="/"
          className="inline-flex items-center gap-1 rounded-control px-2 py-1.5 text-sm text-muted hover:bg-hover hover:text-text"
        >
          <BackIcon className="size-4" />
          Back to chat
        </Link>
        <h1 className="text-lg font-medium">Admin</h1>
        <ActionButton label="Log out" method="POST" path="/auth/logout" after="login" />
      </header>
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
        <Section title="Sign-ups">
          <SiteForm site={site} />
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
  );
}
