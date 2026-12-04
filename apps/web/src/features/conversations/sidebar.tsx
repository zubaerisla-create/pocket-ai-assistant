"use client";

import type { Conversation } from "@assistant/api-client";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useState } from "react";
import { CloseIcon, NewChatIcon, SidebarIcon } from "@/components/ui/icons";
import { ActionButton } from "@/features/settings/account-actions";
import { iconButton, useSidebar } from "./sidebar-state";

type Props = { brand: string; name: string; isAdmin: boolean; conversations: Conversation[] };

export function Sidebar({ brand, name, isAdmin, conversations }: Props) {
  const path = usePathname();
  const { open, setOpen, collapsed, setCollapsed } = useSidebar();
  const [menu, setMenu] = useState(false);

  // Close the drawer when the page changes, and on Escape.
  useEffect(() => setOpen(false), [path, setOpen]);
  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => event.key === "Escape" && setOpen(false);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, setOpen]);

  const row = "flex items-center gap-3 rounded-menu px-3 py-2 text-sm hover:bg-hover";

  return (
    <>
      <div
        aria-hidden="true"
        onClick={() => setOpen(false)}
        className={`fixed inset-0 z-30 bg-black/40 transition-opacity lg:hidden ${open ? "opacity-100" : "pointer-events-none opacity-0"}`}
      />
      <aside
        id="sidebar"
        aria-label="Sidebar"
        className={`fixed inset-y-0 left-0 z-40 flex w-[280px] max-w-[85vw] flex-col bg-sidebar transition-transform duration-200 lg:static lg:z-auto lg:w-[260px] lg:translate-x-0 lg:transition-none ${
          open ? "translate-x-0" : "-translate-x-full"
        } ${collapsed ? "lg:hidden" : "lg:flex"}`}
      >
        <div className="flex h-14 shrink-0 items-center justify-between px-2">
          <span className="px-2 font-semibold">{brand}</span>
          <button type="button" aria-label="Close sidebar" onClick={() => setOpen(false)} className={`${iconButton} inline-flex lg:hidden`}>
            <CloseIcon />
          </button>
          <button
            type="button"
            aria-label="Hide sidebar"
            onClick={() => setCollapsed(true)}
            className={`${iconButton} hidden lg:inline-flex`}
          >
            <SidebarIcon />
          </button>
        </div>

        <div className="px-2">
          {/* A full page load clears the old chat from the screen. */}
          {/* eslint-disable-next-line @next/next/no-html-link-for-pages */}
          <a href="/" className={row}>
            <NewChatIcon className="size-[18px]" />
            New chat
          </a>
        </div>

        <nav aria-label="Chats" className="mt-4 min-h-0 flex-1 overflow-y-auto px-2 pb-2">
          <h2 className="px-3 pb-1 text-xs font-medium text-muted">Chats</h2>
          <ul>
            {conversations.map((chat) => (
              <li key={chat.id}>
                <Link
                  href={`/c/${chat.id}`}
                  prefetch={false}
                  aria-current={path === `/c/${chat.id}` ? "page" : undefined}
                  className="block truncate rounded-menu px-3 py-2 text-sm hover:bg-hover aria-[current=page]:bg-active"
                >
                  {chat.title || "New chat"}
                </Link>
              </li>
            ))}
          </ul>
        </nav>

        <div className="relative border-t border-border p-2">
          {menu && (
            <div className="absolute inset-x-2 bottom-full mb-1 flex flex-col rounded-menu border border-border bg-surface p-1 shadow-lg">
              <Link href="/settings" className={row}>
                Settings
              </Link>
              {isAdmin && (
                <Link href="/admin" className={row}>
                  Admin
                </Link>
              )}
              <ActionButton label="Log out" method="POST" path="/auth/logout" after="login" look="menu" />
            </div>
          )}
          <button
            type="button"
            aria-expanded={menu}
            onClick={() => setMenu(!menu)}
            className={`${row} w-full text-left`}
          >
            <span
              aria-hidden="true"
              className="flex size-8 shrink-0 items-center justify-center rounded-full bg-accent text-sm font-medium text-on-accent"
            >
              {name.trim().charAt(0).toUpperCase() || "?"}
            </span>
            <span className="truncate">{name}</span>
          </button>
        </div>
      </aside>
    </>
  );
}
