import { setMovieDialog, useMovieDialog } from "@/hooks/useMovieDialog";
import { EditMetadataDialog } from "./EditMetadataDialog";

const close = () => setMovieDialog(null);

/** The dialog that is open about a film, if any. */
export function MovieDialogs() {
  const dialog = useMovieDialog();
  if (!dialog) return null;
  return <EditMetadataDialog key={dialog.movieId} movieId={dialog.movieId} onClose={close} />;
}
