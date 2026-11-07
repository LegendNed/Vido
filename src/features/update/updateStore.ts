import { create } from "zustand";

import type { UpdateInfo } from "../../lib/tauri/types";

interface UpdateStore {
  /** A newer version on GitHub (from the last check). */
  pending: UpdateInfo | null;
  /** The update dialog is open. */
  dialogOpen: boolean;
  setPending: (u: UpdateInfo | null) => void;
  setDialogOpen: (open: boolean) => void;
}

export const useUpdate = create<UpdateStore>((set) => ({
  pending: null,
  dialogOpen: false,
  setPending: (pending) => {
    set({ pending });
  },
  setDialogOpen: (dialogOpen) => {
    set({ dialogOpen });
  },
}));
