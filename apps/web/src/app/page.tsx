import { cookies } from "next/headers";
import { brandName } from "@/config/brand";
import { StatusLine } from "@/features/status/status-line";
import { parseTheme, THEME_COOKIE } from "@/features/theme/theme";
import { ThemePicker } from "@/features/theme/theme-picker";
import { isApiReady } from "@/lib/api";

// Phase 1 page. The chat screen replaces it.
export default async function HomePage() {
  const [ready, cookieStore] = await Promise.all([isApiReady(), cookies()]);

  return (
    <div className="mx-auto flex min-h-dvh max-w-[720px] flex-col px-6 py-4">
      <header className="flex items-center justify-between">
        <span className="font-semibold">{brandName()}</span>
        <ThemePicker initial={parseTheme(cookieStore.get(THEME_COOKIE)?.value)} />
      </header>
      <main className="flex flex-1 flex-col justify-center gap-4 pb-24">
        <h1 className="text-[28px] leading-9 font-semibold">The foundation is ready.</h1>
        <p className="text-muted">Accounts and chat are not built yet.</p>
        <StatusLine ready={ready} />
      </main>
    </div>
  );
}
