import { setMovieDialog, useMovieDialog } from "@/hooks/useMovieDialog";
import { EditMetadataDialog } from "./EditMetadataDialog";
import { MatchDialog } from "./MatchDialog";

const close = () => setMovieDialog(null);

/** The dialog that is open about a film, if any. */
export function MovieDialogs() {
  const dialog = useMovieDialog();
  if (!dialog) return null;
  const Dialog = dialog.kind === "edit" ? EditMetadataDialog : MatchDialog;
  return <Dialog key={dialog.movieId} movieId={dialog.movieId} onClose={close} />;
}
