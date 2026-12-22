use super::{EmbeddingProvider, MinerUParser, QuestionSplitter};
use crate::adapters::embed::l2_normalize;
use crate::error::{AppError, AppResult};
use crate::models::*;
use std::fs;
use std::path::{Path, PathBuf};

pub struct MockMinerU {
    pub fixture_dir: PathBuf,
}

impl MockMinerU {
    pub fn new() -> Self {
        Self {
            fixture_dir: fixture_dir(),
        }
    }
}

impl MinerUParser for MockMinerU {
    fn parse_file(&self, source: &Path, work_dir: &Path) -> AppResult<ParsedDocument> {
        if !source.exists() {
            return Err(AppError::msg(
                "This file could not be opened. Choose a PDF, LaTeX file, or image set.",
            ));
        }
        if !self.fixture_dir.join("full.md").is_file() {
            return Err(AppError::msg(
                "The mock Calculus BC fixture is missing from this install. Reinstall APForge.",
            ));
        }
        fs::create_dir_all(work_dir.join("images"))?;
        copy_dir(&self.fixture_dir, work_dir)?;
        let markdown = fs::read_to_string(work_dir.join("full.md"))?;
        let content_json = serde_json::from_str(&fs::read_to_string(work_dir.join("content_list.json"))?)?;
        Ok(ParsedDocument {
            markdown,
            content_json,
            extract_dir: work_dir.to_string_lossy().to_string(),
        })
    }
}

pub struct MockSplitter;

impl QuestionSplitter for MockSplitter {
    fn split(&self, _document: &ParsedDocument) -> AppResult<SplitDocument> {
        Ok(SplitDocument {
            stimuli: vec![SplitStimulus {
                stimulus_id: "stim-velocity".into(),
                title: Some("Particle velocity graph".into()),
                body_md: "A particle moves along the x-axis so that its velocity at time $t \\geq 0$ is given by a differentiable function $v$. The graph of $v$ is shown below.\n\n![Velocity versus time for the particle](images/velocity.png)\n\nUse the graph for Questions 1 and 2.".into(),
            }],
            questions: vec![
                SplitQuestion {
                    stimulus_id: Some("stim-velocity".into()),
                    subject: "CALC_BC".into(),
                    kind: "mcq".into(),
                    unit: Some("3".into()),
                    ced_tags: vec!["CHA-4.C".into(), "FUN-3.A".into()],
                    stem: "The acceleration of the particle at $t = 2$ is".into(),
                    choices: vec![
                        choice("A", "negative and the speed is increasing"),
                        choice("B", "negative and the speed is decreasing"),
                        choice("C", "positive and the speed is increasing"),
                        choice("D", "positive and the speed is decreasing"),
                        choice("E", "zero"),
                    ],
                    answer: Some("B".into()),
                    scoring_notes: Some("1 point for the keyed choice.".into()),
                    difficulty: Some(3),
                    source_year: Some(2019),
                },
                SplitQuestion {
                    stimulus_id: Some("stim-velocity".into()),
                    subject: "CALC_BC".into(),
                    kind: "mcq".into(),
                    unit: Some("3".into()),
                    ced_tags: vec!["CHA-4.A".into()],
                    stem: "Which of the following is the best interpretation of $\\int_0^4 v(t)\\,dt$?".into(),
                    choices: vec![
                        choice("A", "The speed of the particle at $t = 4$"),
                        choice("B", "The acceleration of the particle at $t = 4$"),
                        choice("C", "The displacement of the particle from $t = 0$ to $t = 4$"),
                        choice("D", "The total distance traveled from $t = 0$ to $t = 4$"),
                        choice("E", "The average velocity of the particle from $t = 0$ to $t = 4$"),
                    ],
                    answer: Some("C".into()),
                    scoring_notes: Some("1 point for the keyed choice.".into()),
                    difficulty: Some(2),
                    source_year: Some(2019),
                },
                SplitQuestion {
                    stimulus_id: None,
                    subject: "CALC_BC".into(),
                    kind: "frq".into(),
                    unit: Some("3".into()),
                    ced_tags: vec!["CHA-3.D".into()],
                    stem: "The figure below is a scanned sketch from an older packet.\n\n![Low-resolution sketch of a slope field](images/lowres.png)\n\nA missing scan is referenced here: ![Missing lab photo](images/missing-lab.png)\n\nWrite a justification of whether the particle is speeding up at $t = 3$.".into(),
                    choices: vec![],
                    answer: Some("Speeding up when $v$ and $a$ have the same sign.".into()),
                    scoring_notes: Some("1 point for slope sign, 1 point for speed conclusion.".into()),
                    difficulty: Some(4),
                    source_year: Some(2018),
                },
                SplitQuestion {
                    stimulus_id: None,
                    subject: "CALC_BC".into(),
                    kind: "mcq".into(),
                    unit: Some("2".into()),
                    ced_tags: vec!["FUN-2.A".into()],
                    stem: "If $f(x) = x^2$, then $f'(3)$ is".into(),
                    choices: vec![
                        choice("A", "$3$"),
                        choice("B", "$6$"),
                        choice("C", "$9$"),
                        choice("D", "$12$"),
                        choice("E", "$18$"),
                    ],
                    answer: Some("B".into()),
                    scoring_notes: Some("1 point for the keyed choice.".into()),
                    difficulty: Some(2),
                    source_year: Some(2017),
                },
                SplitQuestion {
                    stimulus_id: None,
                    subject: "CALC_BC".into(),
                    kind: "mcq".into(),
                    unit: Some("4".into()),
                    ced_tags: vec!["CHA-4.D".into()],
                    stem: "A recent related-rates item: the radius of a circle grows at $2$ cm/s. When the radius is $3$ cm, the area grows at".into(),
                    choices: vec![
                        choice("A", "$6\\pi$"),
                        choice("B", "$9\\pi$"),
                        choice("C", "$12\\pi$"),
                        choice("D", "$18\\pi$"),
                        choice("E", "$36\\pi$"),
                    ],
                    answer: Some("C".into()),
                    scoring_notes: Some("1 point for the keyed choice.".into()),
                    difficulty: Some(4),
                    source_year: Some(2025),
                },
                SplitQuestion {
                    stimulus_id: None,
                    subject: "CALC_BC".into(),
                    kind: "frq".into(),
                    unit: Some("3".into()),
                    ced_tags: vec!["CHA-4.C".into(), "FUN-6.A".into()],
                    stem: "A particle moves along the $x$-axis with velocity $v(t) = t^2 - 4t + 3$ for $t \\geq 0$.\n\n(a) Find the acceleration at $t = 2$.\n\n(b) Find $\\int_0^3 v(t)\\,dt$ and interpret the result.".into(),
                    choices: vec![],
                    answer: Some("(a) $a(2) = 0$. (b) $\\int_0^3 v(t)\\,dt = 0$, so displacement is zero.".into()),
                    scoring_notes: Some("1 point for $a(t)=2t-4$, 1 point for $a(2)=0$, 1 point for the integral value, 1 point for the displacement interpretation.".into()),
                    difficulty: Some(3),
                    source_year: Some(2018),
                },
            ],
        })
    }
}

/// Deterministic bag-of-tokens vectors so mock search works without an API key.
/// Shared tokens land in the same dimensions, so related stems rank together.
pub struct MockEmbedder {
    pub dimensions: usize,
}

impl Default for MockEmbedder {
    fn default() -> Self {
        Self { dimensions: 384 }
    }
}

impl EmbeddingProvider for MockEmbedder {
    fn embed(&self, texts: &[String]) -> AppResult<Vec<Vec<f32>>> {
        Ok(texts.iter().map(|text| mock_vector(text, self.dimensions)).collect())
    }

    fn dimensions(&self) -> usize {
        self.dimensions
    }

    fn model_name(&self) -> &str {
        "mock-embed"
    }
}

pub fn mock_vector(text: &str, dimensions: usize) -> Vec<f32> {
    let mut vector = vec![0.0f32; dimensions.max(1)];
    let tokens = tokenize(text);
    if tokens.is_empty() {
        vector[0] = 1.0;
        return vector;
    }
    for token in &tokens {
        add_feature(&mut vector, token, 1.0);
        let prefix: String = token.chars().take(4).collect();
        if prefix.chars().count() == 4 {
            add_feature(&mut vector, &prefix, 0.35);
        }
    }
    for pair in tokens.windows(2) {
        add_feature(&mut vector, &format!("{} {}", pair[0], pair[1]), 0.6);
    }
    l2_normalize(&mut vector);
    vector
}

fn tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() > 1)
        .map(|t| t.to_string())
        .collect()
}

fn add_feature(vector: &mut [f32], feature: &str, weight: f32) {
    let hash = fnv1a64(feature.as_bytes());
    let idx = (hash as usize) % vector.len();
    let sign = if hash & 1 == 0 { 1.0 } else { -1.0 };
    vector[idx] += sign * weight;
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn choice(key: &str, text: &str) -> SplitChoice {
    SplitChoice {
        key: key.into(),
        text_md: text.into(),
    }
}

/// Resolve the mock Calculus BC fixture directory at runtime.
///
/// The packaged app reads fixtures from the bundle resources. Development and
/// tests use paths relative to the working directory. This must never bake in
/// the compile-time checkout via `CARGO_MANIFEST_DIR`.
pub fn fixture_dir() -> PathBuf {
    fixture_dir_candidates()
        .into_iter()
        .find(|candidate| fixture_ready(candidate))
        .unwrap_or_else(|| PathBuf::from("fixtures/mock"))
}

fn fixture_ready(dir: &Path) -> bool {
    dir.join("full.md").is_file() && dir.join("content_list.json").is_file()
}

fn fixture_dir_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(explicit) = std::env::var("APFORGE_FIXTURES") {
        if !explicit.is_empty() {
            candidates.push(PathBuf::from(explicit));
        }
    }

    // Keep development and test hits relative so the path does not contain the
    // build checkout. Packaged apps fall through to bundle resources.
    candidates.push(PathBuf::from("fixtures/mock"));
    candidates.push(PathBuf::from("src-tauri/fixtures/mock"));

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if let Some(contents) = dir.parent() {
                candidates.push(contents.join("Resources").join("fixtures").join("mock"));
                candidates.push(contents.join("Resources").join("mock"));
            }
            candidates.push(dir.join("fixtures").join("mock"));
            candidates.push(dir.join("resources").join("fixtures").join("mock"));
        }
    }
    candidates
}

fn copy_dir(from: &Path, to: &Path) -> AppResult<()> {
    for entry in walkdir::WalkDir::new(from) {
        let entry = entry.map_err(|e| AppError::msg(e.to_string()))?;
        let rel = entry.path().strip_prefix(from).unwrap();
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&dest)?;
        } else {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese_prefix_does_not_panic() {
        let v = mock_vector("微积分 BC 第 3 单元", 32);
        assert_eq!(v.len(), 32);
    }
}
