import Link from "next/link";
import { redirect } from "next/navigation";
import { brandName } from "@/config/brand";
import { ActionButton } from "@/features/settings/account-actions";
import { getMe } from "@/lib/api";

// For convenience only. The API makes every security decision.
export default async function AppLayout({ children }: { children: React.ReactNode }) {
  const me = await getMe();
  if (!me) redirect("/login");

  return (
    <div className="mx-auto flex min-h-dvh max-w-[720px] flex-col px-6 py-4">
      <header className="flex items-center justify-between">
        <Link href="/" className="font-semibold">
          {brandName()}
        </Link>
        <nav className="flex items-center gap-4">
          <Link href="/settings" className="text-accent underline">
            Settings
          </Link>
          <ActionButton label="Log out" method="POST" path="/auth/logout" after="login" />
        </nav>
      </header>
      {!me.email_verified && (
        <div className="mt-4 flex flex-wrap items-center justify-between gap-2 rounded-menu bg-sidebar p-3">
          <span>Please confirm your email.</span>
          <ActionButton label="Send link again" method="POST" path="/auth/resend-verification" />
        </div>
      )}
      <main className="flex flex-1 flex-col py-8">{children}</main>
    </div>
  );
}
