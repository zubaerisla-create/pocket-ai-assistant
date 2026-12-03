import Link from "next/link";

export default function NotFound() {
  return (
    <main className="mx-auto flex min-h-dvh max-w-[720px] flex-col justify-center gap-4 px-6">
      <h1 className="text-[28px] leading-9 font-semibold">Page not found</h1>
      <Link href="/" className="text-accent underline">
        Go home
      </Link>
    </main>
  );
}
