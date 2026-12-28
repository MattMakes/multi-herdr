import { createServer } from "node:http";

let isAnswered = false;

function answerOnce(_, response) {
  if (isAnswered) return;
  isAnswered = true;
  response.end("<!doctype html><title>1 answer</title>");
}

function stayRunning() {}

process.on("SIGTERM", stayRunning);
createServer(answerOnce).listen(Number(process.env.PORT), "127.0.0.1");
