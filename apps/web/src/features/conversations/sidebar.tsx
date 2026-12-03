"use client";

import type { Conversation } from "@assistant/api-client";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useState } from "react";
import { ActionButton } from "@/features/settings/account-actions";

type Props = { brand: string; name: string; conversations: Conversation[] };

export function Sidebar({ brand, name, conversations }: Props) {
  const path = usePathname();
  const [open, setOpen] = useState(false);

  return (
    <>
      <div className="flex items-center justify-between border-b border-border px-4 py-2 lg:hidden">
        <span className="font-semibold">{brand}</span>
        <button type="button" aria-expanded={open} aria-controls="sidebar" onClick={() => setOpen(!open)}>
          {open ? "Close" : "Menu"}
        </button>
      </div>
      <aside
        id="sidebar"
        className={`${open ? "flex" : "hidden"} min-h-0 w-full flex-1 flex-col gap-4 bg-sidebar p-4 lg:flex lg:w-[264px] lg:flex-none`}
      >
        <span className="hidden font-semibold lg:block">{brand}</span>
        {/* A full page load clears the old chat from the screen. */}
        {/* eslint-disable-next-line @next/next/no-html-link-for-pages */}
        <a href="/" className="rounded-control border border-border bg-surface px-3 py-2">
          + New chat
        </a>
        <nav aria-label="Chats" className="min-h-0 flex-1 overflow-y-auto">
          <ul>
            {conversations.map((chat) => (
              <li key={chat.id}>
                <Link
                  href={`/c/${chat.id}`}
                  prefetch={false}
                  aria-current={path === `/c/${chat.id}` ? "page" : undefined}
                  onClick={() => setOpen(false)}
                  className="block truncate rounded-control px-3 py-2 text-sm aria-[current=page]:bg-surface"
                >
                  {chat.title || "New chat"}
                </Link>
              </li>
            ))}
          </ul>
        </nav>
        <div className="flex flex-col gap-2 border-t border-border pt-3 text-sm">
          <span className="truncate">{name}</span>
          <Link href="/settings" className="text-accent underline">
            Settings
          </Link>
          <ActionButton label="Log out" method="POST" path="/auth/logout" after="login" />
        </div>
      </aside>
    </>
  );
}
