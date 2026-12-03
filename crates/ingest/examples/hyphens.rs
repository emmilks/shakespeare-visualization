// Prints hyphenated word statistics, for checking the dash rule.
use corpus::Corpus;
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
    let c = Corpus::build(&text);
    let counts = c.word_counts(false);
    let mut hy: Vec<(&str, u64)> = c
        .vocab
        .iter()
        .zip(&counts)
        .filter(|(w, n)| w.contains('-') && **n > 0)
        .map(|(w, n)| (w.as_str(), *n))
        .collect();
    hy.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    println!("hyphenated types: {}, tokens: {}", hy.len(), hy.iter().map(|x| x.1).sum::<u64>());
    println!("top: {:?}", &hy[..30]);
    let once: Vec<_> = hy.iter().filter(|x| x.1 == 1).map(|x| x.0).collect();
    println!("hapax sample: {:?}", once.iter().step_by(once.len() / 40 + 1).collect::<Vec<_>>());
}
