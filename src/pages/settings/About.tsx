import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { getVersion } from "@tauri-apps/api/app";
import tmdbLogo from "@/assets/tmdb.svg";
import { Modal } from "@/components/common/Modal";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { Row, Section } from "./fields";

export function About() {
  const version = useQuery({ queryKey: ["version"], queryFn: getVersion, staleTime: Infinity });
  const [reading, setReading] = useState(false);
  const license = (
    <Button variant="outline" onClick={() => setReading(true)}>
      {t("settings.about.license")}
    </Button>
  );
  return (
    <Section title="settings.about">
      <Row label="ReelVault" hint={version.data && t("settings.version", { version: version.data })} />
      {/* TMDB asks for these exact words, so they are not translated. */}
      <Row
        label="TMDB"
        hint={
          <span lang="en">This product uses the TMDB API but is not endorsed or certified by TMDB.</span>
        }
      >
        {/* The row already says TMDB. */}
        <img src={tmdbLogo} alt="" className="w-28" />
      </Row>
      <Row label="mpv" hint={<Software does="settings.about.mpv" site="github.com/mpv-player/mpv" />}>
        {license}
      </Row>
      <Row label="FFmpeg" hint={<Software does="settings.about.ffmpeg" site="github.com/FFmpeg/FFmpeg" />}>
        {license}
      </Row>
      {reading && <License onClose={() => setReading(false)} />}
    </Section>
  );
}

function Software({ does, site }: { does: string; site: string }) {
  return (
    <>
      <p>{t(does)}</p>
      <p className="select-text">{site}</p>
    </>
  );
}

/** The LGPL builds on the GPL, so both belong together. */
function License({ onClose }: { onClose: () => void }) {
  const text = useQuery({
    queryKey: ["license"],
    queryFn: async () => {
      const files = [import("@/assets/licenses/LGPL-3.0.txt?raw"), import("@/assets/licenses/GPL-3.0.txt?raw")];
      return (await Promise.all(files)).map((file) => file.default).join("\n\n");
    },
    staleTime: Infinity,
  });
  return (
    <Modal
      title={t("settings.about.licenseTitle")}
      onClose={onClose}
      className="h-[42rem] max-h-[calc(100%-3rem)] max-w-3xl flex-col open:flex"
    >
      <pre
        // Focusable, so the keyboard can scroll it.
        tabIndex={0}
        lang="en"
        className="mt-4 min-h-0 flex-1 overflow-y-auto rounded-md bg-muted/50 p-4 text-xs whitespace-pre-wrap outline-none select-text focus-visible:ring-3 focus-visible:ring-ring"
      >
        {text.data}
      </pre>
      <Button variant="outline" className="mt-4 self-end" onClick={onClose}>
        {t("common.close")}
      </Button>
    </Modal>
  );
}
