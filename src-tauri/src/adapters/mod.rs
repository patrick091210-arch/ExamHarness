pub mod llm;
pub mod mineru;
pub mod mock;

use crate::error::AppResult;
use crate::models::{ParsedDocument, SplitDocument};
use std::path::Path;

pub trait MinerUParser: Send + Sync {
    fn parse_file(&self, source: &Path, work_dir: &Path) -> AppResult<ParsedDocument>;
}

pub trait QuestionSplitter: Send + Sync {
    fn split(&self, document: &ParsedDocument) -> AppResult<SplitDocument>;
}
