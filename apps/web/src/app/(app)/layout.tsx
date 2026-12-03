import { redirect } from "next/navigation";
import { brandName } from "@/config/brand";
import { Sidebar } from "@/features/conversations/sidebar";
import { ActionButton } from "@/features/settings/account-actions";
import { getConversations, getMe } from "@/lib/api";

// For convenience only. The API makes every security decision.
export default async function AppLayout({ children }: { children: React.ReactNode }) {
  const me = await getMe();
  if (!me) redirect("/login");

  return (
    <div className="flex h-dvh flex-col lg:flex-row">
      <Sidebar brand={brandName()} name={me.display_name} conversations={await getConversations()} />
      <main className="flex min-h-0 min-w-0 flex-1 flex-col">
        {!me.email_verified && (
          <div className="flex flex-wrap items-center justify-between gap-2 bg-sidebar px-4 py-2">
            <span>Confirm your email to start chatting.</span>
            <ActionButton label="Send link again" method="POST" path="/auth/resend-verification" />
          </div>
        )}
        {children}
      </main>
    </div>
  );
}
