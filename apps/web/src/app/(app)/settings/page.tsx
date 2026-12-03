import { cookies } from "next/headers";
import { redirect } from "next/navigation";
import {
  ActionButton,
  DeleteAccountForm,
  NameForm,
  PasswordForm,
  SessionItems,
} from "@/features/settings/account-actions";
import { parseTheme, THEME_COOKIE } from "@/features/theme/theme";
import { ThemePicker } from "@/features/theme/theme-picker";
import { getMe, getSessions } from "@/lib/api";

function Section({ title, children }: { title: string; children: React.ReactNode }) {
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
  const [sessions, cookieStore] = await Promise.all([getSessions(), cookies()]);

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-[720px] px-4 py-8">
      <h1 className="pb-6 text-[28px] leading-9 font-semibold">Settings</h1>
      <Section title="Profile">
        <p className="text-muted">{me.email}</p>
        <NameForm me={me} />
      </Section>
      <Section title="Look">
        <ThemePicker initial={parseTheme(cookieStore.get(THEME_COOKIE)?.value)} />
      </Section>
      <Section title="Password">
        <PasswordForm />
      </Section>
      <Section title="Where you are logged in">
        <SessionItems sessions={sessions} />
        <ActionButton label="Log out everywhere" method="POST" path="/auth/logout-all" after="login" />
      </Section>
      <Section title="Delete account">
        <DeleteAccountForm />
      </Section>
      </div>
    </div>
  );
}
