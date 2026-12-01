// JSON shapes returned by the WASM `Explorer` (see crates/corpus/src/stats.rs
// and crates/corpus/src/view.rs). Keep in sync with the Rust `to_json` code.

export type Genre = "comedy" | "history" | "tragedy" | "romance" | "poetry" | "unknown";

/** Pairs indexed by counting mode: [spoken only, with stage text]. */
export type PerMode<T> = [T, T];

export interface WorkInfo {
  id: number;
  title: string;
  short: string;
  genre: Genre;
  year: number | null;
  kind: "play" | "sonnets" | "poem";
  tokens: PerMode<number>;
}

export interface Summary {
  edition: string;
  tokens: PerMode<number>;
  vocab_size: PerMode<number>;
  works: WorkInfo[];
  /** [rank, count] samples of the rank–frequency curve, per mode. */
  zipf: PerMode<[number, number][]>;
}

export interface Completion {
  word: string;
  count: number;
}

export interface Location {
  work: number;
  work_short: string;
  act: number;
  scene: number;
  speaker: string | null;
  line_number: number;
}

export interface WorkCount {
  work: number;
  count: number;
  tokens: number;
  per_10k: number;
}

export interface GenreCount {
  genre: Genre;
  count: number;
  tokens: number;
  per_10k: number;
}

export interface SpeakerCount {
  name: string;
  work_short: string;
  count: number;
  speaker_words: number;
  per_1k: number;
}

export interface Collocate {
  word: string;
  together: number;
  total: number;
  ll: number;
}

export interface TrieFacts {
  depth: number;
  words_with_prefix: number;
  extensions: number;
  longest_extension: string | null;
  siblings: number;
  share_of_parent: number;
}

export interface NotFound {
  found: false;
  query: string;
  suggestions: string[];
  /** The text only occurs in speaker names or stage directions. */
  stage_only: boolean;
}

export interface Stats {
  found: true;
  query: string;
  is_word: boolean;
  include_stage: boolean;
  frequency: number;
  corpus_tokens: number;
  per_million: number;
  rank: number | null;
  vocab_size: number;
  top_percent: number | null;
  distinct_words: number;
  /** For a prefix: its most frequent words, [word, count]. */
  words: [string, number][];
  by_work: WorkCount[];
  by_genre: GenreCount[];
  works_containing: number;
  dispersion_dp: number;
  top_speakers: SpeakerCount[];
  top_speakers_by_rate: SpeakerCount[];
  collocates: Collocate[];
  collocates_all: Collocate[];
  position_histogram: number[];
  trie: TrieFacts;
  first: Location | null;
  last: Location | null;
  hapax: boolean;
  unique_work: string | null;
}

export interface KwicEntry {
  location: Location;
  before: string;
  matched: string;
  after: string;
}

export interface Kwic {
  total: number;
  offset: number;
  entries: KwicEntry[];
}

export type Role = "path" | "target" | "sibling" | "descendant";

export interface More {
  /** Hidden child branches. */
  nodes: number;
  words: number;
  count: number;
}

export interface TrieNode {
  id: number;
  ch: string;
  prefix: string;
  depth: number;
  /** A counted word ends here. */
  word: boolean;
  count: number;
  subtree_count: number;
  subtree_words: number;
  /** 0.15–1, decaying with trie distance from the target. */
  focus: number;
  role: Role;
  children: TrieNode[];
  more: More | null;
}

export interface TrieView {
  query: string;
  /** False when only a prefix of the query is in the trie. */
  found: boolean;
  target: number;
  target_prefix: string;
  include_stage: boolean;
  node_count: number;
  root: TrieNode;
}

export interface TrieViewOptions {
  siblings?: number;
  depth?: number;
  children?: number;
  maxNodes?: number;
}
