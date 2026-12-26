import { useState } from "react";
import { PostcodeSearch } from "@nikescar/postcode-kr-react";
import type { PostcodeRecord } from "@nikescar/postcode-kr-core";

export default function ReactDemo() {
  const [selected, setSelected] = useState<PostcodeRecord | null>(null);

  return (
    <>
      <PostcodeSearch onSelect={r => { setSelected(r); }} />
      {selected && (
        <div style={{ marginTop: "0.75rem", padding: "0.6rem 0.75rem",
                      background: "#fafafa", border: "1px solid #eee",
                      borderRadius: "6px", fontSize: "0.82rem" }}>
          <strong>{selected.z}</strong> — {selected.s} {selected.g}
        </div>
      )}
    </>
  );
}
