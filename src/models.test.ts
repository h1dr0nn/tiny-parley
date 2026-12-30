import { expect, test } from "vitest";
import { modelName, writesText } from "./models";

test("model ids become readable", () => {
  expect(modelName("sonnet")).toBe("Claude Sonnet");
  expect(modelName("claude-sonnet-5-6")).toBe("Claude Sonnet 5.6");
  expect(modelName("claude-haiku-4-5-20251001")).toBe("Claude Haiku 4.5");
  expect(modelName("claude-3-5-sonnet-20241022")).toBe("Claude 3.5 Sonnet");
  expect(modelName("gpt-5.2-mini")).toBe("GPT-5.2 Mini");
  expect(modelName("gpt-4o-2024-08-06")).toBe("GPT-4o");
  expect(modelName("gemini-3-flash")).toBe("Gemini 3 Flash");
  expect(modelName("qwen3.5:4b")).toBe("qwen3.5:4b");
});

test("only models that write text are offered", () => {
  expect(["gpt-5.2", "text-embedding-3-small", "gpt-4o-mini-tts", "gemini-3-pro"].filter(writesText)).toEqual(["gpt-5.2", "gemini-3-pro"]);
});
