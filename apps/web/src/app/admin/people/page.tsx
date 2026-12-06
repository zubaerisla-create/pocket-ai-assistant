import { notFound } from "next/navigation";
import { UserList } from "@/features/admin/admin-panel";
import { AdminPage } from "@/features/admin/admin-page";
import { getAdminUsers, getMe } from "@/lib/api";

export default async function PeoplePage() {
  const [me, users] = await Promise.all([getMe(), getAdminUsers()]);
  if (!me) notFound();
  return (
    <AdminPage title="People">
      <UserList users={users} myId={me.id} />
    </AdminPage>
  );
}
