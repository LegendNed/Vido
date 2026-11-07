import type { DragEvent } from "react";

import { commands } from "../../lib/tauri/commands";
import { errorMessage } from "../../lib/tauri/types";
import { useApp } from "../../stores/app";

/** What can be done with a clip file from anywhere in the app; failures are reported. */
const run = (failed: string, fn: () => Promise<unknown>, done?: () => void) => {
  fn().then(done, (e: unknown) => {
    useApp.getState().notify("error", failed, errorMessage(e));
  });
};

export const clipFiles = {
  play: (path: string) => {
    run("Couldn't open the clip", () => commands.openClipExternal(path));
  },
  reveal: (path: string) => {
    run("Couldn't show the clip in its folder", () => commands.revealClip(path));
  },
  copy: (path: string) => {
    run(
      "Couldn't copy the clip",
      () => commands.copyClip(path),
      () => {
        useApp.getState().notify("info", "Clip copied", "Paste it anywhere with Ctrl+V.");
      },
    );
  },
  /**
   * Props that let a clip be dragged out of Vido as a file (into Discord, Explorer,
   * a browser upload box…). The web drag is replaced by the system's file drag.
   */
  dragOut: (path: string) => ({
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.preventDefault();
      run("Couldn't drag the clip", () => commands.dragClip(path));
    },
  }),
};
