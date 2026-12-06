import { AdminPage } from "@/features/admin/admin-page";
import { ProviderList } from "@/features/admin/models-panel";
import { getProviders } from "@/lib/api";

export default async function ModelsPage() {
  const providers = await getProviders();
  return (
    <AdminPage title="AI models">
      <ProviderList providers={providers} />
    </AdminPage>
  );
}
