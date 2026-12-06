import { notFound } from "next/navigation";
import { PlanForm, SiteForm } from "@/features/admin/admin-panel";
import { AdminPage, Section } from "@/features/admin/admin-page";
import { getPlan, getSite } from "@/lib/api";

export default async function SettingsPage() {
  const [plan, site] = await Promise.all([getPlan(), getSite()]);
  if (!plan || !site) notFound();
  return (
    <AdminPage title="Sign-ups & limits">
      <Section title="Sign-ups">
        <SiteForm site={site} />
      </Section>
      <Section title="Default limits">
        <PlanForm plan={plan} />
      </Section>
    </AdminPage>
  );
}
