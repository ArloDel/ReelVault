import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { getSettings, updateSetting, type AppError, type Settings } from "@/lib/api";

export function useSettings() {
  return useQuery<Settings, AppError>({ queryKey: ["settings"], queryFn: getSettings, staleTime: Infinity });
}

/** Stores one choice. Null goes back to the default. */
export function useUpdateSetting() {
  const queryClient = useQueryClient();
  return useMutation<void, AppError, Parameters<typeof updateSetting>>({
    mutationFn: ([key, value]) => updateSetting(key, value),
    onSettled: () => queryClient.invalidateQueries({ queryKey: ["settings"] }),
  });
}
