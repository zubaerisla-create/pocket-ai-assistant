"use client";

import { createContext, useContext, useState } from "react";
import { MenuIcon, NewChatIcon, SidebarIcon } from "@/components/ui/icons";
import { clearGuestChat } from "@/features/chat/use-chat";

type SidebarState = {
  /** The drawer on phones and tablets. */
  open: boolean;
  setOpen: (open: boolean) => void;
  /** Hidden on large screens. */
  collapsed: boolean;
  setCollapsed: (collapsed: boolean) => void;
};

const noop = () => {};
const Context = createContext<SidebarState>({ open: false, setOpen: noop, collapsed: false, setCollapsed: noop });

export function SidebarProvider({ children }: { children: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  const [collapsed, setCollapsed] = useState(false);
  return <Context value={{ open, setOpen, collapsed, setCollapsed }}>{children}</Context>;
}

export const useSidebar = () => useContext(Context);

export const iconButton =
  "size-10 shrink-0 items-center justify-center rounded-menu text-muted hover:bg-hover hover:text-text";

/** The bar above a page: opens the sidebar, and starts a new chat on small screens. */
export function TopBar({ children }: { children?: React.ReactNode }) {
  const { setOpen, collapsed, setCollapsed } = useSidebar();
  return (
    <header className="flex h-14 shrink-0 items-center gap-1 px-2">
      <button type="button" aria-label="Open sidebar" onClick={() => setOpen(true)} className={`${iconButton} inline-flex lg:hidden`}>
        <MenuIcon />
      </button>
      {collapsed && (
        <button
          type="button"
          aria-label="Show sidebar"
          onClick={() => setCollapsed(false)}
          className={`${iconButton} hidden lg:inline-flex`}
        >
          <SidebarIcon />
        </button>
      )}
      <div className="flex min-w-0 flex-1 items-center">{children}</div>
      {/* A full page load clears the old chat from the screen. */}
      {/* eslint-disable-next-line @next/next/no-html-link-for-pages */}
      <a
        href="/"
        aria-label="New chat"
        onClick={clearGuestChat}
        className={`${iconButton} inline-flex ${collapsed ? "" : "lg:hidden"}`}
      >
        <NewChatIcon />
      </a>
    </header>
  );
}
