import type { Metadata } from "next";
import Link from "next/link";
import { notFound } from "next/navigation";
import { BackIcon } from "@/components/ui/icons";
import { brandName } from "@/config/brand";
import { AdminNav } from "@/features/admin/admin-nav";
import { LoginForm } from "@/features/auth/login-form";
import { ActionButton } from "@/features/settings/account-actions";
import { getMe } from "@/lib/api";

export const metadata: Metadata = { robots: { index: false, follow: false } };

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

// The API checks who is the admin on every request; this only hides the pages.
export default async function AdminLayout({ children }: { children: React.ReactNode }) {
  const me = await getMe();
  if (!me) return <AdminLogin />;
  if (!me.is_admin) notFound();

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
        <p className="text-lg font-medium">Admin</p>
        <ActionButton label="Log out" method="POST" path="/auth/logout" after="login" />
      </header>
      <div className="mx-auto flex max-w-[1120px] flex-col md:flex-row md:gap-6 md:px-4">
        <aside className="border-b border-border md:w-52 md:shrink-0 md:border-r md:border-b-0 md:pr-3">
          <AdminNav />
        </aside>
        <main className="min-w-0 flex-1 px-4 py-6 md:px-0">{children}</main>
      </div>
    </div>
  );
}
