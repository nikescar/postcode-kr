import FlexSearch from "flexsearch";
import type { PostcodeRecord } from "./types.js";

export class SearchIndex {
  private idx: InstanceType<typeof FlexSearch.Document>;
  private records: PostcodeRecord[];

  constructor(records: PostcodeRecord[]) {
    this.records = records;
    this.idx = new FlexSearch.Document({
      tokenize: "forward",
      document: { id: "id", field: ["r", "d", "h", "g", "n", "z"] },
    });
    records.forEach((rec, i) =>
      this.idx.add({ id: i, ...rec } as unknown as Parameters<typeof this.idx.add>[0])
    );
  }

  search(query: string, opts: { limit?: number } = {}): PostcodeRecord[] {
    const limit = opts.limit ?? 300;
    const raw = this.idx.search(query, { limit, enrich: false }) as Array<{ result: number[] }>;
    const ids = new Set<number>();
    raw.forEach(r => r.result.forEach(id => ids.add(id)));
    return [...ids].slice(0, limit).map(i => this.records[i]);
  }
}
