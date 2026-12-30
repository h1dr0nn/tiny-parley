const special: Record<string, string> = {
  // Claude Code picks the newest model of each family itself
  sonnet: "Claude Sonnet",
  opus: "Claude Opus",
  haiku: "Claude Haiku",
};

/** A readable name for a model id: claude-sonnet-5-6 is Claude Sonnet 5.6. Other ids are left as they are. */
export function modelName(id: string): string {
  if (special[id]) return special[id];
  if (!/^(claude|gemini|gpt)-/.test(id)) return id;
  const words = id.replace(/-(\d{8}|\d{4}-\d{2}-\d{2}|latest)$/, "").replace(/(?<=-\d)-(?=\d{1,2}(-|$))/g, ".").split("-");
  const brand = words[0] === "gpt" ? "GPT" : words[0][0].toUpperCase() + words[0].slice(1);
  const rest = words.slice(1).map((w) => (/^[a-z]/.test(w) ? w[0].toUpperCase() + w.slice(1) : w));
  return brand === "GPT" ? [`GPT-${rest[0]}`, ...rest.slice(1)].join(" ") : [brand, ...rest].join(" ");
}

/** Services list everything they have, also models that cannot write text. */
export const writesText = (id: string) => !/embed|tts|whisper|dall-e|image|imagen|audio|realtime|transcri|moderation|sora|veo|aqa|lyria|babbage|davinci/i.test(id);
