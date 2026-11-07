import {
  Badge,
  Button,
  Field,
  Section,
  Segmented,
  TextInput,
  Toggle,
} from "../../components/controls";
import { commands } from "../../lib/tauri/commands";
import {
  errorMessage,
  type Container,
  type ExportDefaults,
  type SaveMode,
} from "../../lib/tauri/types";
import { useApp } from "../../stores/app";
import { EncodeOptions } from "../export/EncodeOptions";
import { LIMITS } from "../../lib/limits";

/** Example values for the preview; a token without one shows as written. */
function previewName(template: string): string {
  const now = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  const examples: Record<string, string> = {
    date: `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`,
    time: `${p(now.getHours())}-${p(now.getMinutes())}-${p(now.getSeconds())}`,
    source: "Display 1",
    game: "Apex Legends",
    duration: "30s",
  };
  return LIMITS.saving.filenameTokens.reduce(
    (name, t) => (t in examples ? name.replaceAll(`{${t}}`, examples[t] ?? "") : name),
    template,
  );
}

export function SavingPage() {
  const settings = useApp((s) => s.settings);
  const update = useApp((s) => s.update);
  const info = useApp((s) => s.info);
  const notify = useApp((s) => s.notify);
  const fieldError = useApp((s) => s.fieldError);
  if (!settings) return null;
  const sv = settings.saving;
  const err = (f: string) => fieldError?.field?.startsWith(f) ?? false;
  const reencode = sv.saveMode === "reencode";
  // The file that stays: re-encoding replaces the instant save in its own container.
  const extension = reencode ? sv.reencode.container : sv.container;

  const browse = async () => {
    try {
      const dir = await commands.pickFolder(info?.outputDir);
      if (dir) {
        update(
          (d) => {
            d.saving.outputDir = dir;
          },
          { immediate: true },
        );
      }
    } catch (e) {
      notify("error", "Could not open folder picker", errorMessage(e));
    }
  };

  return (
    <div className="page">
      <div className="page-head">
        <h1>Saving</h1>
      </div>
      <Section title="Clips folder">
        <Field
          label="Output folder"
          description={<span className="mono">{info?.outputDir}</span>}
          error={err("saving.outputDir")}
        >
          <Button small icon="folder" onClick={() => void browse()}>
            Change…
          </Button>
          {sv.outputDir !== null && (
            <Button
              small
              variant="ghost"
              onClick={() => {
                update(
                  (d) => {
                    d.saving.outputDir = null;
                  },
                  { immediate: true },
                );
              }}
            >
              Use default
            </Button>
          )}
          <Button
            small
            variant="ghost"
            icon="external"
            title="Open folder"
            onClick={() => void commands.openFolder("output")}
          />
        </Field>
        <Field
          label="Sort clips into game folders"
          description="Clips of games (anything Windows Game Bar recognises, or installed through Steam, Epic, GOG, EA app or Ubisoft Connect) go into a folder named after the game; everything else stays in the clips folder."
        >
          <Toggle
            label="Sort clips into game folders"
            value={sv.gameFolders}
            onChange={(v) => {
              update((d) => {
                d.saving.gameFolders = v;
              });
            }}
          />
        </Field>
        <Field
          label="File name"
          description={
            <>
              Tokens: {LIMITS.saving.filenameTokens.map((t) => `{${t}}`).join(" ")} · Preview:{" "}
              <span className="mono">
                {previewName(sv.filenameTemplate)}.{extension}
              </span>
            </>
          }
          error={err("saving.filenameTemplate")}
        >
          <TextInput
            value={sv.filenameTemplate}
            mono
            onCommit={(v) => {
              update(
                (d) => {
                  d.saving.filenameTemplate = v;
                },
                { immediate: true },
              );
            }}
          />
        </Field>
        <Field
          label="Make it longer"
          description={`Save again within ${LIMITS.saving.extendWindowSecs} seconds and both saves become one longer clip from the first save's start (the shorter one goes to the Recycle Bin). The buffer keeps ${LIMITS.saving.extendWindowSecs} s more for this.`}
        >
          <Toggle
            label="Make it longer"
            value={sv.extendOnResave}
            onChange={(v) => {
              update((d) => {
                d.saving.extendOnResave = v;
              });
            }}
          />
        </Field>
        <Field
          label="When saving"
          description={
            reencode
              ? "Saves to a temporary file, re-encodes it in the background, and only the re-encoded clip lands in the folder."
              : "Instant: buffered video is copied as-is (no quality loss, no CPU/GPU cost)."
          }
        >
          <Segmented<SaveMode>
            value={sv.saveMode}
            options={[
              { value: "remux", label: "Instant (copy)" },
              { value: "reencode", label: "Re-encode" },
            ]}
            onChange={(v) => {
              update((d) => {
                d.saving.saveMode = v;
              });
            }}
          />
        </Field>
        {reencode ? (
          <div className="field-expansion">
            <EncodeOptions
              value={withoutCopy(sv.reencode)}
              onChange={(fn) => {
                update((d) => {
                  // Re-encoding on save never copies the video: no "Original" here.
                  d.saving.reencode = { ...fn(withoutCopy(d.saving.reencode)), streamCopy: false };
                });
              }}
              scope="saving"
              errorPrefix="saving.reencode"
            />
            <Field
              label="Popup when the clip is ready"
              description="A second popup (with the save sound) once re-encoding is done: “Clip ready · ready to paste”. The sound plays then either way."
            >
              <Toggle
                label="Popup when the clip is ready"
                value={sv.reencodeDonePopup}
                onChange={(v) => {
                  update((d) => {
                    d.saving.reencodeDonePopup = v;
                  });
                }}
              />
            </Field>
          </div>
        ) : (
          <Field
            label="Container"
            description="MP4 plays everywhere. MKV survives crashes mid-write."
          >
            <Segmented<Container>
              value={sv.container}
              options={[
                { value: "mp4", label: "MP4" },
                { value: "mkv", label: "MKV" },
              ]}
              onChange={(v) => {
                update((d) => {
                  d.saving.container = v;
                });
              }}
            />
          </Field>
        )}
      </Section>

      <Section title="After saving" description="Optional actions that run after every saved clip.">
        <Field label="Open in editor">
          <Toggle
            value={sv.postSave.openEditor}
            onChange={(v) => {
              update((d) => {
                d.saving.postSave.openEditor = v;
              });
            }}
          />
        </Field>
        <Field label="Open containing folder">
          <Toggle
            value={sv.postSave.openFolder}
            onChange={(v) => {
              update((d) => {
                d.saving.postSave.openFolder = v;
              });
            }}
          />
        </Field>
        <Field
          label="Copy the video to the clipboard"
          description="Paste it straight into Discord or a folder"
        >
          <Toggle
            label="Copy the video to the clipboard"
            value={sv.postSave.copyVideo}
            onChange={(v) => {
              update((d) => {
                d.saving.postSave.copyVideo = v;
                // One clipboard: the video or its path.
                if (v) d.saving.postSave.copyPath = false;
              });
            }}
          />
        </Field>
        <Field label="Copy file path to clipboard" description="As text, instead of the video">
          <Toggle
            label="Copy file path to clipboard"
            value={sv.postSave.copyPath && !sv.postSave.copyVideo}
            onChange={(v) => {
              update((d) => {
                d.saving.postSave.copyPath = v;
                if (v) d.saving.postSave.copyVideo = false;
              });
            }}
          />
        </Field>
        <Field
          label="Run command"
          description={
            <>
              Runs via <span className="mono">cmd /C</span>;{" "}
              <span className="mono">{"{path}"}</span> is replaced with the quoted clip path.
            </>
          }
          error={err("saving.postSave.runCommand")}
        >
          {sv.postSave.runCommand && <Badge tone="warn">Runs on every save</Badge>}
          <TextInput
            value={sv.postSave.runCommand ?? ""}
            placeholder="e.g. copy {path} D:\Backup"
            mono
            onCommit={(v) => {
              update(
                (d) => {
                  d.saving.postSave.runCommand = v.trim() ? v.trim() : null;
                },
                { immediate: true },
              );
            }}
          />
        </Field>
      </Section>
    </div>
  );
}

/** The re-encode options without `streamCopy`, so the "Original" preset isn't offered. */
function withoutCopy(d: ExportDefaults): Omit<ExportDefaults, "streamCopy"> {
  const rest: Partial<ExportDefaults> = { ...d };
  delete rest.streamCopy;
  return rest as Omit<ExportDefaults, "streamCopy">;
}
