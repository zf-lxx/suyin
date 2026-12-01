import { createFileRoute } from "@tanstack/react-router";
import { Desk } from "@/components/desk";
import { getSnapshot } from "@/lib/suyin-api";

export const Route = createFileRoute("/")({
  loader: () => getSnapshot(),
  component: Page,
});

function Page() {
  const initial = Route.useLoaderData();
  return <Desk initial={initial} />;
}
