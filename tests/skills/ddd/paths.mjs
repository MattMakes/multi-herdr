import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const REPO = path.resolve(HERE, "..", "..", "..");
export const SKILL = path.join(REPO, "skills", "ddd-orchestrate");
export const BIN = path.join(SKILL, "scripts", "bin", "ddd.mjs");
export const LIB = path.join(SKILL, "scripts", "lib");
export const SCRIPTS = path.join(SKILL, "scripts");
export const MEALKIT_DDD = path.join(HERE, "fixtures", "mealkit");
