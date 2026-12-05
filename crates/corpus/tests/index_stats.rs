//! Consistency checks for the index, trie and statistics on both sample files.

use corpus::freq_hist::{freq_bins, FreqBin};
use corpus::stats::{self, Resolved};
use corpus::tokenize::tokenize;
use corpus::{Corpus, Index};

fn indexes() -> Vec<Index> {
    [include_str!("fixtures/mini_pg100.txt"), include_str!("fixtures/mini_1994.txt")]
        .iter()
        .map(|text| Index::new(Corpus::build(text)))
        .collect()
}

fn found(ix: &Index, q: &str, stage: bool) -> stats::Query {
    match stats::resolve(ix, q, stage) {
        Resolved::Found(q) => q,
        other => panic!("{q:?} not found: {other:?}"),
    }
}

#[test]
fn counts_add_up() {
    for ix in indexes() {
        for m in 0..2 {
            assert_eq!(ix.counts[m].iter().sum::<u64>(), ix.totals[m]);
            assert_eq!(ix.work_totals[m].iter().sum::<u64>(), ix.totals[m]);
            assert_eq!(ix.genre_totals[m].iter().sum::<u64>(), ix.totals[m]);
            assert_eq!(ix.trie.node(0).subtree_count[m], ix.totals[m]);
            assert_eq!(ix.trie.node(0).subtree_words[m], ix.vocab_size[m]);
        }
        assert!(ix.totals[1] > ix.totals[0], "stage text adds tokens");
    }
}

#[test]
fn every_counted_word_is_in_the_trie() {
    for ix in indexes() {
        for (w, word) in ix.corpus.vocab.iter().enumerate() {
            let node = ix.trie.find(word);
            if ix.counts[1][w] > 0 {
                let node = node.unwrap_or_else(|| panic!("{word} missing from trie"));
                assert_eq!(ix.trie.node(node).word, Some(w as u32));
                assert_eq!(ix.trie.node(node).count[1], ix.counts[1][w]);
                assert_eq!(ix.trie.prefix_of(node), *word);
            } else if let Some(n) = node {
                assert_eq!(ix.trie.node(n).word, None, "{word} is never counted");
            }
        }
    }
}

#[test]
fn ranks_are_competition_ranks() {
    for ix in indexes() {
        for m in 0..2 {
            for (w, &r) in ix.rank[m].iter().enumerate() {
                if ix.counts[m][w] == 0 {
                    assert_eq!(r, 0);
                } else {
                    let higher = ix.counts[m].iter().filter(|&&c| c > ix.counts[m][w]).count() as u32;
                    assert_eq!(r, higher + 1);
                }
            }
        }
    }
}

#[test]
fn word_stats_are_consistent() {
    for ix in indexes() {
        for stage in [false, true] {
            let q = found(&ix, "the", stage);
            assert!(q.is_word);
            let s = stats::compute(&ix, &q, stage);
            assert_eq!(s.frequency, ix.counts[usize::from(stage)][q.words[0] as usize]);
            assert_eq!(s.by_work.iter().map(|w| w.count).sum::<u64>(), s.frequency);
            assert_eq!(s.by_genre.iter().map(|g| g.count).sum::<u64>(), s.frequency);
            assert!((0.0..=1.0).contains(&s.dispersion_dp));
            assert_eq!(s.rank, Some(ix.rank[usize::from(stage)][q.words[0] as usize]));
            assert!(s.rank.unwrap() >= 1);
            assert_eq!(s.distinct_words, 1);
            assert!(s.first.is_some() && s.last.is_some());
            assert!(s.first.as_ref().unwrap().line_number <= s.last.as_ref().unwrap().line_number);
            let in_plays: u64 = s.by_work.iter().filter(|w| ix.is_play(w.work as usize)).map(|w| w.count).sum();
            assert_eq!(s.position_histogram.iter().sum::<u64>(), in_plays);
            assert!(s.position_histogram.len() == stats::POSITION_BINS);
        }
    }
}

#[test]
fn prefix_stats_aggregate_their_words() {
    for ix in indexes() {
        // "th" is not a word in either sample, so it is a prefix query.
        let q = found(&ix, "th", false);
        assert!(!q.is_word);
        let s = stats::compute(&ix, &q, false);
        let sum: u64 = q.words.iter().map(|&w| ix.counts[0][w as usize]).sum();
        assert_eq!(s.frequency, sum);
        assert_eq!(s.distinct_words as usize, q.words.len());
        assert!(q.words.iter().all(|&w| ix.corpus.vocab[w as usize].starts_with("th")));
        assert_eq!(s.rank, None);
        assert_eq!(s.trie.words_with_prefix as usize, q.words.len());
    }
}

#[test]
fn kwic_highlights_the_word() {
    for ix in indexes() {
        for stage in [false, true] {
            let q = found(&ix, "the", stage);
            let k = stats::kwic(&ix, &q, stage, 0, 1000);
            assert_eq!(k.total as usize, k.entries.len());
            assert_eq!(k.total, stats::compute(&ix, &q, stage).frequency);
            for e in &k.entries {
                assert_eq!(tokenize(&e.matched), vec!["the".to_string()], "{e:?}");
            }
            let page = stats::kwic(&ix, &q, stage, 1, 2);
            assert_eq!(page.entries.len(), 2);
            assert_eq!(page.entries[0].location.line_number, k.entries[1].location.line_number);
        }
    }
}

#[test]
fn kwic_sample_spreads_over_works() {
    for ix in indexes() {
        for stage in [false, true] {
            let q = found(&ix, "the", stage);
            let all = stats::kwic(&ix, &q, stage, 0, 100_000);
            let works: std::collections::BTreeSet<u16> = all.entries.iter().map(|e| e.location.work).collect();
            for n in [1, 3, 5, works.len(), works.len() + 2] {
                let k = stats::kwic_sample(&ix, &q, stage, n);
                assert_eq!(k.total, all.total);
                assert_eq!(k.entries.len(), n.min(all.entries.len()), "n={n}");
                let lines: Vec<u32> = k.entries.iter().map(|e| e.location.line_number).collect();
                assert!(lines.windows(2).all(|w| w[0] <= w[1]), "reading order: {lines:?}");
                let sample_works: std::collections::BTreeSet<u16> = k.entries.iter().map(|e| e.location.work).collect();
                assert_eq!(sample_works.len(), n.min(works.len()), "one line per work while works remain (n={n})");
                for e in &k.entries {
                    assert_eq!(tokenize(&e.matched), vec!["the".to_string()]);
                }
            }
        }
        // A word that occurs once gives one line.
        let rare = ix.counts[0].iter().position(|&c| c == 1).unwrap();
        let q = found(&ix, &ix.corpus.vocab[rare], false);
        assert_eq!(stats::kwic_sample(&ix, &q, false, 5).entries.len(), 1);
    }
}

#[test]
fn not_found_suggests_and_explains() {
    let ixs = indexes();
    let ix = &ixs[1]; // 1994 sample
    match stats::resolve(ix, "creaturs", false) {
        Resolved::NotFound { suggestions, stage_only, .. } => {
            assert_eq!(suggestions.first().map(String::as_str), Some("creatures"));
            assert!(!stage_only);
        }
        other => panic!("expected not found: {other:?}"),
    }
    // "enter" only appears in stage directions.
    match stats::resolve(ix, "Enter", false) {
        Resolved::NotFound { stage_only, .. } => assert!(stage_only),
        other => panic!("expected stage-only: {other:?}"),
    }
    assert!(matches!(stats::resolve(ix, "Enter", true), Resolved::Found(_)));
    assert!(matches!(stats::resolve(ix, "two words", false), Resolved::NotFound { .. }));
    assert!(matches!(stats::resolve(ix, "  ", false), Resolved::NotFound { .. }));
}

#[test]
fn top_words_are_the_most_frequent_without_function_words() {
    for ix in indexes() {
        for m in 0..2 {
            let top = stats::top_words(&ix, m, stats::TOP_WORDS);
            assert_eq!(top.len(), 5);
            let ids: Vec<usize> = top.iter().map(|t| ix.corpus.word_ids[&t.word] as usize).collect();
            for (t, &id) in top.iter().zip(&ids) {
                assert_eq!(t.count, ix.counts[m][id]);
                assert!((t.per_10k - t.count as f64 * 10_000.0 / ix.totals[m] as f64).abs() < 1e-9);
            }
            assert!(top.windows(2).all(|p| p[0].count >= p[1].count));
            assert!(top.iter().all(|t| !stats::STOPWORDS.contains(&t.word.as_str())), "{top:?}");
            let content = |w: &usize| !stats::STOPWORDS.contains(&ix.corpus.vocab[*w].as_str());
            let others = (0..ix.counts[m].len()).filter(|w| !ids.contains(w) && content(w)).map(|w| ix.counts[m][w]);
            assert!(others.max().unwrap_or(0) <= top[4].count);
        }
    }
    // Ties keep the order the words first appear in; asking for more than there are gives them all, but "and" and
    // "then" are function words.
    let ix = Index::new(Corpus::build_any("Bees and ants. Ants and bees, then cats."));
    let words: Vec<(String, u64)> = stats::top_words(&ix, 0, 10).into_iter().map(|t| (t.word, t.count)).collect();
    let expected = [("bees", 2), ("ants", 2), ("cats", 1)];
    assert_eq!(words, expected.map(|(w, c)| (w.to_string(), c)));
}

#[test]
fn rare_words_are_the_least_frequent_without_function_words() {
    for ix in indexes() {
        for m in 0..2 {
            let rare = stats::rare_words(&ix, m, stats::TOP_WORDS);
            assert_eq!(rare.len(), 5);
            let ids: Vec<usize> = rare.iter().map(|t| ix.corpus.word_ids[&t.word] as usize).collect();
            for (t, &id) in rare.iter().zip(&ids) {
                assert_eq!(t.count, ix.counts[m][id]);
                assert!((t.per_10k - t.count as f64 * 10_000.0 / ix.totals[m] as f64).abs() < 1e-9);
            }
            assert!(rare.iter().all(|t| !stats::STOPWORDS.contains(&t.word.as_str())), "{rare:?}");
            // The samples have many words seen once: the first five of them, in the order they appear.
            assert!(rare.iter().all(|t| t.count == 1), "{rare:?}");
            assert!(ids.windows(2).all(|p| p[0] < p[1]), "{ids:?}");
            let content = |w: usize| ix.counts[m][w] > 0 && !stats::STOPWORDS.contains(&ix.corpus.vocab[w].as_str());
            let once: Vec<usize> = (0..ix.counts[m].len()).filter(|&w| content(w) && ix.counts[m][w] == 1).collect();
            assert_eq!(ids, once[..5]);
            assert_eq!(stats::once_count(&ix, m), once.len() as u64);
        }
    }
    // Without words seen once, the rarest come first; ties keep the order the words first appear in, and "and" and
    // "then" are function words.
    let ix = Index::new(Corpus::build_any("Bees and ants. Ants and bees, then cats. Cats, cats, bees."));
    let words: Vec<(String, u64)> = stats::rare_words(&ix, 0, 10).into_iter().map(|t| (t.word, t.count)).collect();
    let expected = [("ants", 2), ("bees", 3), ("cats", 3)];
    assert_eq!(words, expected.map(|(w, c)| (w.to_string(), c)));
    assert_eq!(stats::once_count(&ix, 0), 0);
    assert_eq!(stats::rare_words(&ix, 0, 2).len(), 2);
}

#[test]
fn freq_bins_count_every_content_word_once() {
    for ix in indexes() {
        for m in 0..2 {
            let bins = freq_bins(&ix, m);
            let content = |w: usize| ix.counts[m][w] > 0 && !stats::STOPWORDS.contains(&ix.corpus.vocab[w].as_str());
            let n = (0..ix.counts[m].len()).filter(|&w| content(w)).count() as u64;
            assert_eq!(bins.iter().map(|b| b.words).sum::<u64>(), n);
            assert_eq!(bins[0], FreqBin { lo: 1, hi: 1, words: stats::once_count(&ix, m) });
            assert!(bins.windows(2).all(|p| p[1].lo == p[0].hi + 1 && p[1].hi == 2 * p[0].hi.max(1)), "{bins:?}");
            let top = stats::top_words(&ix, m, 1)[0].count;
            let last = bins.last().expect("a sample has words");
            assert!(last.lo <= top && top <= last.hi && last.words > 0, "{last:?}, top {top}");
        }
    }
    // cats 3, bees 3, ants 2; "and" and "then" are function words. A text without words has no bins.
    let ix = Index::new(Corpus::build_any("Bees and ants. Ants and bees, then cats. Cats, cats, bees."));
    let bins: Vec<(u64, u64, u64)> = freq_bins(&ix, 0).into_iter().map(|b| (b.lo, b.hi, b.words)).collect();
    assert_eq!(bins, vec![(1, 1, 0), (2, 2, 1), (3, 4, 2)]);
    assert!(freq_bins(&Index::new(Corpus::build_any("")), 0).is_empty());
}

#[test]
fn stats_survive_corpus_bin() {
    for ix in indexes() {
        let back = Index::from_bytes(&ix.corpus.to_bytes()).unwrap();
        let a = stats::compute(&ix, &found(&ix, "the", true), true).to_json().to_string();
        let b = stats::compute(&back, &found(&back, "the", true), true).to_json().to_string();
        assert_eq!(a, b);
        assert_eq!(stats::corpus_summary(&ix).to_string(), stats::corpus_summary(&back).to_string());
    }
}

#[test]
fn json_is_well_formed() {
    for ix in indexes() {
        let s = stats::compute(&ix, &found(&ix, "the", false), false).to_json().to_string();
        assert!(s.starts_with('{') && s.ends_with('}'));
        let (mut depth, mut in_str, mut esc) = (0i32, false, false);
        for c in s.chars() {
            match (in_str, esc, c) {
                (true, true, _) => esc = false,
                (true, false, '\\') => esc = true,
                (true, false, '"') => in_str = false,
                (false, _, '"') => in_str = true,
                (false, _, '{' | '[') => depth += 1,
                (false, _, '}' | ']') => depth -= 1,
                _ => {}
            }
            assert!(depth >= 0);
        }
        assert_eq!(depth, 0);
        assert!(!in_str);
    }
}
