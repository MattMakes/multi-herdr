import path from "node:path";
import { fileURLToPath } from "node:url";

export const TESTS = path.dirname(fileURLToPath(import.meta.url));
export const REPO = path.resolve(TESTS, "..", "..", "..", "..");
export const SKILL = path.join(REPO, "skills", "ddd-orchestrate");
export const SCRIPTS = path.join(SKILL, "scripts");
export const BIN = path.join(SCRIPTS, "bin", "ddd.mjs");
export const LIB = path.join(SCRIPTS, "lib");
export const SCHEMAS = path.join(SCRIPTS, "schemas");
export const REFERENCES = path.join(SKILL, "references");
export const MEALKIT_DDD = path.resolve(TESTS, "..", "fixtures", "mealkit");
export const stepScripts = (step) => path.join(SCRIPTS, "steps", `ddd-${step}`);
