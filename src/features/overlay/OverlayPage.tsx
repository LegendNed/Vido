import { useRef, type KeyboardEvent } from "react";

import soundConfig from "../../../config/save-sounds.json";

import {
  Banner,
  Button,
  Field,
  Section,
  Segmented,
  Select,
  Slider,
  Toggle,
} from "../../components/controls";
import type { Option } from "../../lib/options";
import { commands } from "../../lib/tauri/commands";
import {
  errorMessage,
  type GeneralSettings,
  type HudPosition,
  type HudSize,
  type SaveSound,
} from "../../lib/tauri/types";
import { useApp } from "../../stores/app";

const HUD_POSITIONS: Option<HudPosition>[] = [
  { value: "topLeft", label: "Top left" },
  { value: "topCenter", label: "Top centre" },
  { value: "topRight", label: "Top right" },
  { value: "bottomLeft", label: "Bottom left" },
  { value: "bottomCenter", label: "Bottom centre" },
  { value: "bottomRight", label: "Bottom right" },
];

/** The six spots, row by row on the screen diagram (2 rows × 3 columns). */
const SPOTS: readonly HudPosition[] = [
  "topLeft",
  "topCenter",
  "topRight",
  "bottomLeft",
  "bottomCenter",
  "bottomRight",
];

/** Arrow keys / Home / End move between the spots; `null` for other keys. */
function step(index: number, key: string): number | null {
  const [row, col] = [Math.floor(index / 3), index % 3];
  switch (key) {
    case "ArrowLeft":
      return row * 3 + Math.max(0, col - 1);
    case "ArrowRight":
      return row * 3 + Math.min(2, col + 1);
    case "ArrowUp":
      return col;
    case "ArrowDown":
      return 3 + col;
    case "Home":
      return 0;
    case "End":
      return 5;
    default:
      return null;
  }
}

/** Built-in sounds first, "Custom" (a WAV file) last (`config/save-sounds.json`). */
const SOUNDS = soundConfig.sounds.map((s) => ({
  value: s.id as SaveSound,
  label: s.label,
}));

const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

const label = (p: HudPosition) => HUD_POSITIONS.find((o) => o.value === p)?.label ?? p;

/** A 16:9 screen with six clickable spots; the selected one shows a mini pill. */
function PositionPicker({
  value,
  onChange,
}: {
  value: HudPosition;
  onChange: (p: HudPosition) => void;
}) {
  const spots = useRef<(HTMLButtonElement | null)[]>([]);

  const move = (e: KeyboardEvent) => {
    const next = step(SPOTS.indexOf(value), e.key);
    const p = next === null ? undefined : SPOTS[next];
    if (next === null || !p) return;
    e.preventDefault();
    if (p !== value) onChange(p);
    spots.current[next]?.focus();
  };

  return (
    <div
      className="overlay-screen"
      role="radiogroup"
      aria-label="Overlay position"
      onKeyDown={move}
    >
      {SPOTS.map((p, i) => {
        const on = p === value;
        return (
          <button
            key={p}
            ref={(el) => {
              spots.current[i] = el;
            }}
            type="button"
            role="radio"
            aria-checked={on}
            aria-label={label(p)}
            title={label(p)}
            tabIndex={on ? 0 : -1}
            className={`spot r${Math.floor(i / 3)} c${i % 3}${on ? " on" : ""}`}
            onClick={() => {
              onChange(p);
            }}
          >
            {on ? (
              <span className="mini-pill">
                <span className="dot" />
              </span>
            ) : (
              <span className="mark" />
            )}
          </button>
        );
      })}
      <span className="taskbar" aria-hidden />
    </div>
  );
}

export function OverlayPage() {
  const settings = useApp((s) => s.settings);
  const update = useApp((s) => s.update);
  const notify = useApp((s) => s.notify);
  if (!settings) return null;
  const hud = settings.general.hud;

  // Applied right away so Preview (and the live overlay) follow at once.
  const set = (mutate: (h: typeof hud) => void) => {
    update(
      (d) => {
        mutate(d.general.hud);
      },
      { immediate: true },
    );
  };

  const preview = () => {
    commands.previewHud().catch((e: unknown) => {
      notify("error", "Could not show the preview", errorMessage(e));
    });
  };

  // Plays the sound as currently set (after the store has the latest change).
  const playSound = () => {
    const g = useApp.getState().settings?.general;
    if (!g) return;
    commands
      .previewSaveSound(g.saveSound, g.saveSoundPath, g.saveSoundVolume)
      .catch((e: unknown) => {
        notify("error", "Could not play the sound", errorMessage(e));
      });
  };
  const setSound = (mutate: (g: GeneralSettings) => void, play = true) => {
    update(
      (d) => {
        mutate(d.general);
      },
      { immediate: true },
    );
    if (play) playSound();
  };
  const chooseFile = async () => {
    const p = await commands.pickSoundFile(general.saveSoundPath ?? undefined);
    if (p)
      setSound((g) => {
        g.saveSound = "custom";
        g.saveSoundPath = p;
      });
  };
  const general = settings.general;

  return (
    <div className="page">
      <div className="page-head">
        <h1>Overlay</h1>
      </div>
      <p className="muted" style={{ margin: 0 }}>
        Floats over games, never in your recordings.
      </p>

      <Section title="Placement" description="On your main display, clear of the taskbar.">
        <Field label="Position" description={label(hud.position)}>
          <PositionPicker
            value={hud.position}
            onChange={(p) => {
              set((h) => {
                h.position = p;
              });
            }}
          />
        </Field>
        <Field label="Size" description="Display scaling applies on top.">
          <Segmented<HudSize>
            value={hud.size}
            options={[
              { value: "small", label: "Small" },
              { value: "medium", label: "Medium" },
              { value: "large", label: "Large" },
            ]}
            onChange={(v) => {
              set((h) => {
                h.size = v;
              });
              preview();
            }}
          />
        </Field>
        <Field
          label="Preview"
          description="Shows the clip saved popup there for a few seconds, even when it's turned off."
        >
          <Button icon="play" onClick={preview}>
            Preview
          </Button>
        </Field>
      </Section>

      <Section title="What shows">
        <Field
          label="Show the overlay"
          description="A small round badge that's always visible: red dot while the replay buffer runs or you record, amber when paused, grey when off."
        >
          <Toggle
            label="Show the overlay"
            value={hud.overlay}
            onChange={(v) => {
              set((h) => {
                h.overlay = v;
              });
            }}
          />
        </Field>
        <Field
          label="Clip saved popup"
          description="“Clip saved · 0:30 · ready to paste” for a few seconds after saving, plus recording and error messages. Follows Windows light/dark mode and shows even when the overlay is hidden."
        >
          <Toggle
            label="Clip saved popup"
            value={hud.clipPopup}
            onChange={(v) => {
              set((h) => {
                h.clipPopup = v;
              });
            }}
          />
        </Field>
      </Section>

      <Section title="Sound" description="Plays when a clip is saved, also over fullscreen games.">
        <Field label="Play a sound when a clip is saved">
          <Toggle
            label="Play a sound when a clip is saved"
            value={general.soundOnSave}
            onChange={(v) => {
              setSound((g) => {
                g.soundOnSave = v;
              }, v);
            }}
          />
        </Field>
        <Field label="Sound">
          <div className="row" style={{ gap: 6 }}>
            <Select
              value={general.saveSound}
              options={SOUNDS}
              width={150}
              onChange={(v) => {
                if (v === "custom" && !general.saveSoundPath) {
                  void chooseFile();
                  return;
                }
                setSound((g) => {
                  g.saveSound = v;
                });
              }}
            />
            <Button icon="play" variant="ghost" title="Play the sound" onClick={playSound} />
          </div>
        </Field>
        {general.saveSound === "custom" && (
          <Field
            label="Sound file"
            description={
              general.saveSoundPath ? (
                <span title={general.saveSoundPath}>{fileName(general.saveSoundPath)}</span>
              ) : (
                "No file chosen"
              )
            }
          >
            <Button icon="folder" onClick={() => void chooseFile()}>
              Choose WAV…
            </Button>
          </Field>
        )}
        <Field label="Volume">
          <div className="row" style={{ gap: 10 }}>
            <Slider
              value={general.saveSoundVolume}
              min={0}
              max={100}
              width={180}
              onChange={(v) => {
                update((d) => {
                  d.general.saveSoundVolume = v;
                });
              }}
              onCommit={playSound}
              onDoubleClick={() => {
                setSound((g) => {
                  g.saveSoundVolume = soundConfig.defaultVolume;
                });
              }}
              title={`Double-click: ${soundConfig.defaultVolume} %`}
            />
            <span className="muted small" style={{ minWidth: 36, textAlign: "right" }}>
              {general.saveSoundVolume} %
            </span>
          </div>
        </Field>
      </Section>

      <Banner tone="info">
        The overlay can't appear over exclusive-fullscreen games; borderless and windowed games
        work. The sound plays there too.
      </Banner>
    </div>
  );
}
