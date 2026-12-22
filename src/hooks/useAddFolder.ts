import { useMutation, useQueryClient } from "@tanstack/react-query";
import { open } from "@tauri-apps/plugin-dialog";
import { addLibraryFolder, scanLibrary, type AppError } from "@/lib/api";
import { t } from "@/lib/i18n";

/** Asks for a folder, adds it to the library and starts its scan. Resolves to null when the user cancels. */
export function useAddFolder() {
  const queryClient = useQueryClient();
  return useMutation<string | null, AppError>({
    mutationFn: async () => {
      const path = await open({ directory: true, title: t("folders.pick") });
      if (!path) return null;
      const id = await addLibraryFolder(path);
      await queryClient.invalidateQueries({ queryKey: ["folders"] });
      await scanLibrary(id);
      return id;
    },
  });
}
