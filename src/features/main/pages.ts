import type { IconName } from "../../components/Icon";
import { SETTINGS_GROUPS, type SettingsGroupId } from "../settings/groups";

/** The pages above the settings groups in the sidebar. */
export const LIBRARY_PAGES = [
  { id: "overview", label: "Overview", icon: "home" },
  { id: "clips", label: "Clips", icon: "film" },
  { id: "storage", label: "Storage", icon: "storage" },
] as const satisfies readonly { id: string; label: string; icon: IconName }[];

export type PageId = (typeof LIBRARY_PAGES)[number]["id"] | "settings";

/** Where the app can be sent: a page, or Settings opened on one group. */
export type Destination = PageId | SettingsGroupId;

export function pageTitle(page: PageId): string {
  return LIBRARY_PAGES.find((p) => p.id === page)?.label ?? "Settings";
}

/** The page (and Settings group) an id names, or `null` for an unknown id. */
export function resolve(id: string | null | undefined): {
  page: PageId;
  group?: SettingsGroupId;
} | null {
  if (id === "settings") return { page: "settings" };
  const page = LIBRARY_PAGES.find((p) => p.id === id);
  if (page) return { page: page.id };
  const group = SETTINGS_GROUPS.find((g) => g.id === id);
  return group ? { page: "settings", group: group.id } : null;
}
