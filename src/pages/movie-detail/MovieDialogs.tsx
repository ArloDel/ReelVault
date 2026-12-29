import { setMovieDialog, useMovieDialog } from "@/hooks/useMovieDialog";
import { NumberDialog, SeriesDialog } from "@/pages/series/PlaceDialog";
import { EditMetadataDialog } from "./EditMetadataDialog";
import { MatchDialog } from "./MatchDialog";

const close = () => setMovieDialog(null);
const dialogs = { edit: EditMetadataDialog, match: MatchDialog, number: NumberDialog, series: SeriesDialog };

/** The dialog that is open about a film, if any. */
export function MovieDialogs() {
  const dialog = useMovieDialog();
  if (!dialog) return null;
  const Dialog = dialogs[dialog.kind];
  return <Dialog key={dialog.movieId} movieId={dialog.movieId} mediaId={dialog.mediaId} onClose={close} />;
}
