import assert from "node:assert/strict";
import { describe, it } from "node:test";
import {
  COMMON_EMBED_MODELS,
  PROVIDER_PRESETS,
  detectProviderPreset,
  isLocalUrl,
} from "../src/providers.ts";
import { friendlyImportError, statusLabel, subjectLabel } from "../src/copy/zh-Hans.ts";

describe("provider presets and endpoint detection", () => {
  it("recognizes local and cloud provider presets from arbitrary URL variants", () => {
    assert.equal(detectProviderPreset("http://127.0.0.1:1234/v1/").id, "lmstudio");
    assert.equal(detectProviderPreset("http://localhost:11434").id, "ollama");
    assert.equal(detectProviderPreset("https://api.deepseek.com/v1").id, "deepseek");
    assert.equal(detectProviderPreset("https://api.siliconflow.cn/v1").id, "siliconflow");
    assert.equal(
      detectProviderPreset("https://dashscope.aliyuncs.com/compatible-mode/v1").id,
      "dashscope",
    );
    assert.equal(detectProviderPreset("https://open.bigmodel.cn/api/paas/v4").id, "zhipu");
    assert.equal(detectProviderPreset("https://api.openai.com/v1").id, "openai");
    assert.equal(detectProviderPreset("https://openrouter.ai/api/v1").id, "openrouter");
    assert.equal(
      detectProviderPreset("https://generativelanguage.googleapis.com/v1beta/openai").id,
      "gemini",
    );
    assert.equal(detectProviderPreset("https://my-gateway.internal/v1").id, "custom");
  });

  it("distinguishes local and remote URLs", () => {
    assert.equal(isLocalUrl("http://127.0.0.1:1234/v1"), true);
    assert.equal(isLocalUrl("http://localhost:11434"), true);
    assert.equal(isLocalUrl("http://[::1]:8000"), true);
    assert.equal(isLocalUrl("https://api.openai.com/v1"), false);
    assert.equal(isLocalUrl("https://api.deepseek.com/v1"), false);
  });

  it("includes LM Studio Qwen3 embedding and custom preset options", () => {
    assert.ok(PROVIDER_PRESETS.some((p) => p.id === "custom"));
    assert.ok(PROVIDER_PRESETS.length >= 10);
    assert.ok(COMMON_EMBED_MODELS.some((m) => m.id.includes("qwen3-embedding-4b")));
  });
});

describe("zh-Hans localization helpers", () => {
  it("translates all 10 seeded AP subjects", () => {
    const codes = [
      "CALC_AB",
      "CALC_BC",
      "PHYSICS_C_MECH",
      "PHYSICS_C_EM",
      "PHYSICS_1",
      "CHEM",
      "BIO",
      "US_HISTORY",
      "ENG_LANG",
      "STATS",
    ];
    for (const code of codes) {
      const label = subjectLabel(code, code);
      assert.notEqual(label, code, `expected translation for ${code}`);
      assert.ok(label.startsWith("AP "), `expected AP prefix for ${label}`);
    }
  });

  it("formats friendly import errors and statuses", () => {
    assert.match(
      friendlyImportError("error sending request for url http://127.0.0.1:1234/v1/models"),
      /LM Studio/,
    );
    assert.match(
      friendlyImportError("connection refused http://127.0.0.1:11434/api/tags"),
      /Ollama/,
    );
    assert.equal(statusLabel("compiled"), "可导出");
    assert.equal(statusLabel("exported"), "已导出");
  });
});
