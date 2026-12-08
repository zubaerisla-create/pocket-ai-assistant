import Link from "next/link";
import { brandName } from "@/config/brand";

export default function AuthLayout({ children }: { children: React.ReactNode }) {
  return (
    <main className="mx-auto flex min-h-dvh max-w-sm flex-col justify-center gap-6 px-6 py-12">
      <Link href="/" className="w-fit font-semibold hover:opacity-80">
        {brandName()}
      </Link>
      {children}
    </main>
  );
}
