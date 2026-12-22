use crate::models::{ParsedDocument, SplitDocument, SplitQuestion, SplitStimulus};
use serde_json::Value;

pub const CHUNK_PAGES: u32 = 4;
pub const OVERLAP_PAGES: u32 = 1;

/// Page windows of `CHUNK_PAGES`, each starting `CHUNK_PAGES - OVERLAP_PAGES`
/// after the previous one, so neighbouring chunks share one page.
pub fn page_windows(total_pages: u32) -> Vec<(u32, u32)> {
    if total_pages == 0 {
        return vec![(0, 0)];
    }
    let step = CHUNK_PAGES - OVERLAP_PAGES;
    let mut out = Vec::new();
    let mut start = 0;
    loop {
        let end = (start + CHUNK_PAGES - 1).min(total_pages - 1);
        out.push((start, end));
        if end + 1 >= total_pages {
            break;
        }
        start += step;
    }
    out
}

pub fn total_pages(document: &ParsedDocument) -> u32 {
    document
        .content_json
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.get("page_idx").and_then(|p| p.as_u64()))
                .max()
                .map(|m| m as u32 + 1)
                .unwrap_or(1)
        })
        .unwrap_or(1)
}

/// A document holding only the content items whose page is in `[start, end]`.
/// Markdown is rebuilt from those items so the model sees the same pages.
pub fn slice_pages(document: &ParsedDocument, start: u32, end: u32) -> ParsedDocument {
    let items: Vec<Value> = document
        .content_json
        .as_array()
        .map(|all| {
            all.iter()
                .filter(|v| {
                    v.get("page_idx")
                        .and_then(|p| p.as_u64())
                        .map(|p| (p as u32) >= start && (p as u32) <= end)
                        .unwrap_or(true)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let markdown = if items.is_empty() {
        document.markdown.clone()
    } else {
        items
            .iter()
            .filter_map(|v| {
                if let Some(text) = v.get("text").and_then(|t| t.as_str()) {
                    if !text.trim().is_empty() {
                        return Some(text.to_string());
                    }
                }
                if let Some(img) = v.get("img_path").and_then(|p| p.as_str()) {
                    let caption = v
                        .get("img_caption")
                        .and_then(|c| {
                            c.as_str().map(|s| s.to_string()).or_else(|| {
                                c.as_array().map(|arr| {
                                    arr.iter()
                                        .filter_map(|x| x.as_str())
                                        .collect::<Vec<_>>()
                                        .join(" ")
                                })
                            })
                        })
                        .unwrap_or_default();
                    return Some(format!("![{caption}]({img})"));
                }
                None
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    };
    ParsedDocument {
        markdown,
        content_json: Value::Array(items),
        extract_dir: document.extract_dir.clone(),
    }
}

fn norm(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Merge chunk results. A question whose stem matches one already kept is the
/// same question seen again in the overlapping page, so it is dropped. A
/// stimulus with the same id, or the same body, is one group: questions from
/// the later chunk are pointed at the id kept from the earlier chunk.
pub fn merge_chunks(chunks: Vec<SplitDocument>) -> SplitDocument {
    let mut stimuli: Vec<SplitStimulus> = Vec::new();
    let mut questions: Vec<SplitQuestion> = Vec::new();
    for chunk in chunks {
        let mut remap: Vec<(String, String)> = Vec::new();
        for stim in chunk.stimuli {
            let existing = stimuli.iter().find(|s| {
                s.stimulus_id == stim.stimulus_id || norm(&s.body_md) == norm(&stim.body_md)
            });
            match existing {
                Some(kept) => remap.push((stim.stimulus_id.clone(), kept.stimulus_id.clone())),
                None => stimuli.push(stim),
            }
        }
        for mut q in chunk.questions {
            if let Some(sid) = q.stimulus_id.clone() {
                if let Some((_, kept)) = remap.iter().find(|(from, _)| *from == sid) {
                    q.stimulus_id = Some(kept.clone());
                }
            }
            let duplicate = questions.iter().any(|kept| norm(&kept.stem) == norm(&q.stem));
            if !duplicate {
                questions.push(q);
            }
        }
    }
    SplitDocument { stimuli, questions }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SplitChoice;

    fn q(stem: &str, stim: Option<&str>) -> SplitQuestion {
        SplitQuestion {
            stimulus_id: stim.map(|s| s.to_string()),
            subject: "CALC_BC".into(),
            kind: "mcq".into(),
            unit: None,
            ced_tags: vec![],
            stem: stem.into(),
            choices: vec![SplitChoice { key: "A".into(), text_md: "1".into() }],
            answer: None,
            scoring_notes: None,
            difficulty: None,
            source_year: None,
        }
    }

    #[test]
    fn windows_overlap_one_page() {
        assert_eq!(page_windows(4), vec![(0, 3)]);
        assert_eq!(page_windows(5), vec![(0, 3), (3, 4)]);
        assert_eq!(page_windows(9), vec![(0, 3), (3, 6), (6, 8)]);
    }

    #[test]
    fn merge_joins_a_stimulus_split_across_the_overlap() {
        let first = SplitDocument {
            stimuli: vec![SplitStimulus {
                stimulus_id: "s1".into(),
                title: None,
                body_md: "Use the graph for questions 1 and 2.".into(),
            }],
            questions: vec![q("Question one stem", Some("s1"))],
        };
        // The next chunk saw the same passage but named it differently, and
        // repeated question one because page 4 is in both chunks.
        let second = SplitDocument {
            stimuli: vec![SplitStimulus {
                stimulus_id: "chunk2-s1".into(),
                title: None,
                body_md: "Use the graph for questions 1 and 2.".into(),
            }],
            questions: vec![
                q("Question one stem", Some("chunk2-s1")),
                q("Question two stem", Some("chunk2-s1")),
            ],
        };
        let merged = merge_chunks(vec![first, second]);
        assert_eq!(merged.stimuli.len(), 1);
        assert_eq!(merged.questions.len(), 2);
        assert!(merged.questions.iter().all(|q| q.stimulus_id.as_deref() == Some("s1")));
    }
}
