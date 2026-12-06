"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

export const ADMIN_PAGES = [
  { href: "/admin", label: "Overview" },
  { href: "/admin/models", label: "AI models" },
  { href: "/admin/people", label: "People" },
  { href: "/admin/settings", label: "Sign-ups & limits" },
  { href: "/admin/learned", label: "What it learned" },
] as const;

/** A column on wide screens, a row that scrolls on phones. */
export function AdminNav() {
  const path = usePathname();
  return (
    <nav aria-label="Admin" className="md:sticky md:top-[53px] md:self-start">
      <ul className="flex gap-1 overflow-x-auto px-2 py-2 md:flex-col md:px-0 md:py-4">
        {ADMIN_PAGES.map((page) => {
          const here = path === page.href;
          return (
            <li key={page.href} className="shrink-0">
              <Link
                href={page.href}
                aria-current={here ? "page" : undefined}
                className="block rounded-control px-3 py-2 text-sm whitespace-nowrap text-muted hover:bg-hover hover:text-text aria-[current=page]:bg-hover aria-[current=page]:font-medium aria-[current=page]:text-text"
              >
                {page.label}
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
