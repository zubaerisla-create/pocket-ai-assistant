import { LearnedList } from "@/features/admin/admin-panel";
import { AdminPage } from "@/features/admin/admin-page";
import { getLearned } from "@/lib/api";

export default async function LearnedPage() {
  const learned = await getLearned();
  return (
    <AdminPage title="What the assistant learned">
      <LearnedList items={learned} />
    </AdminPage>
  );
}
