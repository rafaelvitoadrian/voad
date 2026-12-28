//! Keep byte offsets in the draft, never reserialize the rest of a condition.
use super::super::import::name;
use super::*;
pub(super) fn branches(s: &str) -> Vec<(usize, String, Range<usize>)> {
    let mut rows = Vec::new();
    let mut pending = vec![(0usize, String::new(), 0..s.len())];
    while let Some((level, join, r)) = pending.pop() {
        if level > 32 || rows.len() > 512 {
            break;
        }
        let text = &s[r.clone()];
        let tokens = structure::tokens(text);
        if tokens.is_empty() {
            continue;
        }
        let mut depth = 0i32;
        let mut case = 0;
        let mut between = false;
        let mut cuts = Vec::new();
        let mut wrapped = true;
        for (i, t) in tokens.iter().enumerate() {
            let word = t.as_str().to_ascii_uppercase();
            match word.as_str() {
                "(" => depth += 1,
                ")" => depth -= 1,
                _ if depth != 0 => {}
                "CASE" => case += 1,
                "END" if case > 0 => case -= 1,
                _ if case != 0 => {}
                "BETWEEN" => between = true,
                "AND" if between => between = false,
                "AND" | "OR" => cuts.push((i, word)),
                _ => {}
            }
            if depth == 0 && i + 1 < tokens.len() {
                wrapped = false
            }
            if depth < 0 {
                return vec![];
            }
        }
        if depth != 0 || case != 0 || between {
            return vec![];
        }
        if level > 0 {
            rows.push((level, join, r.clone()))
        }
        if tokens[0].as_str().eq_ignore_ascii_case("SELECT") {
            continue;
        }
        if wrapped && tokens.len() > 2 && tokens[0].as_str() == "(" {
            pending.push((
                level + 1,
                "Group".into(),
                r.start + tokens[1].start()..r.start + tokens[tokens.len() - 2].end(),
            ));
        } else if !cuts.is_empty() {
            // At this level the OR branches each own their tighter AND terms.
            if cuts.iter().any(|(_, w)| w == "OR") {
                cuts.retain(|(_, w)| w == "OR")
            }
            if cuts[0].0 == 0 {
                return vec![];
            }
            let mut end = tokens.len();
            for (a, join) in cuts
                .into_iter()
                .rev()
                .map(|(i, join)| (i + 1, join))
                .chain(std::iter::once((0, "First".to_owned())))
            {
                if a >= end {
                    return vec![];
                }
                pending.push((
                    level + 1,
                    join,
                    r.start + tokens[a].start()..r.start + tokens[end - 1].end(),
                ));
                end = a.saturating_sub(1);
            }
        }
    }
    rows
}

pub(super) fn candidates(s: &str, cols: &[String]) -> Vec<(Range<usize>, Vec<String>)> {
    let t = structure::tokens(s);
    let mut out = Vec::new();
    let mut by_name = std::collections::BTreeMap::new();
    for c in cols {
        if let Some((_, col)) = c.split_once('.')
            && let Ok(k) = name(col)
        {
            by_name.entry(k).or_insert_with(Vec::new).push(c.clone());
        }
    }
    by_name.retain(|_, v| v.len() > 1);
    for (i, m) in t.iter().enumerate() {
        if i > 0 && matches!(t[i - 1].as_str(), "." | ":")
            || i > 0 && t[i - 1].as_str().eq_ignore_ascii_case("AS")
            || t.get(i + 1)
                .is_some_and(|n| matches!(n.as_str(), "." | "("))
        {
            continue;
        }
        if let Ok(k) = name(m.as_str())
            && let Some(choices) = by_name.get(&k)
        {
            out.push((m.range(), choices.clone()));
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn select_nested_terms_without_splitting_between_case_or_subqueries() {
        let s =
            "(é BETWEEN 1 AND 2 AND (b=1 OR c=3)) OR EXISTS (SELECT 1 FROM t WHERE p=1 AND q=2)";
        let rows = branches(s);
        assert_eq!(rows.iter().filter(|(n, _, _)| *n == 1).count(), 2);
        for want in ["é BETWEEN 1 AND 2", "b=1", "c=3"] {
            assert!(rows.iter().any(|(_, _, r)| &s[r.clone()] == want))
        }
        assert!(!rows.iter().any(|(_, _, r)| &s[r.clone()] == "q=2"));
        assert_eq!(branches("a=1 OR b=2 AND c=3")[1].2, 7..18);
        assert!(branches("CASE WHEN a=1 OR b=2 THEN 1 END = 1").is_empty());
        assert!(branches("(x AND").is_empty());
    }
    #[test]
    fn only_offer_unqualified_occurrences() {
        let cols = vec!["a.\"ID\"".into(), "b.\"ID\"".into(), "a.\"X\"".into()];
        let s = "COALESCE(a.id, id, :id, 'id', x) AS id";
        let a = candidates(s, &cols);
        assert_eq!(a.len(), 1);
        assert_eq!(&s[a[0].0.clone()], "id");
        assert_eq!(a[0].1, cols[..2]);
    }
}
