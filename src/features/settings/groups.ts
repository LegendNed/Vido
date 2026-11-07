import type { IconName } from "../../components/Icon";

/** Settings pages, in order, under their category headings. */
export const SETTINGS_GROUPS = [
  { id: "video", label: "Video", category: "Recording", icon: "monitor" },
  { id: "audio", label: "Audio", category: "Recording", icon: "speaker" },
  { id: "hotkeys", label: "Hotkeys", category: "Recording", icon: "keyboard" },
  { id: "overlay", label: "Overlay", category: "Recording", icon: "overlay" },
  { id: "saving", label: "Saving", category: "Clips", icon: "save" },
  { id: "export", label: "Export", category: "Clips", icon: "sliders" },
  { id: "general", label: "General", category: "App", icon: "cog" },
  { id: "advanced", label: "Advanced", category: "App", icon: "bolt" },
] as const satisfies readonly { id: string; label: string; category: string; icon: IconName }[];

export type SettingsGroup = (typeof SETTINGS_GROUPS)[number];
export type SettingsGroupId = SettingsGroup["id"];

/** The groups under each category heading, in order. */
export const SETTINGS_CATEGORIES: { label: string; groups: SettingsGroup[] }[] = [
  ...new Set(SETTINGS_GROUPS.map((g) => g.category)),
].map((label) => ({ label, groups: SETTINGS_GROUPS.filter((g) => g.category === label) }));

/** Ask the Settings page to show a group; `seq` makes repeated requests distinct. */
export interface SettingsTarget {
  group: SettingsGroupId;
  seq: number;
}
