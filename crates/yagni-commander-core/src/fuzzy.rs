//! Fuzzy matching for the command palette: the typed letters in order, not
//! necessarily next to each other, ignoring case and spaces. Letters that
//! start a word or follow the letter before score higher, so `copy` ranks
//! "Copy" (a word start, then a run) above "Compare by" (a start, a run,
//! then letters apart).

/// Points for each matched letter.
const LETTER: u32 = 1;
/// Extra for a letter at the start of a word.
const WORD_START: u32 = 8;
/// Extra for a letter right after the one matched before it.
const RUN: u32 = 6;

/// How well `query` matches `text`, higher is better; `None` when its
/// letters don't all appear in `text` in order. An empty query matches
/// everything with 0.
pub fn score(query: &str, text: &str) -> Option<u32> {
    let query: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(lower)
        .collect();
    if query.is_empty() {
        return Some(0);
    }
    let text: Vec<char> = text.chars().collect();
    let bonus = |j: usize| {
        let start = j == 0 || !text[j - 1].is_alphanumeric();
        LETTER + if start { WORD_START } else { 0 }
    };
    // best[j]: the best score with the query's letters so far matched and
    // the last of them at `text[j]`.
    let mut best: Vec<Option<u32>> = text
        .iter()
        .enumerate()
        .map(|(j, &c)| (lower(c) == query[0]).then(|| bonus(j)))
        .collect();
    for &letter in &query[1..] {
        let mut next = vec![None; text.len()];
        // The best of `best[..j - 1]`, which reach `j` with a gap.
        let mut before: Option<u32> = None;
        for j in 1..text.len() {
            if j >= 2 {
                before = before.max(best[j - 2]);
            }
            if lower(text[j]) != letter {
                continue;
            }
            let run = best[j - 1].map(|s| s + RUN);
            next[j] = run.max(before).map(|s| s + bonus(j));
        }
        best = next;
    }
    best.into_iter().flatten().max()
}

/// The indices of the `texts` that match `query`, best first, ties in their
/// own order.
pub fn rank<'a>(query: &str, texts: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let mut found: Vec<(usize, u32)> = texts
        .into_iter()
        .enumerate()
        .filter_map(|(ix, text)| score(query, text).map(|s| (ix, s)))
        .collect();
    found.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
    found.into_iter().map(|(ix, _)| ix).collect()
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_in_order_ignoring_case_and_spaces() {
        assert!(score("cbc", "Files: Compare by content").is_some());
        assert!(score("CBC", "files: compare by content").is_some());
        assert!(score("compare by", "Files: Compare by content").is_some());
        assert_eq!(score("bc c", "Files: Compare by content"), None, "order");
        assert_eq!(score("x", "Files: Copy"), None);
        assert_eq!(score("copyy", "Files: Copy"), None, "each letter once");
        assert_eq!(score("", "anything"), Some(0));
        assert_eq!(score("  ", "anything"), Some(0));
        assert_eq!(score("a", ""), None);
    }

    #[test]
    fn word_starts_and_runs_score_higher() {
        // c (start) o (run) p (run) y (run).
        assert_eq!(
            score("copy", "Files: Copy"),
            Some(4 * LETTER + WORD_START + 3 * RUN)
        );
        // A letter inside a word, after a gap, gets nothing extra.
        assert_eq!(score("o", "Files: Copy"), Some(LETTER));
        assert_eq!(
            score("f", "Files"),
            Some(LETTER + WORD_START),
            "at the very start"
        );
        // A word start after a gap beats a run of letters inside words.
        let start = score("sf", "Files: Same folder").unwrap();
        let inside = score("me", "Files: Same folder").unwrap();
        assert!(start > inside, "{start} {inside}");
    }

    #[test]
    fn the_best_placement_counts() {
        // "co" could take the C of "Commands" and an o far away; the run
        // in "Copy" scores higher.
        let s = score("co", "Commands: Copy").unwrap();
        assert_eq!(s, 2 * LETTER + WORD_START + RUN);
        // The run in "copy" beats the p found first, inside "Ample".
        assert_eq!(score("py", "Ample copy"), Some(2 * LETTER + RUN));
    }

    #[test]
    fn rank_puts_the_best_first_and_keeps_ties_in_order() {
        let texts = [
            "Files: Compare by content",
            "Files: Copy",
            "Mark: Select all",
            "Files: Copy files",
        ];
        // "Compare by" has c, o, p, y too, but no run.
        assert_eq!(rank("copy", texts), [1, 3, 0]);
        assert_eq!(rank("cp", texts), [0, 1, 3], "a tie: menu order");
        assert_eq!(rank("", texts), [0, 1, 2, 3]);
        assert_eq!(rank("zzz", texts), Vec::<usize>::new());
    }

    #[test]
    fn letters_that_lowercase_to_several_still_compare() {
        // 'İ' lowercases to "i̇"; its first char is compared.
        assert!(score("i", "İstanbul").is_some());
    }
}
