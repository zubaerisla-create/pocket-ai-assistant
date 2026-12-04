import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import {
  ActionButton,
  DeleteAccountForm,
  NameForm,
  PasswordForm,
  SessionItems,
} from "@/features/settings/account-actions";
import { TopBar } from "@/features/conversations/sidebar-state";
import { ApiKeySection } from "@/features/settings/api-keys";
import { DocumentSection, MemorySection } from "@/features/settings/knowledge";
import { UsageSection } from "@/features/settings/usage";
import { parseTheme, THEME_COOKIE } from "@/features/theme/theme";
import { ThemePicker } from "@/features/theme/theme-picker";
import { getDocuments, getKeys, getMe, getMemories, getSessions, getUsage } from "@/lib/api";

function Section({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  return (
    <section className="flex flex-col gap-4 border-t border-border py-6">
      <h2 className="text-xl font-semibold">{title}</h2>
      {children}
    </section>
  );
}

export default async function SettingsPage() {
  const me = await getMe();
  if (!me) redirect("/login");
  const [sessions, memories, documents, usage, keys, cookieStore] = await Promise.all([
    getSessions(),
    getMemories(),
    getDocuments(),
    getUsage(),
    getKeys(),
    cookies(),
  ]);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <TopBar>
        <h1 className="px-3 text-lg font-medium">Settings</h1>
      </TopBar>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[720px] px-4 pb-8">
          <Section title="Profile">
            <p className="text-muted">{me.email}</p>
            <NameForm me={me} />
          </Section>
          <Section title="Usage">
            <UsageSection usage={usage} />
          </Section>
          <Section title="Look">
            <ThemePicker
              initial={parseTheme(cookieStore.get(THEME_COOKIE)?.value)}
            />
          </Section>
          <Section title="Memory">
            <MemorySection memories={memories} />
          </Section>
          <Section title="Documents">
            <DocumentSection documents={documents} />
          </Section>
          <Section title="API keys">
            <ApiKeySection keys={keys} />
          </Section>
          <Section title="Password">
            <PasswordForm />
          </Section>
          <Section title="Where you are logged in">
            <SessionItems sessions={sessions} />
            <ActionButton
              label="Log out everywhere"
              method="POST"
              path="/auth/logout-all"
              after="login"
            />
          </Section>
          <Section title="Delete account">
            <DeleteAccountForm />
          </Section>
        </div>
      </div>
    </div>
  );
}
