import { create } from "zustand";

export interface EditorRequest {
  path: string;
  /** Screen rect the editor grows from (the clip preview dialog). */
  from?: { left: number; top: number; width: number; height: number };
  /** Start at this time (seconds), e.g. where the preview was. */
  at?: number;
}

interface EditorStore {
  /** The clip open in the editor modal (main window), if any. */
  editor: EditorRequest | null;
  /** The open editor has edits that haven't been saved (closing asks first). */
  dirty: boolean;
  open: (path: string, from?: EditorRequest["from"], at?: number) => void;
  close: () => void;
  setDirty: (dirty: boolean) => void;
}

export const useEditor = create<EditorStore>((set) => ({
  editor: null,
  dirty: false,
  open: (path, from, at) => {
    set({ editor: { path, from, at } });
  },
  close: () => {
    set({ editor: null, dirty: false });
  },
  setDirty: (dirty) => {
    set({ dirty });
  },
}));
