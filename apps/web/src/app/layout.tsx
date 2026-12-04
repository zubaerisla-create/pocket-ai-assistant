import type { Metadata, Viewport } from "next";
import { cookies } from "next/headers";
import { brandName } from "@/config/brand";
import { parseTheme, THEME_COOKIE } from "@/features/theme/theme";
import "@/styles/globals.css";

export function generateMetadata(): Metadata {
  return { title: brandName(), description: "Your personal AI assistant", robots: { index: false } };
}

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: light)", color: "#ffffff" },
    { media: "(prefers-color-scheme: dark)", color: "#212121" },
  ],
  width: "device-width",
  initialScale: 1,
  // Phones shrink the page for the keyboard, so the composer stays above it.
  interactiveWidget: "resizes-content",
};

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  const theme = parseTheme((await cookies()).get(THEME_COOKIE)?.value);
  return (
    <html lang="en" data-theme={theme === "system" ? undefined : theme}>
      <body>{children}</body>
    </html>
  );
}
