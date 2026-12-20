use super::{MinerUParser, QuestionSplitter};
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
            ],
        })
    }
}

fn choice(key: &str, text: &str) -> SplitChoice {
    SplitChoice {
        key: key.into(),
        text_md: text.into(),
    }
}

pub fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/mock")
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
