import { getMe } from "@/lib/api";

// The chat screen replaces this in Phase 3.
export default async function HomePage() {
  const me = await getMe();
  return (
    <div className="my-auto">
      <h1 className="text-[28px] leading-9 font-semibold">Hello, {me?.display_name}</h1>
      <p className="text-muted">You are logged in. Chat is not built yet.</p>
    </div>
  );
}
