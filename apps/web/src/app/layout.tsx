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
    { media: "(prefers-color-scheme: light)", color: "#faf9f7" },
    { media: "(prefers-color-scheme: dark)", color: "#171614" },
  ],
};

export default async function RootLayout({ children }: { children: React.ReactNode }) {
  const theme = parseTheme((await cookies()).get(THEME_COOKIE)?.value);
  return (
    <html lang="en" data-theme={theme === "system" ? undefined : theme}>
      <body>{children}</body>
    </html>
  );
}
