import type { DragEvent } from "react";

import { commands } from "../../lib/tauri/commands";
import { errorMessage } from "../../lib/tauri/types";
import { useApp } from "../../stores/app";

/**
 * Props that let a clip be dragged out of Vido as a file (into Discord, Explorer,
 * a browser upload box…). The web drag is replaced by the system's file drag.
 */
export function dragOut(path: string) {
  return {
    draggable: true,
    onDragStart: (e: DragEvent) => {
      e.preventDefault();
      commands.dragClip(path).catch((err: unknown) => {
        useApp.getState().notify("error", "Couldn't drag the clip", errorMessage(err));
      });
    },
  };
}
