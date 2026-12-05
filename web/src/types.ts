// JSON shapes returned by the WASM `Explorer` (see crates/corpus/src/stats.rs
// and crates/corpus/src/view.rs), as Zod schemas; the types are derived from them.
// Keep in sync with the Rust `to_json` code.

import { z } from "zod/mini";

export const GenreSchema = z.enum(["comedy", "history", "tragedy", "romance", "poetry", "unknown"]);
export type Genre = z.infer<typeof GenreSchema>;

/** Pairs indexed by counting mode: [spoken only, with stage text]. */
function perMode<T extends z.ZodMiniType>(item: T) {
  return z.tuple([item, item]);
}

export const WorkInfoSchema = z.object({
  id: z.number(),
  title: z.string(),
  short: z.string(),
  genre: GenreSchema,
  year: z.nullable(z.number()),
  /** "book": an uploaded text (the generic profile), one work in sections. */
  kind: z.enum(["play", "sonnets", "poem", "book"]),
  /** Who wrote it, when known (a book's Gutenberg `Author:` line). From the file: show it only as text. */
  author: z.nullable(z.string()),
  /** Who translated it, when known (a book's Gutenberg `Translator:` line). Shown only as text. */
  translator: z.nullable(z.string()),
  tokens: perMode(z.number()),
});
export type WorkInfo = z.infer<typeof WorkInfoSchema>;

/** How the corpus was read: Shakespeare's plays and poems, or any text in sections. */
export const ProfileSchema = z.enum(["shakespeare", "generic"]);
export type Profile = z.infer<typeof ProfileSchema>;

/** One of the corpus's most or least frequent words. */
export const TopWordSchema = z.object({
  word: z.string(),
  count: z.number(),
  per_10k: z.number(),
});
export type TopWord = z.infer<typeof TopWordSchema>;

/** One bar of the word-frequency histogram: how many different words occur `lo` to `hi` times. */
export const FreqBinSchema = z.object({
  lo: z.number(),
  hi: z.number(),
  words: z.number(),
});
export type FreqBin = z.infer<typeof FreqBinSchema>;

export const SummarySchema = z.object({
  profile: ProfileSchema,
  edition: z.string(),
  /** What segmentation noticed, e.g. overlong words skipped in an upload. */
  warnings: z.array(z.string()),
  tokens: perMode(z.number()),
  vocab_size: perMode(z.number()),
  works: z.array(WorkInfoSchema),
  /** The 5 most frequent words, per mode, without function words ("the", "and"…). */
  top_words: perMode(z.array(TopWordSchema)),
  /** The 5 least frequent words, per mode, without function words: usually the first 5 seen only once. */
  rare_words: perMode(z.array(TopWordSchema)),
  /** How many words, per mode and without function words, occur exactly once. */
  once: perMode(z.number()),
  /** The word-frequency histogram per mode, in doubling bins (1, 2, 3–4, 5–8, …), without function words. */
  freq_bins: perMode(z.array(FreqBinSchema)),
  /** [rank, count] samples of the rank–frequency curve, per mode. */
  zipf: perMode(z.array(z.tuple([z.number(), z.number()]))),
});
export type Summary = z.infer<typeof SummarySchema>;

export const CompletionSchema = z.object({
  word: z.string(),
  count: z.number(),
});
export type Completion = z.infer<typeof CompletionSchema>;

export const LocationSchema = z.object({
  work: z.number(),
  work_short: z.string(),
  act: z.number(),
  scene: z.number(),
  speaker: z.nullable(z.string()),
  line_number: z.number(),
});
export type Location = z.infer<typeof LocationSchema>;

export const WorkCountSchema = z.object({
  work: z.number(),
  count: z.number(),
  tokens: z.number(),
  per_10k: z.number(),
});
export type WorkCount = z.infer<typeof WorkCountSchema>;

/** A word's count in one section of an uploaded text (its chapters, books, letters or equal parts). */
export const SectionCountSchema = z.object({
  section: z.number(),
  /** The section's heading as in the text, or "Part N". From the file: show it only as text. */
  name: z.string(),
  count: z.number(),
  tokens: z.number(),
  per_10k: z.number(),
});
export type SectionCount = z.infer<typeof SectionCountSchema>;

export const GenreCountSchema = z.object({
  genre: GenreSchema,
  count: z.number(),
  tokens: z.number(),
  per_10k: z.number(),
});
export type GenreCount = z.infer<typeof GenreCountSchema>;

export const SpeakerCountSchema = z.object({
  name: z.string(),
  work_short: z.string(),
  count: z.number(),
  speaker_words: z.number(),
  per_1k: z.number(),
});
export type SpeakerCount = z.infer<typeof SpeakerCountSchema>;

export const CollocateSchema = z.object({
  word: z.string(),
  together: z.number(),
  total: z.number(),
  ll: z.number(),
});
export type Collocate = z.infer<typeof CollocateSchema>;

export const TrieFactsSchema = z.object({
  depth: z.number(),
  words_with_prefix: z.number(),
  extensions: z.number(),
  longest_extension: z.nullable(z.string()),
  siblings: z.number(),
  share_of_parent: z.number(),
});
export type TrieFacts = z.infer<typeof TrieFactsSchema>;

export const NotFoundSchema = z.object({
  found: z.literal(false),
  query: z.string(),
  suggestions: z.array(z.string()),
  /** The text only occurs in speaker names or stage directions. */
  stage_only: z.boolean(),
});
export type NotFound = z.infer<typeof NotFoundSchema>;

export const StatsSchema = z.object({
  found: z.literal(true),
  query: z.string(),
  is_word: z.boolean(),
  include_stage: z.boolean(),
  frequency: z.number(),
  corpus_tokens: z.number(),
  per_million: z.number(),
  rank: z.nullable(z.number()),
  vocab_size: z.number(),
  top_percent: z.nullable(z.number()),
  distinct_words: z.number(),
  /** For a prefix: its most frequent words, [word, count]. */
  words: z.array(z.tuple([z.string(), z.number()])),
  by_work: z.array(WorkCountSchema),
  by_genre: z.array(GenreCountSchema),
  /** Per section, in reading order; empty for Shakespeare. */
  by_section: z.array(SectionCountSchema),
  works_containing: z.number(),
  dispersion_dp: z.number(),
  top_speakers: z.array(SpeakerCountSchema),
  top_speakers_by_rate: z.array(SpeakerCountSchema),
  collocates: z.array(CollocateSchema),
  collocates_all: z.array(CollocateSchema),
  position_histogram: z.array(z.number()),
  trie: TrieFactsSchema,
  first: z.nullable(LocationSchema),
  last: z.nullable(LocationSchema),
  hapax: z.boolean(),
  unique_work: z.nullable(z.string()),
});
export type Stats = z.infer<typeof StatsSchema>;

/** What `stats` answers: the statistics, or why the query wasn't found. */
export const StatsOrNotFoundSchema = z.discriminatedUnion("found", [StatsSchema, NotFoundSchema]);

export const KwicEntrySchema = z.object({
  location: LocationSchema,
  before: z.string(),
  matched: z.string(),
  after: z.string(),
});
export type KwicEntry = z.infer<typeof KwicEntrySchema>;

export const KwicSchema = z.object({
  total: z.number(),
  offset: z.number(),
  entries: z.array(KwicEntrySchema),
});
export type Kwic = z.infer<typeof KwicSchema>;

/** What `kwic` and `kwic_sample` answer: the lines, or why the query wasn't found. */
export const KwicOrNotFoundSchema = z.union([KwicSchema, NotFoundSchema]);

export const RoleSchema = z.enum(["path", "target", "sibling", "descendant"]);
export type Role = z.infer<typeof RoleSchema>;

export const MoreSchema = z.object({
  /** Hidden child branches. */
  nodes: z.number(),
  words: z.number(),
  count: z.number(),
});
export type More = z.infer<typeof MoreSchema>;

export const TrieNodeSchema = z.object({
  id: z.number(),
  ch: z.string(),
  prefix: z.string(),
  depth: z.number(),
  /** A counted word ends here. */
  word: z.boolean(),
  count: z.number(),
  subtree_count: z.number(),
  subtree_words: z.number(),
  /** 0.15–1, decaying with trie distance from the target. */
  focus: z.number(),
  role: RoleSchema,
  // A getter, so the schema can refer to itself.
  get children(): z.ZodMiniArray<typeof TrieNodeSchema> {
    return z.array(TrieNodeSchema);
  },
  more: z.nullable(MoreSchema),
});
export type TrieNode = z.infer<typeof TrieNodeSchema>;

/** What `expand` answers: the node, or an error for an unknown node id. */
export const ExpandSchema = z.union([TrieNodeSchema, z.object({ error: z.string() })]);

export const TrieViewSchema = z.object({
  query: z.string(),
  /** False when only a prefix of the query is in the trie. */
  found: z.boolean(),
  target: z.number(),
  target_prefix: z.string(),
  include_stage: z.boolean(),
  node_count: z.number(),
  root: TrieNodeSchema,
});
export type TrieView = z.infer<typeof TrieViewSchema>;

export const CompletionsSchema = z.array(CompletionSchema);

export interface TrieViewOptions {
  siblings?: number;
  depth?: number;
  children?: number;
  maxNodes?: number;
}
