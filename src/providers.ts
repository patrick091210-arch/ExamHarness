export type ProviderCategory = "local" | "cloud" | "custom";

export type ProviderPreset = {
  id: string;
  name: string;
  badge: string;
  category: ProviderCategory;
  description: string;
  endpoint: string;
  defaultLlmModel: string;
  defaultEmbedModel: string;
  requiresKey: boolean;
  keyHint: string;
};

export const PROVIDER_PRESETS: ProviderPreset[] = [
  {
    id: "lmstudio",
    name: "LM Studio（本机）",
    badge: "本机免费",
    category: "local",
    description: "数据不出电脑，启动 LM Studio 本地服务器即可自动读取已加载模型（支持 Qwen3-Embedding 等）。",
    endpoint: "http://127.0.0.1:1234/v1",
    defaultLlmModel: "local-model",
    defaultEmbedModel: "text-embedding-qwen3-embedding-4b",
    requiresKey: false,
    keyHint: "本机服务无需密钥（如设置了本地 Token 可选填）",
  },
  {
    id: "ollama",
    name: "Ollama（本机）",
    badge: "本机免费",
    category: "local",
    description: "轻量级本机大模型运行器，支持 Qwen、Llama 以及 bge-m3 / nomic-embed-text 向量模型。",
    endpoint: "http://127.0.0.1:11434/v1",
    defaultLlmModel: "qwen2.5",
    defaultEmbedModel: "bge-m3",
    requiresKey: false,
    keyHint: "本机服务无需密钥",
  },
  {
    id: "deepseek",
    name: "DeepSeek 深度求索",
    badge: "国内直连",
    category: "cloud",
    description: "性价比高、中文与数学推理能力强，适合拆题与组卷。",
    endpoint: "https://api.deepseek.com/v1",
    defaultLlmModel: "deepseek-chat",
    defaultEmbedModel: "mock-embed",
    requiresKey: true,
    keyHint: "在 platform.deepseek.com 创建以 sk- 开头的 API Key",
  },
  {
    id: "siliconflow",
    name: "SiliconFlow 硅基流动",
    badge: "国内直连",
    category: "cloud",
    description: "同时提供对话模型与 BAAI/bge-m3 等高质量中文/英文向量模型，一站配齐。",
    endpoint: "https://api.siliconflow.cn/v1",
    defaultLlmModel: "Qwen/Qwen2.5-72B-Instruct",
    defaultEmbedModel: "BAAI/bge-m3",
    requiresKey: true,
    keyHint: "在 cloud.siliconflow.cn 控制台获取 API Key",
  },
  {
    id: "dashscope",
    name: "阿里云百炼（通义千问）",
    badge: "国内直连",
    category: "cloud",
    description: "OpenAI 兼容接口，支持 qwen-plus / qwen-max 与 text-embedding-v3。",
    endpoint: "https://dashscope.aliyuncs.com/compatible-mode/v1",
    defaultLlmModel: "qwen-plus",
    defaultEmbedModel: "text-embedding-v3",
    requiresKey: true,
    keyHint: "在阿里云百炼控制台获取 DashScope API Key",
  },
  {
    id: "zhipu",
    name: "智谱清言 BigModel",
    badge: "国内直连",
    category: "cloud",
    description: "OpenAI 兼容接口，支持 glm-4-flash / glm-4-plus 与 embedding-3。",
    endpoint: "https://open.bigmodel.cn/api/paas/v4",
    defaultLlmModel: "glm-4-flash",
    defaultEmbedModel: "embedding-3",
    requiresKey: true,
    keyHint: "在 open.bigmodel.cn 控制台获取 API Key",
  },
  {
    id: "openai",
    name: "OpenAI 官方",
    badge: "国际云端",
    category: "cloud",
    description: "原生支持结构化 JSON Schema 拆题与 text-embedding-3-small/large。",
    endpoint: "https://api.openai.com/v1",
    defaultLlmModel: "gpt-4o-mini",
    defaultEmbedModel: "text-embedding-3-small",
    requiresKey: true,
    keyHint: "在 platform.openai.com 创建以 sk- 开头的 API Key",
  },
  {
    id: "openrouter",
    name: "OpenRouter 聚合平台",
    badge: "多模型聚合",
    category: "cloud",
    description: "一个密钥调用 Claude、GPT、Gemini、DeepSeek 等主流模型。",
    endpoint: "https://openrouter.ai/api/v1",
    defaultLlmModel: "openai/gpt-4o-mini",
    defaultEmbedModel: "openai/text-embedding-3-small",
    requiresKey: true,
    keyHint: "在 openrouter.ai/keys 获取 API Key",
  },
  {
    id: "gemini",
    name: "Google Gemini（兼容接口）",
    badge: "国际云端",
    category: "cloud",
    description: "通过 Google 官方 OpenAI 兼容端点调用 Gemini 2.5 系列模型。",
    endpoint: "https://generativelanguage.googleapis.com/v1beta/openai",
    defaultLlmModel: "gemini-2.5-flash",
    defaultEmbedModel: "text-embedding-004",
    requiresKey: true,
    keyHint: "在 Google AI Studio 获取 Gemini API Key",
  },
  {
    id: "custom",
    name: "自定义 OpenAI 兼容接口",
    badge: "完全自由",
    category: "custom",
    description: "自由填写任意中转站、OneAPI、vLLM、LiteLLM 或校园/企业内部网关地址与模型名称。",
    endpoint: "",
    defaultLlmModel: "",
    defaultEmbedModel: "",
    requiresKey: true,
    keyHint: "按您的服务商要求填写（本地或内网免密网关可留空）",
  },
];

export const COMMON_EMBED_MODELS: { id: string; label: string; note: string }[] = [
  { id: "mock-embed", label: "内置离线索引（mock-embed）", note: "384 维 · 无需联网、永不报错" },
  { id: "text-embedding-qwen3-embedding-4b", label: "Qwen3-Embedding-4B（LM Studio）", note: "2560 维 · 本机高精度中英双语" },
  { id: "bge-m3", label: "bge-m3（Ollama / 通用）", note: "1024 维 · 开源多语种推荐" },
  { id: "BAAI/bge-m3", label: "BAAI/bge-m3（硅基流动等）", note: "1024 维 · 云端多语种" },
  { id: "nomic-embed-text", label: "nomic-embed-text（Ollama）", note: "768 维 · 轻量快速" },
  { id: "text-embedding-3-small", label: "text-embedding-3-small（OpenAI）", note: "1536 维 · OpenAI 默认" },
  { id: "text-embedding-3-large", label: "text-embedding-3-large（OpenAI）", note: "3072 维 · 更高精度" },
  { id: "text-embedding-v3", label: "text-embedding-v3（阿里云百炼）", note: "自动探测维度" },
];

export function detectProviderPreset(endpoint: string): ProviderPreset {
  const lower = endpoint.trim().toLowerCase().replace(/\/+$/, "");
  if (lower.includes("127.0.0.1:1234") || lower.includes("localhost:1234")) {
    return PROVIDER_PRESETS.find((p) => p.id === "lmstudio")!;
  }
  if (lower.includes("127.0.0.1:11434") || lower.includes("localhost:11434")) {
    return PROVIDER_PRESETS.find((p) => p.id === "ollama")!;
  }
  if (lower.includes("api.deepseek.com")) {
    return PROVIDER_PRESETS.find((p) => p.id === "deepseek")!;
  }
  if (lower.includes("siliconflow.cn")) {
    return PROVIDER_PRESETS.find((p) => p.id === "siliconflow")!;
  }
  if (lower.includes("dashscope.aliyuncs.com")) {
    return PROVIDER_PRESETS.find((p) => p.id === "dashscope")!;
  }
  if (lower.includes("open.bigmodel.cn")) {
    return PROVIDER_PRESETS.find((p) => p.id === "zhipu")!;
  }
  if (lower.includes("api.openai.com")) {
    return PROVIDER_PRESETS.find((p) => p.id === "openai")!;
  }
  if (lower.includes("openrouter.ai")) {
    return PROVIDER_PRESETS.find((p) => p.id === "openrouter")!;
  }
  if (lower.includes("generativelanguage.googleapis.com")) {
    return PROVIDER_PRESETS.find((p) => p.id === "gemini")!;
  }
  return PROVIDER_PRESETS.find((p) => p.id === "custom")!;
}

export function isLocalUrl(url: string): boolean {
  const lower = url.trim().toLowerCase();
  return (
    lower.includes("127.0.0.1") ||
    lower.includes("localhost") ||
    lower.includes("[::1]") ||
    lower.includes("0.0.0.0") ||
    lower.includes(":11434") ||
    lower.includes(":1234")
  );
}
