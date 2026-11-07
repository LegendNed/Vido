import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { highlight, SettingsSearchContext, searchTerms, useSearchRow } from "./settingsSearch";

function Row({ text }: { text: string }) {
  const { hidden } = useSearchRow(text);
  return hidden ? null : <i>{text}</i>;
}

/** The rows shown for `query` inside a group/section whose text is `around`. */
function shown(query: string, around: string, rows: string[]): string {
  return renderToStaticMarkup(
    <SettingsSearchContext.Provider
      value={{ terms: searchTerms(query), inherited: around.toLowerCase(), counter: null }}
    >
      {rows.map((r) => (
        <Row key={r} text={r} />
      ))}
    </SettingsSearchContext.Provider>,
  );
}

describe("settings search", () => {
  it("shows a row when every word is in it or in the section around it", () => {
    const rows = ["Codec", "Bitrate"];
    expect(shown("audio codec", "Audio format", rows)).toBe("<i>Codec</i>");
    expect(shown("  CODEC  ", "Video", rows)).toBe("<i>Codec</i>");
    expect(shown("audio", "Audio format", rows)).toBe("<i>Codec</i><i>Bitrate</i>");
    expect(shown("video codec", "Audio format", rows)).toBe("");
  });

  it("shows everything when not searching", () => {
    expect(shown("   ", "", ["Codec", "Bitrate"])).toBe("<i>Codec</i><i>Bitrate</i>");
  });

  it("marks matched words, case-insensitively", () => {
    const out = renderToStaticMarkup(<p>{highlight("Audio codec (a+b)", ["codec", "a+b"])}</p>);
    expect(out).toBe(
      '<p>Audio <mark class="search-hit">codec</mark> (<mark class="search-hit">a+b</mark>)</p>',
    );
  });
});
