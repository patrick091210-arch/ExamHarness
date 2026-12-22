use super::QuestionSplitter;
use crate::error::{AppError, AppResult};
use crate::http::{blocking_client, chat_completions_url, is_local_endpoint, read_json, require_endpoint};
use crate::models::{ParsedDocument, SplitDocument};
use serde_json::{json, Value};
use std::time::Duration;

pub struct LiveSplitter {
    pub endpoint: String,
    pub model: String,
    pub api_key: String,
}

impl QuestionSplitter for LiveSplitter {
    fn split(&self, document: &ParsedDocument) -> AppResult<SplitDocument> {
        self.split_with(document, &mut |_, _, _| {}, &|| false)
    }

    fn split_with(
        &self,
        document: &ParsedDocument,
        on_chunk: &mut dyn FnMut(u32, u32, u32),
        cancel: &dyn Fn() -> bool,
    ) -> AppResult<SplitDocument> {
        if self.api_key.trim().is_empty() && !is_local_endpoint(&self.endpoint) {
            return Err(AppError::msg(
                "Add an LLM API key in Settings › Accounts, or switch to Mock mode.",
            ));
        }
        // D7: 4-page chunks overlapping 1 page. A document with no page index
        // is one chunk.
        let pages = super::chunk::total_pages(document);
        let windows = super::chunk::page_windows(pages);
        let total = windows.len() as u32;
        let mut parts = Vec::new();
        let mut found = 0u32;
        for (i, (start, end)) in windows.iter().enumerate() {
            if cancel() {
                return Err(AppError::Cancelled);
            }
            let piece = if total == 1 {
                document.clone()
            } else {
                super::chunk::slice_pages(document, *start, *end)
            };
            on_chunk(i as u32, total, found);
            let part = self.split_one(&piece)?;
            found += part.questions.len() as u32;
            parts.push(part);
            on_chunk(i as u32 + 1, total, found);
        }
        let merged = super::chunk::merge_chunks(parts);
        if merged.questions.is_empty() {
            return Err(AppError::msg(
                "The LLM found no questions in this document. Review the Markdown extract.",
            ));
        }
        Ok(merged)
    }
}

impl LiveSplitter {
    fn split_one(&self, document: &ParsedDocument) -> AppResult<SplitDocument> {
        let endpoint = require_endpoint(&self.endpoint, "LLM")?;
        let client = blocking_client(Duration::from_secs(120))?;
        let url = chat_completions_url(&endpoint);
        let schema = split_schema();
        let body = json!({
            "model": self.model,
            "response_format": {
                "type": "json_schema",
                "json_schema": {
                    "name": "ap_question_split",
                    "strict": true,
                    "schema": schema
                }
            },
            "messages": [
                {
                    "role": "system",
                    "content": "Split an AP exam source into atomic questions. Keep shared passages, tables, and figures together with stimulus_id. Leave stimulus title null unless the source has a real heading (never write 'Stimulus'). Do NOT include the original question number (such as '88. ') at the start of stem. Use $...$ and $$...$$ LaTeX delimiters for math. Preserve Markdown tables with real newlines between rows—never collapse a table onto a single line. MCQ choices use keys A-E. Do not invent questions that are not in the source."
                },
                {
                    "role": "user",
                    "content": format!(
                        "Markdown:\n{}\n\nContent JSON:\n{}",
                        document.markdown,
                        document.content_json
                    )
                }
            ]
        });
        let mut req = client.post(url).json(&body);
        if !self.api_key.trim().is_empty() {
            req = req.bearer_auth(self.api_key.trim());
        }
        let response: Value = read_json(req.send()?)?;
        let content = response["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| AppError::msg("The LLM returned no structured question list."))?;
        serde_json::from_str(content).map_err(|e| {
            AppError::msg(format!(
                "The LLM output was not valid question JSON. {e}"
            ))
        })
    }
}

fn split_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["stimuli", "questions"],
        "properties": {
            "stimuli": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["stimulus_id", "title", "body_md"],
                    "properties": {
                        "stimulus_id": { "type": "string" },
                        "title": { "type": ["string", "null"] },
                        "body_md": { "type": "string" }
                    }
                }
            },
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["stimulus_id", "subject", "kind", "unit", "ced_tags", "stem", "choices", "answer", "scoring_notes", "difficulty", "source_year"],
                    "properties": {
                        "stimulus_id": { "type": ["string", "null"] },
                        "subject": { "type": "string" },
                        "kind": { "type": "string", "enum": ["mcq", "frq"] },
                        "unit": { "type": ["string", "null"] },
                        "ced_tags": { "type": "array", "items": { "type": "string" } },
                        "stem": { "type": "string" },
                        "choices": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["key", "text_md"],
                                "properties": {
                                    "key": { "type": "string" },
                                    "text_md": { "type": "string" }
                                }
                            }
                        },
                        "answer": { "type": ["string", "null"] },
                        "scoring_notes": { "type": ["string", "null"] },
                        "difficulty": { "type": ["integer", "null"] },
                        "source_year": { "type": ["integer", "null"] }
                    }
                }
            }
        }
    })
}
