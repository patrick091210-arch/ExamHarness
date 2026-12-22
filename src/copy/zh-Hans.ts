/** zh-Hans UI copy. Question stems, choices, and answers stay in English (D1). */

export const glossary = {
  importReview: "导入与核对",
  questionBank: "题库",
  examStudio: "组卷",
  examHistory: "历史试卷",
  importExam: "导入试卷…",
  approve: "通过并入库",
  approved: "已入库",
  compilePreview: "生成预览",
  mcq: "选择题",
  frq: "简答题",
  stimulusGroup: "共享材料题组",
  needsReview: "待核对",
  running: "处理中",
  failed: "未完成",
  queued: "排队中",
  draft: "草稿",
  archived: "已删除",
} as const;

export const copy = {
  workspaces: "工作区",
  hideSidebar: "隐藏侧栏",
  showSidebar: "显示侧栏",
  hideInspector: "隐藏详情",
  showInspector: "显示详情",
  searchImports: "搜索已导入的文件",
  searchQuestions: "描述你要找的题…",
  search: "搜索",
  desktopOnly: "请在 APForge 应用中打开，才能导入和保存。",
  importEmpty: "把试卷拖到这里，或点“选择文件”。支持 PDF、扫描图片（JPG、PNG）和 LaTeX。",
  chooseFile: "选择文件…",
  importQueue: "导入队列",
  selectQuestion: "选择一道题开始核对。",
  editHint: "在这里修改题目内容和信息。",
  preview: "识别结果",
  editor: "题目编辑",
  inspector: "详情",
  item: "本题",
  stimulus: "共享材料",
  missingImage: "图片缺失",
  lowResImage: "图片偏模糊",
  image: "配图",
  noFigures: "本题没有配图。",
  saveEdits: "保存修改",
  saved: "已保存",
  stem: "题干",
  choice: "选项",
  answer: "答案",
  scoringNotes: "评分要点",
  subject: "科目",
  kind: "题型",
  unit: "单元",
  tags: "考点标签",
  difficulty: "难度",
  sourceYear: "来源年份",
  altText: "配图文字说明",
  helpTitle: "APForge 帮助",
  helpBody: "导入一份试卷，核对后入库，再组卷并生成预览。",
  done: "完成",
  settingsTitle: "APForge 设置",
  settingsUnavailable: "请在 APForge 应用中打开设置。",
  paneStatus: "连接状态",
  paneServices: "模型与识别服务",
  paneStorage: "排版与存储",
  paneAdvanced: "高级选项",
  recheck: "重新检测",
  recheckAll: "全部检测",
  usage: "使用方式",
  usageLive: "我的服务",
  usageMock: "示例题（无需联网）",
  liveNeedsKeys: "要识别你自己的试卷，需要先连接文档识别服务和 AI 模型。",
  goConnect: "去连接",
  mineru: "文档识别",
  mineruCloud: "MinerU 云端",
  mineruCustom: "本机或自建",
  llm: "AI 模型",
  embedding: "智能搜题",
  keySaved: "已安全保存在“钥匙串”",
  keyMissing: "尚未填写",
  setKey: "填写密钥…",
  removeKey: "移除",
  saveKey: "保存密钥",
  pasteKey: "请先粘贴密钥。",
  preset: "服务",
  presetLmStudio: "LM Studio（本机）",
  presetOllama: "Ollama（本机）",
  presetOpenAI: "OpenAI",
  presetCustom: "自定义",
  modelName: "模型名称",
  defaultSubject: "默认科目",
  libraryFolder: "题库存放位置",
  revealFinder: "在访达中显示",
  typesetReady: "高精度排版已就绪",
  typesetMissing: "高精度排版组件缺失，请重新安装 APForge",
  advancedEndpoints: "服务地址",
  advancedSearch: "智能搜题参数",
  advancedTypeset: "排版",
  searchSmart: "智能（推荐）",
  searchKeyword: "仅关键词",
  engineAuto: "自动（推荐）",
  engineTectonic: "内置排版",
  engineXe: "系统 XeLaTeX",
  enginePdf: "系统 pdflatex",
  engineMissing: "未安装",
  timeout: "单次排版最长时间（秒）",
  embedMock: "内置示例",
  embedOpenAI: "OpenAI 云端",
  embedBge: "本机 Ollama（bge-m3）",
  embedNomic: "本机 Ollama（nomic）",
  bankEmpty: "题库还是空的。导入一份试卷，核对后就会出现在这里。",
  goImport: "导入试卷",
  searching: "正在搜索…",
  noMatch: "没有找到符合条件的题目。",
  figure: "配图",
  stemCol: "题干",
  filters: "筛选",
  allSubjects: "全部科目",
  allKinds: "全部题型",
  allUnits: "全部单元",
  any: "不限",
  hasImage: "有配图",
  noImage: "无配图",
  anyDifficulty: "不限难度",
  clearFilters: "清除全部",
  similar: "相似题目",
  noSimilar: "题库里暂时没有相似的题。",
  addToExam: "加入试卷",
  edit: "编辑",
  noAnswer: "尚未填写答案。",
  noExplanation: "尚未填写解析。",
  request: "组卷要求",
  naturalLanguage: "用一句话描述你想要的试卷",
  units: "单元",
  mcqCount: "选择题",
  frqCount: "简答题",
  minutes: "考试时长",
  includeFigures: "包含带图的题",
  excludeRecent: "不用最近两年的真题",
  compose: "生成试卷",
  loadMock: "载入示例题库",
  loadingMock: "正在载入示例题…",
  studioEmpty: "从题库添加题目，然后生成预览。",
  previewEmpty: "点“生成预览”查看排好版的试卷。",
  moveUp: "上移",
  moveDown: "下移",
  replaceSimilar: "换一道类似题",
  replaceHarder: "换一道更难的",
  remove: "移出试卷",
  addFromBank: "从题库添加…",
  student: "学生卷",
  teacher: "解析卷",
  exportPdf: "导出…",
  examInfo: "试卷信息",
  coverage: "考点覆盖",
  qa: "排版前检查",
  passed: "通过",
  needsFix: "需要处理",
  typesetDone: "排版完成",
  typesetFailed: "排版未完成",
  historyEmpty: "生成过的试卷会出现在这里。",
  newExam: "新建试卷",
  historyNoMatch: "没有符合搜索的试卷。",
  titleCol: "标题",
  compiledCol: "生成时间",
  statusCol: "状态",
  ready: "可导出",
  notCompiled: "尚未生成",
  openInStudio: "在组卷中打开",
  historyPreview: "试卷预览",
  untitled: "未命名试卷",
  welcome: "欢迎使用 APForge",
  welcomeBody: "把 AP 真题变成你自己的题库，一键组出可打印的试卷。所有题目都保存在这台 Mac 上。",
  checkConnection: "检测连接",
  useSample: "先用示例题体验",
  continue: "下一步",
  back: "上一步",
  start: "开始使用",
  setupLater: "稍后设置",
} as const;

export function subjectLabel(code: string, fallback: string): string {
  const map: Record<string, string> = {
    CALC_AB: "AP 微积分 AB",
    CALC_BC: "AP 微积分 BC",
    PHYSICS_C_MECH: "AP 物理 C：力学",
    PHYSICS_C_EM: "AP 物理 C：电磁学",
    PHYSICS_1: "AP 物理 1",
    CHEM: "AP 化学",
    BIO: "AP 生物",
    US_HISTORY: "AP 美国历史",
    ENG_LANG: "AP 英语语言",
    STATS: "AP 统计学",
  };
  if (map[code]) return map[code];
  if (fallback === "AP Calculus BC") return "AP 微积分 BC";
  if (fallback === "AP Calculus AB") return "AP 微积分 AB";
  return fallback;
}

export function inspectorNote(note: string): string {
  if (note === "Selected from the local bank.") return "题目选自本地题库。";
  if (note === "Added from the bank.") return "从题库加入。";
  if (note === "Matches the unit and difficulty.") return "符合单元和难度要求。";
  if (note === "At least one selected item keeps its figure.") return "至少保留了一道带图的题。";
  const excluded = note.match(/^Items from (\d+) or later were excluded\.$/);
  if (excluded) return `已排除 ${excluded[1]} 年及以后的题目。`;
  return note;
}

export function friendlyImportError(text: string): string {
  const lower = text.toLowerCase();
  if (text === "deleted") return "这次导入已删除。";
  if (text.includes("没有运行") || text.includes("没有完成") || text.includes("已取消")) return text;
  if (
    lower.includes("error sending request") ||
    lower.includes("connection refused") ||
    lower.includes("dns error")
  ) {
    if (
      lower.includes(":1234") ||
      lower.includes("chat/completions") ||
      lower.includes("/v1/models") ||
      lower.includes("/v1/embeddings")
    ) {
      return "LM Studio 没有运行。打开 LM Studio 并加载模型后再试。";
    }
    if (lower.includes(":11434") || lower.includes("ollama")) {
      return "Ollama 没有运行。打开 Ollama 应用后再试。";
    }
    if (lower.includes("file-urls") || lower.includes("extract-results") || lower.includes("mineru") || lower.includes("/api/v4/")) {
      return "文档识别服务没有运行。请确认识别服务已启动、地址正确。";
    }
    if (lower.includes("127.0.0.1") || lower.includes("localhost")) {
      return "本机服务没有运行。请确认本机服务已启动、地址正确。";
    }
    return "联网服务没有运行。请确认服务已启动、地址正确。";
  }
  return text.replace(/^Error:\s*/, "");
}

export function engineLabel(engine: string): string {
  if (engine === "tectonic") return "内置排版";
  if (engine === "xelatex") return "系统 XeLaTeX";
  if (engine === "pdflatex") return "系统 pdflatex";
  return engine;
}

export function statusLabel(status: string): string {
  if (status === "needs_review") return glossary.needsReview;
  if (status === "approved" || status === "done") return glossary.approved;
  if (status === "failed") return glossary.failed;
  if (status === "running") return glossary.running;
  if (status === "queued") return glossary.queued;
  if (status === "draft") return glossary.draft;
  if (status === "archived") return glossary.archived;
  if (status === "compiled") return copy.ready;
  if (status === "exported") return "已导出";
  return status.replace(/_/g, " ");
}

export function kindLabel(kind: string): string {
  if (kind === "mcq") return glossary.mcq;
  if (kind === "frq") return glossary.frq;
  return kind;
}

export type ServicePreset = "lmstudio" | "ollama" | "openai" | "custom";

export const PRESETS: Record<
  Exclude<ServicePreset, "custom">,
  { endpoint: string; model: string; embedModel: string }
> = {
  lmstudio: { endpoint: "http://127.0.0.1:1234", model: "local-model", embedModel: "text-embedding-3-small" },
  ollama: { endpoint: "http://127.0.0.1:11434", model: "qwen2.5", embedModel: "bge-m3" },
  openai: { endpoint: "https://api.openai.com", model: "gpt-4o-mini", embedModel: "text-embedding-3-small" },
};

export function detectPreset(endpoint: string): ServicePreset {
  const value = endpoint.replace(/\/$/, "");
  if (value.includes("127.0.0.1:1234") || value.includes("localhost:1234")) return "lmstudio";
  if (value.includes("127.0.0.1:11434") || value.includes("localhost:11434")) return "ollama";
  if (value.includes("api.openai.com")) return "openai";
  return "custom";
}
