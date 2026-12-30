import { createServer } from "node:http";

function answer(_, response) {
  response.end("<!doctype html><title>1 answer</title>");
}

function stayRunning() {}

process.on("SIGTERM", stayRunning);
createServer().once("request", answer).listen(Number(process.env.PORT), "127.0.0.1");
