//! 文書の中のコミットハッシュの検出と、GitHubのコミットへのリンクへの置きかえ（ADR 0017）。

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// コミットハッシュの候補。位置は行の中のバイト位置。
#[derive(Debug, PartialEq)]
pub struct Candidate<'a> {
    /// 1から始まる行番号
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub text: &'a str,
}

/// リンクの無いコミットハッシュ。
#[derive(Debug, PartialEq)]
pub struct Hit {
    pub line: usize,
    pub text: String,
}

impl Hit {
    /// 報告の文（パスと行を除く）。
    pub fn message(&self) -> String {
        format!("コミット {} にリンクがありません", self.text)
    }
}

/// 候補の前後に来ると候補としない文字。
fn is_blocking(b: Option<&u8>) -> bool {
    b.is_some_and(|&b| {
        b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'/' | b'.' | b'#' | b'@')
    })
}

/// 区間の中の、URLの範囲。`<http(s)://...>` の自動リンクと、空白で区切った語のうち `http(s)://` で始まるもの。
fn url_ranges(text: &str) -> Vec<(usize, usize)> {
    let is_url = |s: &str| s.starts_with("http://") || s.starts_with("https://");
    let words = text
        .split(char::is_whitespace)
        .scan(0, |at, word| {
            let start = text[*at..].find(word).map_or(*at, |i| *at + i);
            *at = start + word.len();
            Some((start, word))
        })
        .filter(|&(_, word)| is_url(word))
        .map(|(start, word)| (start, start + word.len()));
    let autolinks = text.match_indices('<').filter_map(|(at, _)| {
        let rest = &text[at + 1..];
        let close = rest.find('>')?;
        is_url(rest).then_some((at, at + 1 + close + 1))
    });
    words.chain(autolinks).collect()
}

/// 区間の中の候補（前後の文字は行全体で見る）。
fn in_text<'a>(
    line_number: usize,
    line: &'a str,
    offset: usize,
    text: &'a str,
) -> Vec<Candidate<'a>> {
    let bytes = line.as_bytes();
    let urls = url_ranges(text);
    let tb = text.as_bytes();
    let runs = (0..tb.len())
        .filter(|&i| {
            tb[i].is_ascii_alphanumeric() && (i == 0 || !tb[i - 1].is_ascii_alphanumeric())
        })
        .map(|start| {
            (
                start,
                start
                    + tb[start..]
                        .iter()
                        .take_while(|b| b.is_ascii_alphanumeric())
                        .count(),
            )
        });
    runs.filter(|&(start, end)| {
        let word = &text[start..end];
        (7..=40).contains(&word.len())
            && word.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            && !is_blocking((offset + start).checked_sub(1).and_then(|i| bytes.get(i)))
            && !is_blocking(bytes.get(offset + end))
            && !urls.iter().any(|&(u, v)| u <= start && end <= v)
    })
    .map(|(start, end)| Candidate {
        line: line_number,
        start: offset + start,
        end: offset + end,
        text: &text[start..end],
    })
    .collect()
}

/// 文書の中の候補。
pub fn candidates(content: &str) -> Vec<Candidate<'_>> {
    crate::links::plain_lines(content)
        .into_iter()
        .flat_map(|(number, line, texts)| {
            texts
                .into_iter()
                .flat_map(move |(offset, text)| in_text(number, line, offset, text))
        })
        .collect()
}

/// 解決したハッシュをリンクに置きかえる。置きかえた候補も返す。
pub fn link(content: &str, repo: &str, resolved: &HashMap<String, String>) -> (String, Vec<Hit>) {
    let found: Vec<Candidate<'_>> = candidates(content)
        .into_iter()
        .filter(|c| resolved.contains_key(c.text))
        .collect();
    let out = content
        .split_inclusive('\n')
        .enumerate()
        .map(|(index, line)| {
            let (rewritten, last) = found.iter().filter(|c| c.line == index + 1).fold(
                (String::new(), 0),
                |(mut out, last), c| {
                    out.push_str(&line[last..c.start]);
                    out.push_str(&format!(
                        "[{}](https://github.com/{repo}/commit/{})",
                        c.text, resolved[c.text]
                    ));
                    (out, c.end)
                },
            );
            rewritten + &line[last..]
        })
        .collect();
    let hits = found
        .iter()
        .map(|c| Hit {
            line: c.line,
            text: c.text.to_owned(),
        })
        .collect();
    (out, hits)
}

/// `git remote get-url origin` のURLから `<owner>/<repo>` を求める。GitHubのURLでなければNone。
pub fn remote_repo(url: &str) -> Option<String> {
    let url = url.trim();
    let path = [
        "git@github.com:",
        "ssh://git@github.com/",
        "https://github.com/",
    ]
    .iter()
    .find_map(|prefix| url.strip_prefix(prefix))?;
    let path = path.strip_suffix(".git").unwrap_or(path);
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [owner, repo] if !owner.is_empty() && !repo.is_empty() => Some(format!("{owner}/{repo}")),
        _ => None,
    }
}

/// リモート `origin` の `<owner>/<repo>`。
pub fn origin_repo(root: &Path) -> Option<String> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(root)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| remote_repo(&String::from_utf8_lossy(&output.stdout)))
        .flatten()
}

/// 候補を、リポジトリのコミットの完全なハッシュに解決する（`git cat-file --batch-check` を1回動かす）。
/// 解決しなかった候補は含まない。
pub fn resolve(root: &Path, texts: &[&str]) -> HashMap<String, String> {
    let mut unique: Vec<&str> = texts.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.is_empty() {
        return HashMap::new();
    }
    let Ok(mut child) = Command::new("git")
        .args(["cat-file", "--batch-check"])
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return HashMap::new();
    };
    let input: String = unique.iter().map(|t| format!("{t}^{{commit}}\n")).collect();
    let stdin = child.stdin.take();
    let output = std::thread::scope(|scope| {
        scope.spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(input.as_bytes());
            }
        });
        child.wait_with_output()
    });
    let Ok(output) = output else {
        return HashMap::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .zip(&unique)
        .filter_map(|(line, text)| {
            let mut fields = line.split(' ');
            let (full, kind) = (fields.next()?, fields.next()?);
            (kind == "commit").then(|| ((*text).to_owned(), full.to_owned()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(content: &str) -> Vec<&str> {
        candidates(content).into_iter().map(|c| c.text).collect()
    }

    const FULL: &str = "9317dab4c2f0a1b2c3d4e5f60718293a4b5c6d7e";

    #[test]
    fn adr0017_detects_7_to_40_lowercase_hex() {
        assert_eq!(found("9317dab"), ["9317dab"]);
        assert_eq!(found("9317dab4c2"), ["9317dab4c2"]);
        assert_eq!(found(FULL), [FULL]);
        assert_eq!(FULL.len(), 40);
    }

    #[test]
    fn adr0017_detects_in_prose_with_positions() {
        let c = candidates("コミット 9317dab で");
        assert_eq!(c.len(), 1);
        assert_eq!(
            (c[0].line, c[0].start, c[0].end, c[0].text),
            (1, "コミット ".len(), "コミット 9317dab".len(), "9317dab")
        );
        assert_eq!(found("（9317dab）"), ["9317dab"]);
        assert_eq!(found("9317dab、de440cd"), ["9317dab", "de440cd"]);
        assert_eq!(candidates("a\n\nx 9317dab")[0].line, 3);
    }

    #[test]
    fn adr0017_rejects_non_candidates() {
        let long = "a".repeat(41);
        for text in [
            "931dab",
            long.as_str(),
            "9317DAB",
            "v0.8.3",
            "a-9317dab",
            "9317dab-x",
            "src/9317dab",
            "9317dab.md",
            "#9317dab",
            "x@9317dab",
            "x9317dab",
            "9317dabx",
            "123e4567-e89b-12d3-a456-426614174000",
        ] {
            assert_eq!(found(text), Vec::<&str>::new(), "{text}");
        }
    }

    #[test]
    fn adr0017_skips_excluded_regions() {
        for text in [
            "```\n9317dab\n```\n",
            "~~~\n9317dab\n~~~\n",
            "`9317dab`",
            "``a 9317dab``",
            "[9317dab](x)",
            "[x](https://github.com/o/r/commit/9317dab)",
            "<https://x/9317dab>",
            "https://x/commit/9317dab",
            "[1]: https://x/9317dab",
            "[1]: 9317dab",
            "![9317dab](x.png)",
        ] {
            assert_eq!(found(text), Vec::<&str>::new(), "{text}");
        }
        assert_eq!(found("`x` 9317dab [y](z) de440cd"), ["9317dab", "de440cd"]);
        assert_eq!(found("<https://x/y> 9317dab"), ["9317dab"]);
        assert_eq!(found("https://x/y 9317dab"), ["9317dab"]);
    }

    fn resolved() -> HashMap<String, String> {
        HashMap::from([("9317dab".to_owned(), FULL.to_owned())])
    }

    #[test]
    fn adr0017_replaces_resolved_with_full_hash_link() {
        let (out, hits) = link("コミット 9317dab で\n", "o/r", &resolved());
        assert_eq!(
            out,
            format!("コミット [9317dab](https://github.com/o/r/commit/{FULL}) で\n")
        );
        assert_eq!(
            hits,
            [Hit {
                line: 1,
                text: "9317dab".to_owned()
            }]
        );
    }

    #[test]
    fn adr0017_replaces_every_occurrence_in_a_line() {
        let (out, hits) = link("9317dab と 9317dab\n", "o/r", &resolved());
        let l = format!("[9317dab](https://github.com/o/r/commit/{FULL})");
        assert_eq!(out, format!("{l} と {l}\n"));
        assert_eq!(hits.len(), 2);
    }

    #[test]
    fn adr0017_keeps_unresolved_candidates() {
        let (out, hits) = link("abcdef1 と 9317dab\n", "o/r", &resolved());
        assert!(out.starts_with("abcdef1 と [9317dab]("));
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn adr0017_keeps_crlf() {
        let (out, _) = link("a 9317dab\r\nb\r\n", "o/r", &resolved());
        assert!(out.ends_with(")\r\nb\r\n"));
    }

    #[test]
    fn adr0017_replaces_after_adr_references_in_the_same_line() {
        let (adr_fixed, _) =
            crate::links::scan("ADR 0001 と 9317dab\n", None, |n| Some(format!("{n}.md")));
        let (out, hits) = link(&adr_fixed, "o/r", &resolved());
        assert!(out.starts_with("[ADR 0001](0001.md) と [9317dab]("));
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn adr0017_parses_the_five_remote_forms() {
        for url in [
            "git@github.com:o/r.git",
            "git@github.com:o/r",
            "ssh://git@github.com/o/r.git",
            "https://github.com/o/r.git",
            "https://github.com/o/r",
        ] {
            assert_eq!(remote_repo(url).as_deref(), Some("o/r"), "{url}");
        }
        assert_eq!(
            remote_repo("https://github.com/o/r.git\n").as_deref(),
            Some("o/r")
        );
    }

    #[test]
    fn adr0017_rejects_other_remotes() {
        for url in [
            "https://gitlab.com/o/r.git",
            "git@example.com:o/r.git",
            "",
            "https://github.com/o",
            "https://github.com/o/r/x",
        ] {
            assert_eq!(remote_repo(url), None, "{url}");
        }
    }
}
